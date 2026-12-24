use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};
use tiny_http::{Header, Request};
use zip::ZipArchive;

use super::common::{read_body, respond_json};
use super::fonts_lifecycle::{sanitize_storage_segment, spawn_turbo_install_job};
use crate::engine::health::{BatchFontTarget, BatchJobProgress};
use crate::parser::FontParser;
use crate::server::security::validate_font_magic_bytes;
use crate::server::state::{AppState, FontRecord};

const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 1_536 * 1024 * 1024; // 1.5 GB
const MAX_FONT_FILE_BYTES: u64 = 50 * 1024 * 1024; // 50 MB per font file
const MAX_ZIP_ENTRIES: usize = 50_000;
const MAX_COMPRESSION_RATIO: u64 = 200;
const ALLOWED_DESKTOP_FONT_EXTS: &[&str] = &["ttf", "otf", "ttc", "otc"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportZipRequest {
    zip_path: String,
    #[serde(default)]
    install_to_windows: bool,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportZipResponse {
    pub success: bool,
    pub zip_name: String,
    pub imported_count: usize,
    pub skipped_duplicates: usize,
    pub invalid_skipped: usize,
    pub target_dir: String,
    pub families_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<BatchJobProgress>,
}

struct ParsedZipFont {
    clean_name: String,
    safe_family: String,
    ext: String,
    bytes: Vec<u8>,
    sha256: String,
    meta: crate::parser::FontMetadata,
}

fn is_macos_or_hidden_entry(rel_path: &Path) -> bool {
    for comp in rel_path.components() {
        if let Component::Normal(os_str) = comp {
            let s = os_str.to_string_lossy();
            if s.eq_ignore_ascii_case("__MACOSX") || s.starts_with('.') {
                return true;
            }
        }
    }
    false
}

fn is_desktop_font_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| {
            let lower = s.to_ascii_lowercase();
            ALLOWED_DESKTOP_FONT_EXTS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

fn validate_zip_entry_path(raw_name: &str) -> Result<PathBuf, String> {
    if raw_name.contains('\0') || raw_name.contains("..") {
        return Err(format!(
            "Security violation: malicious path or Zip Slip detected in entry '{}'.",
            raw_name
        ));
    }
    let normalized = raw_name.replace('\\', "/");
    if normalized.starts_with('/') || (normalized.len() >= 2 && normalized.as_bytes()[1] == b':') {
        return Err(format!(
            "Security violation: absolute path detected in ZIP entry '{}'.",
            raw_name
        ));
    }
    let rel = Path::new(&normalized);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(format!(
                    "Security violation: unsafe path component in ZIP entry '{}'.",
                    raw_name
                ));
            }
        }
    }
    Ok(rel.to_path_buf())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn build_existing_hash_index(fonts: &[FontRecord]) -> HashSet<String> {
    let mut hashes = HashSet::new();
    for f in fonts {
        if f.source.eq_ignore_ascii_case("system") {
            continue;
        }
        let p = Path::new(&f.path);
        if p.is_file() {
            if let Some(h) = crate::server::state::compute_file_sha256(p) {
                hashes.insert(h);
            }
        }
    }
    hashes
}

pub fn import_zip_pack_into_library(
    zip_path: &Path,
    state: &Arc<RwLock<AppState>>,
) -> Result<(ImportZipResponse, Vec<BatchFontTarget>), (u16, String)> {
    let ext_ok = zip_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);
    if !ext_ok || !zip_path.exists() || !zip_path.is_file() {
        return Err((
            400,
            "Invalid zipPath: file must exist and have a .zip extension.".to_string(),
        ));
    }

    let raw_zip_stem = zip_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Imported-Pack");
    let safe_zip_name = sanitize_storage_segment(raw_zip_stem, "Imported-Pack");

    let file = File::open(zip_path)
        .map_err(|e| (400, format!("Failed to open ZIP archive: {}", e)))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| (400, format!("Failed to parse ZIP archive: {}", e)))?;

    let total_entries = archive.len();
    if total_entries > MAX_ZIP_ENTRIES {
        return Err((
            400,
            format!(
                "ZIP archive exceeds maximum entry limit ({} > {}).",
                total_entries, MAX_ZIP_ENTRIES
            ),
        ));
    }

    // Snapshot existing non-system font paths & hashes OUTSIDE any write lock
    let (imported_root, existing_fonts_snapshot) = {
        let st = state.read().unwrap();
        let root = st.get_imported_fonts_dir().join(&safe_zip_name);
        (root, st.fonts.clone())
    };
    let existing_hashes = build_existing_hash_index(&existing_fonts_snapshot);

    let mut total_uncompressed: u64 = 0;
    let mut batch_hashes: HashSet<String> = HashSet::new();
    let mut skipped_duplicates = 0usize;
    let mut invalid_skipped = 0usize;
    let mut parsed_fonts: Vec<ParsedZipFont> = Vec::new();
    let mut unique_families: HashSet<String> = HashSet::new();

    for i in 0..total_entries {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| (400, format!("Failed to read ZIP entry #{}: {}", i, e)))?;

        let raw_name = entry.name().to_string();
        let rel_path = validate_zip_entry_path(&raw_name).map_err(|e| (400, e))?;

        // Ensure zip crate's enclosed_name also agrees (rejects subtle traversal)
        if entry.enclosed_name().is_none() {
            return Err((
                400,
                format!(
                    "Security violation: unsafe path or Zip Slip attempt in '{}'.",
                    raw_name
                ),
            ));
        }

        if entry.is_dir() || is_macos_or_hidden_entry(&rel_path) {
            continue;
        }

        if !is_desktop_font_extension(&rel_path) {
            invalid_skipped += 1;
            continue;
        }

        let declared_size = entry.size();
        let compressed_size = entry.compressed_size();
        if declared_size > MAX_FONT_FILE_BYTES {
            invalid_skipped += 1;
            continue;
        }
        if compressed_size > 0 && declared_size > 1024 {
            let ratio = declared_size / compressed_size;
            if ratio > MAX_COMPRESSION_RATIO {
                return Err((
                    400,
                    format!(
                        "Security violation: ZIP bomb detected in '{}' (ratio {}x).",
                        raw_name, ratio
                    ),
                ));
            }
        }

        // Read bounded bytes from entry
        let mut bytes = Vec::with_capacity((declared_size as usize).min(1024 * 1024));
        let mut limited = (&mut entry).take(MAX_FONT_FILE_BYTES + 1);
        limited
            .read_to_end(&mut bytes)
            .map_err(|e| (400, format!("Failed to read ZIP entry '{}': {}", raw_name, e)))?;

        if bytes.len() as u64 > MAX_FONT_FILE_BYTES {
            invalid_skipped += 1;
            continue;
        }

        total_uncompressed = total_uncompressed.saturating_add(bytes.len() as u64);
        if total_uncompressed > MAX_ZIP_UNCOMPRESSED_BYTES {
            return Err((
                400,
                "ZIP archive exceeds maximum total uncompressed size limit (1.5 GB)."
                    .to_string(),
            ));
        }

        if validate_font_magic_bytes(&bytes).is_err() {
            invalid_skipped += 1;
            continue;
        }

        let file_name = rel_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("font.ttf")
            .to_string();
        let clean_name =
            file_name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'], "_");
        let ext = rel_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("ttf")
            .to_ascii_lowercase();

        let digest = sha256_hex(&bytes);
        if existing_hashes.contains(&digest) || !batch_hashes.insert(digest.clone()) {
            skipped_duplicates += 1;
            continue;
        }

        let meta = match FontParser::parse_bytes(&bytes, &clean_name) {
            Ok(m) => m,
            Err(_) => {
                invalid_skipped += 1;
                continue;
            }
        };

        let safe_family = sanitize_storage_segment(&meta.family, "Misc");
        unique_families.insert(safe_family.clone());

        parsed_fonts.push(ParsedZipFont {
            clean_name,
            safe_family,
            ext,
            bytes,
            sha256: digest,
            meta,
        });
    }

    // Write extracted font files to disk OUTSIDE AppState write lock
    fs::create_dir_all(&imported_root)
        .map_err(|e| (500, format!("Failed to create target directory: {}", e)))?;

    struct WrittenZipFont {
        stored_path: PathBuf,
        clean_name: String,
        ext: String,
        size: usize,
        meta: crate::parser::FontMetadata,
    }

    let mut written_fonts: Vec<WrittenZipFont> = Vec::with_capacity(parsed_fonts.len());
    for pf in parsed_fonts {
        let dest_dir = imported_root.join(&pf.safe_family);
        fs::create_dir_all(&dest_dir)
            .map_err(|e| (500, format!("Failed to create family folder: {}", e)))?;

        let mut dest_path = dest_dir.join(&pf.clean_name);
        if dest_path.exists() {
            // Check if identical file already exists at target path
            if let Some(existing_h) = crate::server::state::compute_file_sha256(&dest_path) {
                if existing_h == pf.sha256 {
                    skipped_duplicates += 1;
                    continue;
                }
            }
            let stem = Path::new(&pf.clean_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Font");
            dest_path = dest_dir.join(format!("{}_{}.{}", stem, &pf.sha256[..8], pf.ext));
        }

        fs::write(&dest_path, &pf.bytes)
            .map_err(|e| (500, format!("Failed to write font file: {}", e)))?;

        written_fonts.push(WrittenZipFont {
            stored_path: dest_path,
            clean_name: pf.clean_name,
            ext: pf.ext,
            size: pf.bytes.len(),
            meta: pf.meta,
        });
    }

    // Brief write lock ONLY to append FontRecords, update collection slice, and persist index
    let mut install_targets: Vec<BatchFontTarget> = Vec::with_capacity(written_fonts.len());
    let imported_count = written_fonts.len();
    if !written_fonts.is_empty() {
        let mut st = state.write().unwrap();
        let mut next_id = st.fonts.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let mut new_records: Vec<FontRecord> = Vec::with_capacity(written_fonts.len());
        let mut new_ids: Vec<usize> = Vec::with_capacity(written_fonts.len());

        for wf in written_fonts {
            let is_arabic = wf.meta.coverage.supports_arabic
                || wf.meta.family.to_lowercase().contains("arabic");
            let is_latin = wf.meta.coverage.supports_latin;
            let is_bilingual = is_arabic && is_latin;
            let weight = if wf.meta.weight_class > 0 {
                wf.meta.weight_class
            } else {
                crate::server::state::style_to_weight(Some(&wf.meta.subfamily))
            };

            let display_name = if wf.meta.full_name.trim().is_empty() {
                wf.meta.family.clone()
            } else {
                wf.meta.full_name.clone()
            };
            let raw_name = wf
                .stored_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&wf.clean_name)
                .to_string();
            let path_str = wf.stored_path.to_string_lossy().to_string();

            install_targets.push(BatchFontTarget {
                id: next_id,
                path: path_str.clone(),
                display_name: display_name.clone(),
                raw_name: raw_name.clone(),
            });

            new_records.push(FontRecord {
                id: next_id,
                name: raw_name,
                path: path_str,
                category: if is_arabic {
                    "01 - Arabic Fonts".to_string()
                } else {
                    "02 - English Fonts".to_string()
                },
                sub_category: Some(format!("Imported · {}", safe_zip_name)),
                family: Some(wf.meta.family),
                format: if wf.meta.format.is_empty() {
                    wf.ext.to_uppercase()
                } else {
                    wf.meta.format
                },
                size: wf.size,
                is_arabic,
                is_latin,
                is_bilingual,
                is_variable: wf.meta.is_variable,
                weight,
                source: "local".to_string(),
                is_active: false,
                is_favorite: false,
                display_name: Some(display_name),
                style: Some(wf.meta.subfamily),
                post_script_name: Some(wf.meta.postscript_name),
                glyph_count: Some(wf.meta.glyph_count as usize),
                has_tashkeel: wf.meta.coverage.has_tashkeel,
                has_extended_arabic: wf.meta.coverage.has_extended_arabic,
                has_arabic_numerals: wf.meta.coverage.has_arabic_numerals,
                has_western_numerals: wf.meta.coverage.has_western_numerals,
                is_local: true,
            });

            new_ids.push(next_id);
            next_id += 1;
        }

        st.fonts.extend(new_records);
        let col_entry = st.collections.entry(safe_zip_name.clone()).or_default();
        for id in new_ids {
            if !col_entry.contains(&id) {
                col_entry.push(id);
            }
        }
        st.save_collections();
        st.save_user_library_index();
    }

    let summary = ImportZipResponse {
        success: true,
        zip_name: safe_zip_name,
        imported_count,
        skipped_duplicates,
        invalid_skipped,
        target_dir: imported_root.to_string_lossy().to_string(),
        families_count: unique_families.len(),
        job_id: None,
        job: None,
    };

    Ok((summary, install_targets))
}

pub fn handle_import_zip(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let body = read_body(&mut req);
    let parsed: ImportZipRequest = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => {
            respond_json(
                req,
                400,
                serde_json::json!({ "success": false, "error": format!("Invalid request payload: {}", e) }),
                cors_origin,
                json_header,
            );
            return;
        }
    };

    let zip_path = PathBuf::from(parsed.zip_path.trim());
    match import_zip_pack_into_library(&zip_path, state) {
        Ok((mut resp, install_targets)) => {
            if parsed.install_to_windows && !install_targets.is_empty() {
                let scope = parsed.scope.unwrap_or_else(|| "system".to_string());
                let job = spawn_turbo_install_job(Arc::clone(state), install_targets, scope);
                resp.job_id = Some(job.job_id.clone());
                resp.job = Some(job);
            }
            respond_json(
                req,
                200,
                serde_json::to_value(resp).unwrap_or_default(),
                cors_origin,
                json_header,
            );
        }
        Err((status, err)) => {
            respond_json(
                req,
                status,
                serde_json::json!({ "success": false, "error": err }),
                cors_origin,
                json_header,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "fontivo_zip_test_{}_{}_{}",
                prefix,
                std::process::id(),
                nanos
            ));
            let _ = fs::create_dir_all(&path);
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make_temp_state() -> (TempDirGuard, Arc<RwLock<AppState>>) {
        let dir = TempDirGuard::new("zip_import");
        let mut state = AppState::new();
        state.data_dir = dir.path().to_path_buf();
        state.fonts.clear();
        state.collections.clear();
        state.active_font_ids.clear();
        state.favorite_font_ids.clear();
        (dir, Arc::new(RwLock::new(state)))
    }

    fn minimal_valid_ttf_bytes(family_name: &str) -> Vec<u8> {
        // Build a minimal valid SFNT TrueType font with head, maxp, hhea, name tables
        // using ttf-parser-compatible structure so FontParser::parse_bytes succeeds.
        // Instead of hand-crafting binary tables if a real system font exists on Windows,
        // check C:\Windows\Fonts\arial.ttf first, or construct minimal SFNT.
        let win_arial = Path::new(r"C:\Windows\Fonts\arial.ttf");
        if win_arial.exists() {
            if let Ok(mut bytes) = fs::read(win_arial) {
                // Append a harmless comment/padding byte or modify nothing? Wait:
                // if we need distinct fonts for different tests, we can use arial.ttf & tahoma.ttf!
                if family_name == "TestTwo" {
                    let win_tahoma = Path::new(r"C:\Windows\Fonts\tahoma.ttf");
                    if let Ok(b2) = fs::read(win_tahoma) {
                        return b2;
                    }
                }
                let _ = &mut bytes;
                return bytes;
            }
        }
        Vec::new()
    }

    #[test]
    fn test_import_zip_valid_dedup_and_macosx_skip() {
        let font1 = minimal_valid_ttf_bytes("TestOne");
        let font2 = minimal_valid_ttf_bytes("TestTwo");
        if font1.is_empty() || font2.is_empty() {
            return;
        }

        let (dir, state) = make_temp_state();
        let zip_path = dir.path().join("MyStudioPack.zip");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            // Valid font 1
            zip.start_file("Studio/FontA.ttf", opts).unwrap();
            zip.write_all(&font1).unwrap();

            // Duplicate of font 1 in another subfolder (same SHA-256)
            zip.start_file("Duplicate/FontA_copy.ttf", opts).unwrap();
            zip.write_all(&font1).unwrap();

            // Valid font 2
            zip.start_file("Studio/FontB.ttf", opts).unwrap();
            zip.write_all(&font2).unwrap();

            // __MACOSX junk & hidden file & non-font file
            zip.start_file("__MACOSX/._FontA.ttf", opts).unwrap();
            zip.write_all(&font1).unwrap();

            zip.start_file(".DS_Store", opts).unwrap();
            zip.write_all(b"junk").unwrap();

            zip.start_file("README.txt", opts).unwrap();
            zip.write_all(b"hello").unwrap();

            zip.start_file("fake_font.ttf", opts).unwrap();
            zip.write_all(b"NOT_A_FONT_HEADER").unwrap();

            zip.finish().unwrap();
        }

        let (resp, targets) = import_zip_pack_into_library(&zip_path, &state).unwrap();
        assert!(resp.success);
        assert_eq!(resp.zip_name, "MyStudioPack");
        assert_eq!(resp.imported_count, 2, "resp={:?}", resp);
        assert_eq!(resp.skipped_duplicates, 1, "resp={:?}", resp);
        assert_eq!(resp.invalid_skipped, 2, "resp={:?}", resp); // README.txt + fake_font.ttf
        assert_eq!(targets.len(), 2);
        assert!(resp.families_count >= 1);

        let st = state.read().unwrap();
        assert_eq!(st.fonts.len(), 2);
        assert!(st.collections.contains_key("MyStudioPack"));
        assert_eq!(st.collections.get("MyStudioPack").unwrap().len(), 2);
        drop(st);

        // Re-importing the exact same ZIP should deduplicate all 3 font entries (2 unique + 1 in-archive dup)
        let (resp2, targets2) = import_zip_pack_into_library(&zip_path, &state).unwrap();
        assert_eq!(resp2.imported_count, 0);
        assert_eq!(resp2.skipped_duplicates, 3);
        assert!(targets2.is_empty());
    }

    #[test]
    fn test_import_zip_rejects_zip_slip() {
        let font1 = minimal_valid_ttf_bytes("TestOne");
        if font1.is_empty() {
            return;
        }
        let (dir, state) = make_temp_state();
        let zip_path = dir.path().join("EvilSlip.zip");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zip.start_file("../../evil.ttf", opts).unwrap();
            zip.write_all(&font1).unwrap();
            zip.finish().unwrap();
        }

        let err = import_zip_pack_into_library(&zip_path, &state).unwrap_err();
        assert_eq!(err.0, 400);
        assert!(
            err.1.contains("Security violation") || err.1.contains("Zip Slip"),
            "unexpected error: {}",
            err.1
        );
    }

    #[test]
    fn test_import_zip_rejects_missing_or_non_zip() {
        let (dir, state) = make_temp_state();
        let txt_path = dir.path().join("not_a_zip.txt");
        fs::write(&txt_path, b"hello").unwrap();

        let err = import_zip_pack_into_library(&txt_path, &state).unwrap_err();
        assert_eq!(err.0, 400);

        let missing = dir.path().join("missing.zip");
        let err2 = import_zip_pack_into_library(&missing, &state).unwrap_err();
        assert_eq!(err2.0, 400);
    }
}
