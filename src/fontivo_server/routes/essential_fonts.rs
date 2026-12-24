use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tiny_http::{Header, Request};

use super::common::{read_body, respond_json, respond_json_str};
use crate::engine::health::{
    attach_job_cancel_file, create_batch_job_for_owner, get_batch_job, is_protected_system_font,
    is_valid_font_header, list_batch_jobs_for_owner, match_essential_designer_family,
    run_turbo_install_worker, update_batch_job, BatchFontTarget, BatchInstallSpec,
    BatchJobProgress, BatchResultPayload, ElevatedError, EssentialDesignerCategory,
    FailedFamilyEntry, SystemHealthChecker, WindowsFontItem, ESSENTIAL_DESIGNER_TARGET_FONTS,
    TARGET_TOTAL_WORKSTATION_FONTS,
};
use crate::engine::LibraryStorageManager;
use crate::google::google_fonts::GoogleFontsManager;
use crate::parser::FontParser;
use crate::server::state::{
    is_offline_non_system_font, normalize_font_path_key, style_to_weight, AppState, FontRecord,
};

const ESSENTIAL_JOB_KIND: &str = "install_essential_designer";
const MAX_DOWNLOAD_WORKERS: usize = 4;
const DEFAULT_MAX_WEIGHTS_PER_FAMILY: usize = 6;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EssentialFamilyStatus {
    pub name: String,
    pub installed: bool,
    pub local_available: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EssentialCategoryStatus {
    pub id: String,
    pub name_en: String,
    pub name_ar: String,
    pub description_en: String,
    pub description_ar: String,
    pub family_count: usize,
    pub estimated_fonts: usize,
    pub installed_families_count: usize,
    pub installed_fonts_count: usize,
    pub local_only_families_count: usize,
    pub google_download_families_count: usize,
    pub families: Vec<EssentialFamilyStatus>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EssentialDesignerStatusResponse {
    pub success: bool,
    pub target_total_fonts: usize,
    pub windows_core_count: usize,
    pub essential_installed_count: usize,
    pub essential_target_count: usize,
    pub local_ready_count: usize,
    pub total_catalog_families: usize,
    pub installed_families_count: usize,
    pub local_only_families_count: usize,
    pub google_download_families_count: usize,
    pub categories: Vec<EssentialCategoryStatus>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct InstallEssentialDesignerPayload {
    scope: Option<String>,
    categories: Option<Vec<String>>,
    max_fonts: Option<usize>,
    #[serde(rename = "async")]
    is_async: Option<bool>,
}

#[derive(Clone, Debug)]
struct LocalFontCandidate {
    id: usize,
    path: PathBuf,
    display_name: String,
    raw_name: String,
    weight: u16,
    is_italic: bool,
    is_variable: bool,
}

fn sanitize_family_folder_name(family: &str) -> String {
    let cleaned: String = family
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "EssentialFont".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

fn is_italic_style_hint(style: Option<&str>, name: &str) -> bool {
    let combined = format!("{} {}", style.unwrap_or(""), name).to_ascii_lowercase();
    combined.contains("italic") || combined.contains("oblique")
}

const MAX_DIR_SCAN_DEPTH: usize = 10;

/// Collects ALL managed Fontivo local font directories (deduplicated by normalized path)
/// so strict local-first discovery checks every Fontivo folder before ever touching the network:
/// `Fonts/EssentialDesigner`, `Fonts/Google`, `Fonts/Packs`, `Fonts/Imported`, `Fonts/Custom`,
/// `Extracted`, and `Downloads`.
pub fn collect_managed_local_font_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let candidates = vec![
        data_dir.join("Fonts").join("EssentialDesigner"),
        data_dir.join("Fonts").join("Google"),
        data_dir.join("Fonts").join("Packs"),
        data_dir.join("Fonts").join("Imported"),
        data_dir.join("Fonts").join("Custom"),
        data_dir.join("Downloads"),
        LibraryStorageManager::get_storage_dir().join("EssentialDesigner"),
        LibraryStorageManager::get_google_dir(),
        LibraryStorageManager::get_packs_dir(),
        LibraryStorageManager::get_imported_dir(),
        LibraryStorageManager::get_custom_dir(),
        LibraryStorageManager::get_extracted_dir(),
        LibraryStorageManager::get_downloads_dir(),
    ];

    let mut seen: HashSet<String> = HashSet::with_capacity(candidates.len());
    let mut dirs = Vec::with_capacity(candidates.len());
    for dir in candidates {
        let key = normalize_font_path_key(&dir.to_string_lossy());
        if !key.is_empty() && seen.insert(key) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Recursively scans all provided Fontivo managed directories (bounded depth, symlink-safe)
/// for local `.ttf`/`.otf`/`.ttc`/`.otc` files matching Essential Designer families.
pub fn scan_managed_font_dirs_recursive(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut stack: Vec<(PathBuf, usize)> = Vec::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let canon_key = normalize_font_path_key(
            &root
                .canonicalize()
                .unwrap_or_else(|_| root.clone())
                .to_string_lossy(),
        );
        if visited_dirs.insert(canon_key) {
            stack.push((root.clone(), 0));
        }
    }

    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = entry.path();
            if ft.is_file() {
                if is_font_file_ext(&p) {
                    out.push(p);
                }
            } else if ft.is_dir() && depth < MAX_DIR_SCAN_DEPTH {
                let canon_key = normalize_font_path_key(
                    &p.canonicalize()
                        .unwrap_or_else(|_| p.clone())
                        .to_string_lossy(),
                );
                if visited_dirs.insert(canon_key) {
                    stack.push((p, depth + 1));
                }
            }
        }
    }

    out
}

fn is_font_file_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "otc"
            )
        })
        .unwrap_or(false)
}

/// Pure status builder used by `GET /api/system/essential-designer` and unit tests.
pub fn build_essential_designer_status(
    windows_fonts: &[WindowsFontItem],
    local_fonts: &[FontRecord],
    extra_google_files: &[PathBuf],
) -> EssentialDesignerStatusResponse {
    let windows_core_count = windows_fonts.iter().filter(|f| f.is_system_core).count();

    // Map installed Windows fonts -> canonical catalog family (deduplicated by normalized path)
    let mut installed_paths_seen: HashSet<String> = HashSet::with_capacity(windows_fonts.len());
    let mut installed_counts_by_family: HashMap<&'static str, usize> = HashMap::new();
    let mut essential_installed_count = 0usize;

    for wf in windows_fonts {
        let norm = normalize_font_path_key(&wf.path);
        if !norm.is_empty() && !installed_paths_seen.insert(norm) {
            continue;
        }
        if let Some((canonical_family, _cat)) =
            match_essential_designer_family(&wf.name, &wf.family)
        {
            *installed_counts_by_family
                .entry(canonical_family)
                .or_insert(0) += 1;
            essential_installed_count += 1;
        }
    }

    // Map locally ready non-system fonts -> canonical catalog family (deduplicated by path)
    let mut local_paths_seen: HashSet<String> = HashSet::new();
    let mut local_families: HashSet<&'static str> = HashSet::new();
    let mut local_ready_count = 0usize;

    for lf in local_fonts {
        if !is_offline_non_system_font(lf) {
            continue;
        }
        let p = Path::new(&lf.path);
        if !p.is_file() {
            continue;
        }
        let fam_hint = lf.family.as_deref().unwrap_or("");
        let name_hint = lf.display_name.as_deref().unwrap_or(&lf.name);
        if let Some((canonical_family, _cat)) = match_essential_designer_family(name_hint, fam_hint)
            .or_else(|| match_essential_designer_family(&lf.name, fam_hint))
        {
            let norm = normalize_font_path_key(&lf.path);
            if local_paths_seen.insert(norm) {
                local_families.insert(canonical_family);
                local_ready_count += 1;
            }
        }
    }

    for gp in extra_google_files {
        if !gp.is_file() {
            continue;
        }
        let norm = normalize_font_path_key(&gp.to_string_lossy());
        if local_paths_seen.contains(&norm) {
            continue;
        }
        let stem = gp.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let parent_name = gp
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if let Some((canonical_family, _cat)) = match_essential_designer_family(stem, parent_name)
            .or_else(|| match_essential_designer_family(stem, ""))
        {
            if local_paths_seen.insert(norm) {
                local_families.insert(canonical_family);
                local_ready_count += 1;
            }
        }
    }

    let catalog_categories = crate::engine::health::get_essential_designer_categories();
    let mut total_catalog_families = 0usize;
    let mut total_installed_families = 0usize;
    let mut total_local_only_families = 0usize;
    let mut total_google_download_families = 0usize;
    let mut category_statuses = Vec::with_capacity(catalog_categories.len());

    for cat in catalog_categories {
        let mut installed_families_count = 0usize;
        let mut installed_fonts_count = 0usize;
        let mut local_only_families_count = 0usize;
        let mut google_download_families_count = 0usize;
        let mut family_statuses = Vec::with_capacity(cat.families.len());

        for fam_name in &cat.families {
            let count_installed = installed_counts_by_family
                .get(fam_name.as_str())
                .copied()
                .unwrap_or(0);
            let installed = count_installed > 0;
            let local_available = local_families.contains(fam_name.as_str());

            if installed {
                installed_families_count += 1;
                installed_fonts_count += count_installed;
            } else if local_available {
                local_only_families_count += 1;
            } else {
                google_download_families_count += 1;
            }

            family_statuses.push(EssentialFamilyStatus {
                name: fam_name.clone(),
                installed,
                local_available,
            });
        }

        let family_count = family_statuses.len();
        total_catalog_families += family_count;
        total_installed_families += installed_families_count;
        total_local_only_families += local_only_families_count;
        total_google_download_families += google_download_families_count;

        category_statuses.push(EssentialCategoryStatus {
            id: cat.id,
            name_en: cat.name_en,
            name_ar: cat.name_ar,
            description_en: cat.description_en,
            description_ar: cat.description_ar,
            family_count,
            estimated_fonts: cat.estimated_fonts,
            installed_families_count,
            installed_fonts_count,
            local_only_families_count,
            google_download_families_count,
            families: family_statuses,
        });
    }

    EssentialDesignerStatusResponse {
        success: true,
        target_total_fonts: TARGET_TOTAL_WORKSTATION_FONTS,
        windows_core_count,
        essential_installed_count,
        essential_target_count: ESSENTIAL_DESIGNER_TARGET_FONTS,
        local_ready_count,
        total_catalog_families,
        installed_families_count: total_installed_families,
        local_only_families_count: total_local_only_families,
        google_download_families_count: total_google_download_families,
        categories: category_statuses,
    }
}

/// `GET /api/system/essential-designer`
/// Evaluates currently installed Windows fonts and locally available library fonts against
/// the 5 curated Essential Designer ~800 categories.
pub fn handle_get_essential_designer(
    req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let windows_fonts = SystemHealthChecker::enumerate_windows_fonts();
    let (local_fonts_snapshot, state_data_dir) = {
        let st = state.read().unwrap();
        let locals: Vec<FontRecord> = st
            .fonts
            .iter()
            .filter(|f| is_offline_non_system_font(f))
            .cloned()
            .collect();
        (locals, st.data_dir.clone())
    };

    let managed_dirs = collect_managed_local_font_dirs(&state_data_dir);
    let extra_local_files = scan_managed_font_dirs_recursive(&managed_dirs);

    let response =
        build_essential_designer_status(&windows_fonts, &local_fonts_snapshot, &extra_local_files);

    respond_json_str(
        req,
        200,
        serde_json::to_string(&response).unwrap_or_default(),
        cors_origin,
        json_header,
    );
}

fn parse_selected_categories(
    requested: Option<&[String]>,
) -> Result<Vec<EssentialDesignerCategory>, String> {
    let Some(list) = requested else {
        return Ok(EssentialDesignerCategory::all().to_vec());
    };
    if list.is_empty() {
        return Ok(EssentialDesignerCategory::all().to_vec());
    }

    let mut selected = Vec::new();
    for raw in list {
        if let Some(cat) = EssentialDesignerCategory::from_id(raw) {
            if !selected.contains(&cat) {
                selected.push(cat);
            }
        }
    }

    if selected.is_empty() {
        return Err(
            "No valid Essential Designer category IDs provided (valid: ui_ux, graphic_branding, motion_video, arabic_essential, monospace_dev)".to_string(),
        );
    }

    Ok(selected)
}

/// Scores a weight/style so lightweight core weights (400, 700, 500, 600, 300, 800, 900, 200)
/// and upright cuts are prioritized before rare/heavy italics.
fn core_weight_priority(weight: u16, is_italic: bool, is_variable: bool) -> u32 {
    if is_variable && !is_italic {
        return 0;
    }
    let w_rank = match weight {
        400 => 1,
        700 => 2,
        500 => 3,
        600 => 4,
        300 => 5,
        800 => 6,
        900 => 7,
        200 => 8,
        100 => 9,
        _ => 10,
    };
    if is_italic {
        20 + w_rank
    } else {
        w_rank
    }
}

/// Picks up to `per_family_cap` lightweight core weight files for a single family,
/// deduplicating by `(weight, is_italic)` and lowercased filename while skipping already-installed files.
fn select_lightweight_family_files(
    mut candidates: Vec<LocalFontCandidate>,
    installed_filenames_lower: &HashSet<String>,
    per_family_cap: usize,
) -> Vec<LocalFontCandidate> {
    candidates.sort_by_key(|c| {
        (
            core_weight_priority(c.weight, c.is_italic, c.is_variable),
            c.path.file_name().map(|f| f.to_os_string()),
        )
    });

    let mut chosen = Vec::new();
    let mut seen_slots: HashSet<(u16, bool, bool)> = HashSet::new();
    let mut seen_fnames: HashSet<String> = HashSet::new();

    for cand in candidates {
        if chosen.len() >= per_family_cap {
            break;
        }
        let Some(fname) = cand.path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        let fname_low = fname.to_ascii_lowercase();
        if installed_filenames_lower.contains(&fname_low) {
            continue;
        }
        if is_protected_system_font(
            &cand.display_name,
            &cand.raw_name,
            &cand.path.to_string_lossy(),
        ) || is_protected_system_font(&fname_low, &fname_low, &fname_low)
        {
            continue;
        }
        if !seen_fnames.insert(fname_low) {
            continue;
        }
        if !seen_slots.insert((cand.weight, cand.is_italic, cand.is_variable)) {
            continue;
        }
        chosen.push(cand);
    }

    chosen
}

fn weight_to_style_label(weight: u16, is_italic: bool) -> String {
    let base = match weight {
        100 => "Thin",
        200 => "ExtraLight",
        300 => "Light",
        400 => "Regular",
        500 => "Medium",
        600 => "SemiBold",
        700 => "Bold",
        800 => "ExtraBold",
        900 => "Black",
        _ => "Regular",
    };
    if is_italic {
        if weight == 400 {
            "Italic".to_string()
        } else {
            format!("{}Italic", base)
        }
    } else {
        base.to_string()
    }
}

/// Parses direct `.ttf`/`.otf` URLs + `(weight, is_italic)` from a Google Fonts CSS2 response.
fn parse_css2_font_faces(css: &str) -> Vec<(u16, bool, String)> {
    let mut results = Vec::new();
    let mut seen_keys: HashSet<(u16, bool)> = HashSet::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    for block in css.split("@font-face") {
        let Some(open) = block.find('{') else {
            continue;
        };
        let Some(close) = block[open..].find('}') else {
            continue;
        };
        let body = &block[open + 1..open + close];

        let Some(url_start) = body.find("https://fonts.gstatic.com/") else {
            continue;
        };
        let tail = &body[url_start..];
        let Some(url_end) = tail.find(')') else {
            continue;
        };
        let url = tail[..url_end]
            .trim()
            .trim_matches('\'')
            .trim_matches('"')
            .to_string();
        if !(url.ends_with(".ttf") || url.ends_with(".otf")) {
            continue;
        }

        let mut is_italic = false;
        let mut weight = 400u16;
        for line in body.split(';') {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("font-style:") {
                let val = rest.trim().to_ascii_lowercase();
                is_italic = val.contains("italic") || val.contains("oblique");
            } else if let Some(rest) = trimmed.strip_prefix("font-weight:") {
                let first_num = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("400")
                    .parse::<u16>()
                    .unwrap_or(400);
                weight = first_num;
            }
        }

        if seen_urls.insert(url.clone()) && seen_keys.insert((weight, is_italic)) {
            results.push((weight, is_italic, url));
        }
    }

    results
}

fn fetch_css2_body(css_url: &str) -> Option<String> {
    if crate::server::security::validate_download_url(css_url).is_err() {
        return None;
    }
    let agent = ureq::builder()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(8))
        .redirects(3)
        .build();
    let resp = agent
        .get(css_url)
        .set(
            "User-Agent",
            "Mozilla/5.0 (Macintosh; U; Intel Mac OS X 10_6_8; de-at) AppleWebKit/533.21.1 (KHTML, like Gecko) Version/5.0.5 Safari/533.21.1",
        )
        .call()
        .ok()?;
    resp.into_string().ok()
}

/// Resolves up to `max_weights` lightweight static TTF URLs for a Google Font family in a single CSS2 query,
/// falling back cleanly to `GoogleFontsManager::resolve_download_url(family)`.
fn resolve_essential_google_font_urls(
    family: &str,
    available_variants: Option<&[String]>,
    max_weights: usize,
) -> Vec<(String, String)> {
    const CORE_WEIGHTS: &[u16] = &[400, 700, 500, 600, 300, 800, 900, 200];

    let mut desired_weights: Vec<u16> = Vec::new();
    if let Some(variants) = available_variants {
        let available_set: HashSet<u16> = variants
            .iter()
            .filter_map(|v| {
                let (w, ital) = GoogleFontsManager::parse_style_weight_italic(v);
                if !ital {
                    Some(w)
                } else {
                    None
                }
            })
            .collect();
        for &w in CORE_WEIGHTS {
            if available_set.contains(&w) && desired_weights.len() < max_weights {
                desired_weights.push(w);
            }
        }
        if desired_weights.is_empty() {
            desired_weights.push(400);
        }
    } else {
        desired_weights.extend_from_slice(&[300, 400, 500, 600, 700, 800][..max_weights.min(6)]);
    }
    desired_weights.sort_unstable();
    desired_weights.dedup();

    let encoded_family = family.trim().replace(' ', "+");
    let weights_param = desired_weights
        .iter()
        .map(|w| w.to_string())
        .collect::<Vec<_>>()
        .join(";");

    let multi_css_url = if desired_weights.len() > 1 || desired_weights != [400] {
        format!(
            "https://fonts.googleapis.com/css2?family={}:wght@{}",
            encoded_family, weights_param
        )
    } else {
        format!(
            "https://fonts.googleapis.com/css2?family={}",
            encoded_family
        )
    };

    let mut faces = fetch_css2_body(&multi_css_url)
        .map(|css| parse_css2_font_faces(&css))
        .unwrap_or_default();

    // Single-weight display fonts may return 400 when requesting multiple weights; retry bare family query
    if faces.is_empty() && multi_css_url.contains(":wght@") {
        let base_css_url = format!(
            "https://fonts.googleapis.com/css2?family={}",
            encoded_family
        );
        faces = fetch_css2_body(&base_css_url)
            .map(|css| parse_css2_font_faces(&css))
            .unwrap_or_default();
    }

    if !faces.is_empty() {
        faces.sort_by_key(|(w, ital, _)| core_weight_priority(*w, *ital, false));
        faces.truncate(max_weights);
        return faces
            .into_iter()
            .map(|(w, ital, url)| (weight_to_style_label(w, ital), url))
            .collect();
    }

    // Fallback to curated / GitHub resolution
    let fallback_url = GoogleFontsManager::resolve_download_url(family);
    vec![("Regular".to_string(), fallback_url)]
}

/// Downloads up to `per_family_cap` lightweight font files for `family` into
/// `%LOCALAPPDATA%\Fontivo\Fonts\Google\<SafeFamily>\`.
/// Returns `Ok(paths)` with at least 1 valid font file, or `Err(reason)` if no valid files could be retrieved.
fn download_essential_family_files(
    family: &str,
    available_variants: Option<&[String]>,
    google_dir: &Path,
    per_family_cap: usize,
    cancel_flag: &AtomicBool,
) -> Result<Vec<PathBuf>, String> {
    if cancel_flag.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }

    let safe_dir = sanitize_family_folder_name(family);
    let family_dir = google_dir.join(&safe_dir);
    let urls = resolve_essential_google_font_urls(family, available_variants, per_family_cap);
    if urls.is_empty() {
        return Err("No downloadable font files found on Google Fonts".to_string());
    }

    let mut downloaded_paths = Vec::new();
    let mut last_error: Option<String> = None;
    let mut created_dir = false;

    for (style_label, url) in urls {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        let ext = if url.to_ascii_lowercase().ends_with(".otf") {
            "otf"
        } else {
            "ttf"
        };
        let file_stem = format!("{}-{}", safe_dir.replace(' ', ""), style_label);
        let target_path = family_dir.join(format!("{}.{}", file_stem, ext));

        if target_path.is_file() && is_valid_font_header(&target_path) {
            downloaded_paths.push(target_path);
            continue;
        }

        let normalized_url = if url.contains("/apache/roboto/") {
            url.replace("/apache/roboto/", "/ofl/roboto/")
        } else {
            url
        };

        match crate::server::security::safe_download_font_bytes(&normalized_url) {
            Ok(bytes) => {
                if !family_dir.exists() {
                    if let Err(e) = fs::create_dir_all(&family_dir) {
                        last_error = Some(format!("Failed to create font cache directory: {}", e));
                        continue;
                    }
                    created_dir = true;
                }
                let Ok(safe_target) =
                    crate::server::security::resolve_safe_font_path(&family_dir, &file_stem, ext)
                else {
                    last_error = Some("Invalid target font filename".to_string());
                    continue;
                };
                let tmp = safe_target.with_extension("tmp");
                if fs::write(&tmp, &bytes).is_ok() {
                    if fs::rename(&tmp, &safe_target).is_err() {
                        let _ = fs::write(&safe_target, &bytes);
                        let _ = fs::remove_file(&tmp);
                    }
                    if is_valid_font_header(&safe_target) {
                        downloaded_paths.push(safe_target);
                    } else {
                        let _ = fs::remove_file(&safe_target);
                        last_error =
                            Some("Downloaded file failed font binary header validation".to_string());
                    }
                } else {
                    last_error = Some("Failed to write downloaded font file to disk".to_string());
                }
            }
            Err(err) => {
                last_error = Some(err.to_string());
            }
        }
    }

    if downloaded_paths.is_empty() {
        if created_dir {
            let _ = fs::remove_dir(&family_dir);
        }
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        return Err(last_error
            .unwrap_or_else(|| "Download failed or no valid font files returned".to_string()));
    }

    Ok(downloaded_paths)
}

fn index_downloaded_fonts_into_state(
    state: &Arc<RwLock<AppState>>,
    downloaded_paths: &[PathBuf],
) -> Vec<BatchFontTarget> {
    if downloaded_paths.is_empty() {
        return Vec::new();
    }

    // Parse font files OUTSIDE AppState write lock
    let mut parsed_items = Vec::with_capacity(downloaded_paths.len());
    for path in downloaded_paths {
        if !path.is_file() {
            continue;
        }
        if let Ok(meta) = FontParser::parse_file(path) {
            let size = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
            parsed_items.push((path.clone(), meta, size));
        }
    }

    if parsed_items.is_empty() {
        return Vec::new();
    }

    let mut targets = Vec::with_capacity(parsed_items.len());
    let mut st = state.write().unwrap();
    let mut next_id = st.fonts.iter().map(|f| f.id).max().unwrap_or(0) + 1;
    let mut existing_by_path: HashMap<String, usize> = st
        .fonts
        .iter()
        .map(|f| (normalize_font_path_key(&f.path), f.id))
        .collect();
    let mut added_any = false;

    for (path, meta, size) in parsed_items {
        let path_str = path.to_string_lossy().to_string();
        let norm_key = normalize_font_path_key(&path_str);
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("font.ttf")
            .to_string();
        let display = if !meta.full_name.trim().is_empty() {
            meta.full_name.clone()
        } else {
            fname.clone()
        };

        if let Some(&existing_id) = existing_by_path.get(&norm_key) {
            targets.push(BatchFontTarget {
                id: existing_id,
                path: path_str,
                display_name: display,
                raw_name: fname,
            });
            continue;
        }

        let is_arabic =
            meta.coverage.supports_arabic || meta.family.to_lowercase().contains("arabic");
        let is_latin = meta.coverage.supports_latin;
        let is_bilingual = is_arabic && is_latin;
        let weight = if meta.weight_class > 0 {
            meta.weight_class
        } else {
            style_to_weight(Some(&meta.subfamily))
        };

        let record = FontRecord {
            id: next_id,
            name: fname.clone(),
            path: path_str.clone(),
            category: if is_arabic {
                "01 - Arabic Fonts".to_string()
            } else {
                "02 - English Fonts".to_string()
            },
            sub_category: Some("Essential Designer 800".to_string()),
            family: Some(meta.family),
            format: meta.format,
            size,
            is_arabic,
            is_latin,
            is_bilingual,
            is_variable: meta.is_variable,
            weight,
            source: "google".to_string(),
            is_active: false,
            is_favorite: false,
            display_name: Some(display.clone()),
            style: Some(meta.subfamily),
            post_script_name: Some(meta.postscript_name),
            glyph_count: Some(meta.glyph_count as usize),
            has_tashkeel: meta.coverage.has_tashkeel,
            has_extended_arabic: meta.coverage.has_extended_arabic,
            has_arabic_numerals: meta.coverage.has_arabic_numerals,
            has_western_numerals: meta.coverage.has_western_numerals,
            is_local: true,
        };

        existing_by_path.insert(norm_key, next_id);
        st.fonts.push(record);
        added_any = true;

        targets.push(BatchFontTarget {
            id: next_id,
            path: path_str,
            display_name: display,
            raw_name: fname,
        });
        next_id += 1;
    }

    if added_any {
        st.save_user_library_index();
    }

    targets
}

fn execute_essential_designer_install(
    job_id: &str,
    state: Arc<RwLock<AppState>>,
    selected_categories: Vec<EssentialDesignerCategory>,
    clean_scope: String,
    explicit_max_fonts: Option<usize>,
    cancel_flag: Arc<AtomicBool>,
) -> BatchResultPayload {
    let started = Instant::now();
    let selected_cat_ids: HashSet<&'static str> =
        selected_categories.iter().map(|c| c.id()).collect();

    let catalog = crate::engine::health::get_essential_designer_categories();
    let mut selected_families: Vec<String> = Vec::new();
    for cat in catalog {
        if selected_cat_ids.contains(cat.id.as_str()) {
            selected_families.extend(cat.families);
        }
    }
    let selected_family_set: HashSet<String> = selected_families.iter().cloned().collect();

    // =========================================================================
    // STEP 1 / 3: Scan installed Windows fonts + collect local matching files
    // =========================================================================
    update_batch_job(job_id, |p| {
        p.step_index = Some(1);
        p.step_total = Some(3);
        p.phase = "scanning".to_string();
        p.percent = 2;
        p.local_ready_count = Some(0);
        p.downloaded_count = Some(0);
        p.already_installed_count = Some(0);
        p.message = format!(
            "Step 1/3: Scanning installed Windows fonts & local library for {} Essential Designer families...",
            selected_families.len()
        );
    });

    let windows_fonts = SystemHealthChecker::enumerate_windows_fonts();
    let mut installed_filenames_lower: HashSet<String> =
        HashSet::with_capacity(windows_fonts.len());
    let mut installed_families_present: HashSet<&'static str> = HashSet::new();
    let mut already_installed_essential_fonts = 0usize;

    for wf in &windows_fonts {
        if let Some(fname) = Path::new(&wf.path).file_name().and_then(|f| f.to_str()) {
            installed_filenames_lower.insert(fname.to_ascii_lowercase());
        }
        if let Some((canonical, _)) = match_essential_designer_family(&wf.name, &wf.family) {
            installed_families_present.insert(canonical);
            already_installed_essential_fonts += 1;
        }
    }

    let already_installed_families_count = selected_families
        .iter()
        .filter(|fam| installed_families_present.contains(fam.as_str()))
        .count();
    let families_needing_install = selected_families
        .len()
        .saturating_sub(already_installed_families_count);

    // Respect explicit maxFonts when supplied; otherwise budget cleanly toward the ~800 target
    // while guaranteeing every missing selected family receives at least 1 font cut.
    let max_fonts = match explicit_max_fonts {
        Some(explicit) => explicit.clamp(1, 2000),
        None => {
            let remaining_to_target =
                ESSENTIAL_DESIGNER_TARGET_FONTS.saturating_sub(already_installed_essential_fonts);
            remaining_to_target
                .max(families_needing_install)
                .clamp(1, ESSENTIAL_DESIGNER_TARGET_FONTS)
        }
    };
    let per_family_cap = if families_needing_install == 0 {
        DEFAULT_MAX_WEIGHTS_PER_FAMILY
    } else if explicit_max_fonts.is_none()
        && max_fonts < families_needing_install.saturating_mul(4)
    {
        (max_fonts / families_needing_install).clamp(1, DEFAULT_MAX_WEIGHTS_PER_FAMILY)
    } else {
        (max_fonts / families_needing_install).clamp(1, DEFAULT_MAX_WEIGHTS_PER_FAMILY)
            .max(if max_fonts >= families_needing_install.saturating_mul(4) {
                DEFAULT_MAX_WEIGHTS_PER_FAMILY
            } else {
                1
            })
    };

    let (local_snapshot, state_data_dir) = {
        let st = state.read().unwrap();
        let locals: Vec<FontRecord> = st
            .fonts
            .iter()
            .filter(|f| is_offline_non_system_font(f))
            .cloned()
            .collect();
        (locals, st.data_dir.clone())
    };

    let configured_google_dir = LibraryStorageManager::get_google_dir();
    let mut candidates_by_family: HashMap<&'static str, Vec<LocalFontCandidate>> = HashMap::new();
    let mut seen_local_paths: HashSet<String> = HashSet::new();

    for lf in local_snapshot {
        let path = PathBuf::from(&lf.path);
        if !path.is_file() || !is_font_file_ext(&path) || !is_valid_font_header(&path) {
            continue;
        }
        let fam_hint = lf.family.as_deref().unwrap_or("");
        let name_hint = lf.display_name.as_deref().unwrap_or(&lf.name);
        let Some((canonical, _)) = match_essential_designer_family(name_hint, fam_hint)
            .or_else(|| match_essential_designer_family(&lf.name, fam_hint))
        else {
            continue;
        };
        if !selected_family_set.contains(canonical) {
            continue;
        }
        let norm_path = normalize_font_path_key(&lf.path);
        if !seen_local_paths.insert(norm_path) {
            continue;
        }
        candidates_by_family
            .entry(canonical)
            .or_default()
            .push(LocalFontCandidate {
                id: lf.id,
                path,
                display_name: lf.display_name.unwrap_or_else(|| lf.name.clone()),
                raw_name: lf.name.clone(),
                weight: if lf.weight > 0 {
                    lf.weight
                } else {
                    style_to_weight(lf.style.as_deref())
                },
                is_italic: is_italic_style_hint(lf.style.as_deref(), &lf.name),
                is_variable: lf.is_variable,
            });
    }

    // Strict local-first recursive disk scan across ALL Fontivo managed directories
    // (EssentialDesigner, Google, Packs, Imported, Custom, Extracted, Downloads)
    // so cached/local fonts are ALWAYS reused with ZERO redundant downloads.
    let managed_dirs = collect_managed_local_font_dirs(&state_data_dir);
    let extra_local_files = scan_managed_font_dirs_recursive(&managed_dirs);
    for gp in extra_local_files {
        if !gp.is_file() || !is_valid_font_header(&gp) {
            continue;
        }
        let norm_path = normalize_font_path_key(&gp.to_string_lossy());
        if seen_local_paths.contains(&norm_path) {
            continue;
        }
        let stem = gp.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let parent_name = gp
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let Some((canonical, _)) = match_essential_designer_family(stem, parent_name)
            .or_else(|| match_essential_designer_family(stem, ""))
        else {
            continue;
        };
        if !selected_family_set.contains(canonical) {
            continue;
        }
        seen_local_paths.insert(norm_path);
        let (weight, is_italic) = GoogleFontsManager::parse_style_weight_italic(stem);
        let is_var = stem.contains('[') || stem.to_ascii_lowercase().contains("variable");
        let display_name = stem.replace('-', " ");
        let raw_name = gp
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("font.ttf")
            .to_string();
        candidates_by_family
            .entry(canonical)
            .or_default()
            .push(LocalFontCandidate {
                id: 0,
                path: gp,
                display_name,
                raw_name,
                weight,
                is_italic,
                is_variable: is_var,
            });
    }

    let mut install_targets: Vec<BatchFontTarget> = Vec::new();
    let mut queued_fnames_lower: HashSet<String> = HashSet::new();
    let mut families_with_local_files: HashSet<String> = HashSet::new();

    for fam in &selected_families {
        if install_targets.len() >= max_fonts {
            break;
        }
        if installed_families_present.contains(fam.as_str()) {
            continue;
        }
        if let Some(cands) = candidates_by_family.remove(fam.as_str()) {
            let selected_cands =
                select_lightweight_family_files(cands, &installed_filenames_lower, per_family_cap);
            if !selected_cands.is_empty() {
                families_with_local_files.insert(fam.clone());
            }
            for cand in selected_cands {
                if install_targets.len() >= max_fonts {
                    break;
                }
                if let Some(fname) = cand.path.file_name().and_then(|f| f.to_str()) {
                    let low = fname.to_ascii_lowercase();
                    if queued_fnames_lower.insert(low) {
                        install_targets.push(BatchFontTarget {
                            id: cand.id,
                            path: cand.path.to_string_lossy().to_string(),
                            display_name: cand.display_name,
                            raw_name: cand.raw_name,
                        });
                    }
                }
            }
        }
    }

    let local_files_count = install_targets.len();

    update_batch_job(job_id, |p| {
        p.step_index = Some(1);
        p.step_total = Some(3);
        p.phase = "scanning".to_string();
        p.percent = 4;
        p.local_ready_count = Some(local_files_count);
        p.downloaded_count = Some(0);
        p.already_installed_count = Some(already_installed_families_count);
        p.message = format!(
            "Step 1/3 complete: {} local library fonts ready ({} families already installed).",
            local_files_count, already_installed_families_count
        );
    });

    // =========================================================================
    // STEP 2 / 3: Fast single-ZIP Pack #16 delivery, then Google Fonts fallback
    // =========================================================================
    let mut missing_families: Vec<String> = selected_families
        .iter()
        .filter(|fam| {
            !installed_families_present.contains(fam.as_str())
                && !families_with_local_files.contains(fam.as_str())
        })
        .cloned()
        .collect();

    let mut downloaded_files_count = 0usize;
    let mut failed_families: Vec<FailedFamilyEntry> = Vec::new();
    let did_download_phase = !missing_families.is_empty() && install_targets.len() < max_fonts;

    if did_download_phase && !cancel_flag.load(Ordering::Relaxed) {
        let pack_016_dir = state_data_dir
            .join("Fonts")
            .join("Packs")
            .join("pack-essential-016");
        let pack_016_alt_dir = LibraryStorageManager::get_packs_dir().join("pack-essential-016");
        let pack_016_already_extracted = [pack_016_dir.as_path(), pack_016_alt_dir.as_path()]
            .iter()
            .any(|d| d.is_dir() && !scan_managed_font_dirs_recursive(&[d.to_path_buf()]).is_empty());

        if !pack_016_already_extracted {
            if let Ok(extracted_paths) = download_and_extract_pack_016(
                job_id,
                &state,
                &pack_016_dir,
                &state_data_dir,
                &cancel_flag,
                local_files_count,
                already_installed_families_count,
                started,
            ) {
                let mut pack_candidates: HashMap<&'static str, Vec<LocalFontCandidate>> =
                    HashMap::new();
                for gp in extracted_paths {
                    if !gp.is_file() || !is_font_file_ext(&gp) || !is_valid_font_header(&gp) {
                        continue;
                    }
                    let stem = gp.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let parent_name = gp
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    let Some((canonical, _)) = match_essential_designer_family(stem, parent_name)
                        .or_else(|| match_essential_designer_family(stem, ""))
                    else {
                        continue;
                    };
                    if !selected_family_set.contains(canonical) {
                        continue;
                    }
                    let (weight, is_italic) = GoogleFontsManager::parse_style_weight_italic(stem);
                    let is_var =
                        stem.contains('[') || stem.to_ascii_lowercase().contains("variable");
                    let display_name = stem.replace('-', " ");
                    let raw_name = gp
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("font.ttf")
                        .to_string();
                    pack_candidates
                        .entry(canonical)
                        .or_default()
                        .push(LocalFontCandidate {
                            id: 0,
                            path: gp,
                            display_name,
                            raw_name,
                            weight,
                            is_italic,
                            is_variable: is_var,
                        });
                }

                for fam in &missing_families {
                    if install_targets.len() >= max_fonts {
                        break;
                    }
                    if let Some(cands) = pack_candidates.remove(fam.as_str()) {
                        let selected_cands = select_lightweight_family_files(
                            cands,
                            &installed_filenames_lower,
                            per_family_cap,
                        );
                        if !selected_cands.is_empty() {
                            families_with_local_files.insert(fam.clone());
                        }
                        for cand in selected_cands {
                            if install_targets.len() >= max_fonts {
                                break;
                            }
                            if let Some(fname) = cand.path.file_name().and_then(|f| f.to_str()) {
                                let low = fname.to_ascii_lowercase();
                                if queued_fnames_lower.insert(low) {
                                    downloaded_files_count += 1;
                                    install_targets.push(BatchFontTarget {
                                        id: cand.id,
                                        path: cand.path.to_string_lossy().to_string(),
                                        display_name: cand.display_name,
                                        raw_name: cand.raw_name,
                                    });
                                }
                            }
                        }
                    }
                }

                missing_families.retain(|fam| {
                    !installed_families_present.contains(fam.as_str())
                        && !families_with_local_files.contains(fam.as_str())
                });
            }
        }
    }

    if !missing_families.is_empty()
        && install_targets.len() < max_fonts
        && !cancel_flag.load(Ordering::Relaxed)
    {
        let total_missing = missing_families.len();
        update_batch_job(job_id, |p| {
            p.step_index = Some(2);
            p.step_total = Some(3);
            p.phase = "downloading".to_string();
            p.total = total_missing;
            p.processed = 0;
            p.percent = 5;
            p.local_ready_count = Some(local_files_count);
            p.downloaded_count = Some(0);
            p.already_installed_count = Some(already_installed_families_count);
            p.message = format!(
                "Step 2/3: Downloading {} missing families from Google Fonts ({} local files ready)...",
                total_missing, local_files_count
            );
        });

        let (gf_catalog, _) = GoogleFontsManager::get_full_catalog(false);
        let variant_map: HashMap<String, Vec<String>> = gf_catalog
            .into_iter()
            .map(|entry| (entry.family.to_ascii_lowercase(), entry.variants))
            .collect();

        let dl_started = Instant::now();
        let cursor = AtomicUsize::new(0);
        let done_families = AtomicUsize::new(0);
        let dl_files_live = AtomicUsize::new(0);
        let total_budget_used = AtomicUsize::new(install_targets.len());
        let collected_downloads: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
        let failed_families_shared: Mutex<Vec<FailedFamilyEntry>> = Mutex::new(Vec::new());
        let last_update = Mutex::new(Instant::now());

        let worker_count = MAX_DOWNLOAD_WORKERS.min(total_missing).max(1);
        let google_dir = configured_google_dir.clone();

        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                let missing_ref = &missing_families;
                let variant_ref = &variant_map;
                let google_ref = &google_dir;
                let cursor_ref = &cursor;
                let done_ref = &done_families;
                let dl_files_ref = &dl_files_live;
                let budget_ref = &total_budget_used;
                let collected_ref = &collected_downloads;
                let failed_ref = &failed_families_shared;
                let gate_ref = &last_update;
                let cancel_ref = &cancel_flag;

                scope.spawn(move || loop {
                    if cancel_ref.load(Ordering::Relaxed) {
                        break;
                    }
                    if budget_ref.load(Ordering::Relaxed) >= max_fonts {
                        break;
                    }
                    let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= missing_ref.len() {
                        break;
                    }

                    let family = &missing_ref[idx];
                    let remaining = max_fonts.saturating_sub(budget_ref.load(Ordering::Relaxed));
                    if remaining == 0 {
                        break;
                    }
                    let cap = per_family_cap.min(remaining);
                    let variants_opt = variant_ref
                        .get(&family.to_ascii_lowercase())
                        .map(|v| v.as_slice());

                    match download_essential_family_files(
                        family,
                        variants_opt,
                        google_ref,
                        cap,
                        cancel_ref,
                    ) {
                        Ok(paths) if !paths.is_empty() => {
                            let added = paths.len();
                            budget_ref.fetch_add(added, Ordering::Relaxed);
                            dl_files_ref.fetch_add(added, Ordering::Relaxed);
                            let mut guard = collected_ref.lock().unwrap_or_else(|e| e.into_inner());
                            guard.extend(paths);
                        }
                        Ok(_) => {
                            if !cancel_ref.load(Ordering::Relaxed) {
                                let mut fguard =
                                    failed_ref.lock().unwrap_or_else(|e| e.into_inner());
                                fguard.push(FailedFamilyEntry {
                                    family: family.clone(),
                                    reason: "Download failed or no valid font files returned"
                                        .to_string(),
                                });
                            }
                        }
                        Err(reason) => {
                            if !cancel_ref.load(Ordering::Relaxed) {
                                let mut fguard =
                                    failed_ref.lock().unwrap_or_else(|e| e.into_inner());
                                fguard.push(FailedFamilyEntry {
                                    family: family.clone(),
                                    reason,
                                });
                            }
                        }
                    }

                    let completed_now = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Ok(mut ts) = gate_ref.try_lock() {
                        if ts.elapsed().as_millis() >= 150 || completed_now == missing_ref.len() {
                            *ts = Instant::now();
                            let elapsed = dl_started.elapsed().as_secs_f64();
                            let speed = if elapsed > 0.05 {
                                (completed_now as f64 / elapsed * 10.0).round() / 10.0
                            } else {
                                0.0
                            };
                            let eta = if speed > 0.05 && missing_ref.len() > completed_now {
                                (((missing_ref.len() - completed_now) as f64 / speed) * 10.0)
                                    .round()
                                    / 10.0
                            } else {
                                0.0
                            };
                            let pct = 5
                                + (((completed_now as f64 / missing_ref.len().max(1) as f64) * 45.0)
                                    .round() as u8);
                            let live_dl_count = dl_files_ref.load(Ordering::Relaxed);
                            update_batch_job(job_id, |p| {
                                p.step_index = Some(2);
                                p.step_total = Some(3);
                                p.phase = "downloading".to_string();
                                p.total = missing_ref.len();
                                p.processed = completed_now;
                                p.percent = pct.min(50);
                                p.fonts_per_sec = speed;
                                p.eta_seconds = eta;
                                p.elapsed_seconds =
                                    (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
                                p.current_font = family.clone();
                                p.local_ready_count = Some(local_files_count);
                                p.downloaded_count = Some(live_dl_count);
                                p.already_installed_count = Some(already_installed_families_count);
                                p.message = format!(
                                    "Step 2/3: Downloading from Google Fonts ({}/{}) — {}...",
                                    completed_now,
                                    missing_ref.len(),
                                    family
                                );
                            });
                        }
                    }
                });
            }
        });

        let downloaded_paths = collected_downloads
            .into_inner()
            .unwrap_or_else(|e| e.into_inner());
        downloaded_files_count += downloaded_paths.len();
        failed_families = failed_families_shared
            .into_inner()
            .unwrap_or_else(|e| e.into_inner());
        failed_families.sort_by(|a, b| a.family.cmp(&b.family));

        let new_targets = index_downloaded_fonts_into_state(&state, &downloaded_paths);
        for t in new_targets {
            if install_targets.len() >= max_fonts {
                break;
            }
            if let Some(fname) = Path::new(&t.path).file_name().and_then(|f| f.to_str()) {
                let low = fname.to_ascii_lowercase();
                if !installed_filenames_lower.contains(&low)
                    && !is_protected_system_font(&t.display_name, &t.raw_name, &t.path)
                    && queued_fnames_lower.insert(low)
                {
                    install_targets.push(t);
                }
            }
        }
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
        let msg = format!(
            "Cancelled Essential Designer installation after {:.1}s ({} local ready, {} downloaded).",
            elapsed_final, local_files_count, downloaded_files_count
        );
        update_batch_job(job_id, |p| {
            p.status = "cancelled".to_string();
            p.phase = "cancelled".to_string();
            p.cancelled = true;
            p.eta_seconds = 0.0;
            p.elapsed_seconds = elapsed_final;
            p.local_ready_count = Some(local_files_count);
            p.downloaded_count = Some(downloaded_files_count);
            p.already_installed_count = Some(already_installed_families_count);
            p.failed_families = Some(failed_families.clone());
            p.message = msg.clone();
        });
        return BatchResultPayload {
            success: false,
            elevated: false,
            cancelled: true,
            scope: clean_scope,
            total: install_targets.len(),
            processed: 0,
            succeeded: 0,
            skipped: 0,
            failed: failed_families.len(),
            scheduled_reboot: 0,
            elapsed_seconds: elapsed_final,
            message: msg,
            error: None,
            backup_id: None,
            succeeded_ids: Vec::new(),
            removed_ids: Vec::new(),
        };
    }

    if install_targets.is_empty() {
        let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
        let failed_count = failed_families.len();
        let msg = if missing_families.is_empty() && failed_count == 0 {
            format!(
                "All {} selected Essential Designer families are already installed in Windows.",
                already_installed_families_count
            )
        } else if failed_count > 0 {
            format!(
                "No new Essential Designer fonts could be installed ({} families already installed, {} families failed to download).",
                already_installed_families_count, failed_count
            )
        } else {
            format!(
                "No new Essential Designer font files required installation ({} families already installed).",
                already_installed_families_count
            )
        };
        update_batch_job(job_id, |p| {
            p.step_index = Some(3);
            p.step_total = Some(3);
            p.status = "completed".to_string();
            p.phase = "done".to_string();
            p.percent = 100;
            p.skipped = already_installed_families_count;
            p.failed = failed_count;
            p.eta_seconds = 0.0;
            p.elapsed_seconds = elapsed_final;
            p.local_ready_count = Some(local_files_count);
            p.downloaded_count = Some(downloaded_files_count);
            p.already_installed_count = Some(already_installed_families_count);
            p.failed_families = Some(failed_families.clone());
            p.message = msg.clone();
        });
        return BatchResultPayload {
            success: true,
            elevated: false,
            cancelled: false,
            scope: clean_scope,
            total: 0,
            processed: 0,
            succeeded: 0,
            skipped: already_installed_families_count,
            failed: failed_count,
            scheduled_reboot: 0,
            elapsed_seconds: elapsed_final,
            message: msg,
            error: None,
            backup_id: None,
            succeeded_ids: Vec::new(),
            removed_ids: Vec::new(),
        };
    }

    // =========================================================================
    // STEP 3 / 3: Batch-install permanently into Windows (System via UAC or User)
    // =========================================================================
    let target_count = install_targets.len();
    let pct_base: u8 = if did_download_phase { 50 } else { 5 };
    let pct_span: u8 = 98u8.saturating_sub(pct_base);

    let map_install_phase = |phase: &str| -> String {
        if phase == "processing" {
            "installing".to_string()
        } else {
            phase.to_string()
        }
    };
    let map_install_percent = |raw_pct: u8| -> u8 {
        pct_base
            .saturating_add(((raw_pct as u16 * pct_span as u16) / 100) as u8)
            .min(98)
    };

    let spec = BatchInstallSpec {
        targets: install_targets,
        scope: clean_scope.clone(),
    };

    let needs_uac = {
        #[cfg(windows)]
        {
            clean_scope == "system" && !SystemHealthChecker::is_running_as_admin()
        }
        #[cfg(not(windows))]
        {
            false
        }
    };

    let install_result: Result<BatchResultPayload, String> = if needs_uac {
        update_batch_job(job_id, |p| {
            p.step_index = Some(3);
            p.step_total = Some(3);
            p.phase = "elevating".to_string();
            p.total = target_count;
            p.processed = 0;
            p.percent = pct_base;
            p.local_ready_count = Some(local_files_count);
            p.downloaded_count = Some(downloaded_files_count);
            p.already_installed_count = Some(already_installed_families_count);
            p.failed_families = Some(failed_families.clone());
            p.message = format!(
                "Step 3/3: Requesting Windows Administrator permission (UAC) to install {} Essential Designer fonts into C:\\Windows\\Fonts...",
                target_count
            );
        });

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        let spec_file =
            std::env::temp_dir().join(format!("fontivo_essential_spec_{}_{}.json", pid, ts));
        let cancel_file =
            std::env::temp_dir().join(format!("fontivo_essential_cancel_{}_{}.flag", pid, ts));
        attach_job_cancel_file(job_id, cancel_file.clone());

        let write_res = serde_json::to_string(&spec)
            .map_err(|e| e.to_string())
            .and_then(|json| fs::write(&spec_file, json).map_err(|e| e.to_string()));

        match write_res {
            Err(e) => Err(format!("Failed to prepare elevated install spec: {}", e)),
            Ok(()) => {
                let spec_str = spec_file.to_string_lossy().to_string();
                let jid = job_id.to_string();
                let failed_for_cb = failed_families.clone();
                let uac_res = SystemHealthChecker::run_elevated_worker_with_progress(
                    &["--elevated-batch-install", &spec_str],
                    &cancel_flag,
                    &cancel_file,
                    move |snap| {
                        let mapped_phase = map_install_phase(&snap.phase);
                        let mapped_pct = map_install_percent(snap.percent);
                        update_batch_job(&jid, |p| {
                            p.step_index = Some(3);
                            p.step_total = Some(3);
                            p.phase = mapped_phase;
                            p.total = snap.total;
                            p.processed = snap.processed;
                            p.succeeded = snap.succeeded;
                            p.skipped = snap.skipped;
                            p.failed = snap.failed;
                            p.percent = mapped_pct;
                            p.fonts_per_sec = snap.fonts_per_sec;
                            p.eta_seconds = snap.eta_seconds;
                            p.elapsed_seconds =
                                (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
                            p.current_font = snap.current_font;
                            p.elevated = true;
                            p.local_ready_count = Some(local_files_count);
                            p.downloaded_count = Some(downloaded_files_count);
                            p.already_installed_count = Some(already_installed_families_count);
                            p.failed_families = Some(failed_for_cb.clone());
                            p.message = snap.message;
                        });
                    },
                );
                let _ = fs::remove_file(&spec_file);
                let _ = fs::remove_file(&cancel_file);

                match uac_res {
                    Ok(val) => serde_json::from_value::<BatchResultPayload>(val)
                        .map_err(|e| format!("Invalid elevated batch install response: {}", e)),
                    Err(ElevatedError::Cancelled(msg)) => {
                        let elapsed_final =
                            (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
                        update_batch_job(job_id, |p| {
                            p.step_index = Some(3);
                            p.step_total = Some(3);
                            p.status = "cancelled".to_string();
                            p.phase = "cancelled".to_string();
                            p.cancelled = true;
                            p.eta_seconds = 0.0;
                            p.elapsed_seconds = elapsed_final;
                            p.local_ready_count = Some(local_files_count);
                            p.downloaded_count = Some(downloaded_files_count);
                            p.already_installed_count = Some(already_installed_families_count);
                            p.failed_families = Some(failed_families.clone());
                            p.message = msg.clone();
                        });
                        return BatchResultPayload {
                            success: false,
                            elevated: false,
                            cancelled: true,
                            scope: clean_scope,
                            total: target_count,
                            processed: 0,
                            succeeded: 0,
                            skipped: 0,
                            failed: 0,
                            scheduled_reboot: 0,
                            elapsed_seconds: elapsed_final,
                            message: msg,
                            error: None,
                            backup_id: None,
                            succeeded_ids: Vec::new(),
                            removed_ids: Vec::new(),
                        };
                    }
                    Err(ElevatedError::Failed(e)) => Err(e),
                }
            }
        }
    } else {
        update_batch_job(job_id, |p| {
            p.step_index = Some(3);
            p.step_total = Some(3);
            p.phase = "installing".to_string();
            p.total = target_count;
            p.processed = 0;
            p.percent = pct_base;
            p.local_ready_count = Some(local_files_count);
            p.downloaded_count = Some(downloaded_files_count);
            p.already_installed_count = Some(already_installed_families_count);
            p.failed_families = Some(failed_families.clone());
            p.message = format!(
                "Step 3/3: Installing {} Essential Designer fonts permanently...",
                target_count
            );
        });

        let jid = job_id.to_string();
        let failed_for_cb = failed_families.clone();
        let payload = run_turbo_install_worker(&spec, &cancel_flag, None, move |snap| {
            let mapped_phase = map_install_phase(&snap.phase);
            let mapped_pct = map_install_percent(snap.percent);
            update_batch_job(&jid, |p| {
                p.step_index = Some(3);
                p.step_total = Some(3);
                p.phase = mapped_phase;
                p.total = snap.total;
                p.processed = snap.processed;
                p.succeeded = snap.succeeded;
                p.skipped = snap.skipped;
                p.failed = snap.failed;
                p.percent = mapped_pct;
                p.fonts_per_sec = snap.fonts_per_sec;
                p.eta_seconds = snap.eta_seconds;
                p.elapsed_seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
                p.current_font = snap.current_font.clone();
                p.elevated = snap.elevated;
                p.local_ready_count = Some(local_files_count);
                p.downloaded_count = Some(downloaded_files_count);
                p.already_installed_count = Some(already_installed_families_count);
                p.failed_families = Some(failed_for_cb.clone());
                p.message = snap.message.clone();
            });
        });
        Ok(payload)
    };

    // =========================================================================
    // STEP 4: Refresh AppState system fonts & finalize job report
    // =========================================================================
    match install_result {
        Ok(mut res) => {
            if res.succeeded > 0 {
                update_batch_job(job_id, |p| {
                    p.step_index = Some(3);
                    p.step_total = Some(3);
                    p.phase = "syncing".to_string();
                    p.percent = 99;
                    p.local_ready_count = Some(local_files_count);
                    p.downloaded_count = Some(downloaded_files_count);
                    p.already_installed_count = Some(already_installed_families_count);
                    p.failed_families = Some(failed_families.clone());
                    p.message = "Synchronizing Windows Fonts & Fontivo library...".to_string();
                });
                {
                    let mut st = state.write().unwrap();
                    let _ = st.refresh_system_fonts();
                }
                SystemHealthChecker::invalidate_health_report_cache();
            }

            let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
            res.elapsed_seconds = elapsed_final;
            if res.success && !res.cancelled {
                let failed_fam_note = if failed_families.is_empty() {
                    String::new()
                } else {
                    format!(", {} families failed", failed_families.len())
                };
                res.message = format!(
                    "Installed {} Essential Designer fonts ({} local, {} Google Fonts, {} families already installed{}) in {:.1}s",
                    res.succeeded,
                    local_files_count,
                    downloaded_files_count,
                    already_installed_families_count,
                    failed_fam_note,
                    elapsed_final
                );
            }

            update_batch_job(job_id, |p| {
                p.step_index = Some(3);
                p.step_total = Some(3);
                p.status = if res.cancelled {
                    "cancelled".to_string()
                } else if res.success {
                    "completed".to_string()
                } else {
                    "failed".to_string()
                };
                p.phase = if res.cancelled {
                    "cancelled".to_string()
                } else if res.success {
                    "done".to_string()
                } else {
                    "failed".to_string()
                };
                p.total = res.total;
                p.processed = res.processed;
                p.succeeded = res.succeeded;
                p.skipped = res.skipped;
                p.failed = res.failed;
                p.scheduled_reboot = res.scheduled_reboot;
                p.percent = if res.cancelled { p.percent } else { 100 };
                p.eta_seconds = 0.0;
                p.elapsed_seconds = elapsed_final;
                p.elevated = res.elevated;
                p.cancelled = res.cancelled;
                p.local_ready_count = Some(local_files_count);
                p.downloaded_count = Some(downloaded_files_count);
                p.already_installed_count = Some(already_installed_families_count);
                p.failed_families = Some(failed_families.clone());
                p.message = res.message.clone();
                p.error = res.error.clone();
            });
            res
        }
        Err(err_msg) => {
            let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
            update_batch_job(job_id, |p| {
                p.step_index = Some(3);
                p.step_total = Some(3);
                p.status = "failed".to_string();
                p.phase = "failed".to_string();
                p.eta_seconds = 0.0;
                p.elapsed_seconds = elapsed_final;
                p.local_ready_count = Some(local_files_count);
                p.downloaded_count = Some(downloaded_files_count);
                p.already_installed_count = Some(already_installed_families_count);
                p.failed_families = Some(failed_families.clone());
                p.error = Some(err_msg.clone());
                p.message = err_msg.clone();
            });
            BatchResultPayload {
                success: false,
                elevated: false,
                cancelled: false,
                scope: clean_scope,
                total: target_count,
                processed: 0,
                succeeded: 0,
                skipped: 0,
                failed: target_count,
                scheduled_reboot: 0,
                elapsed_seconds: elapsed_final,
                message: err_msg.clone(),
                error: Some(err_msg),
                backup_id: None,
                succeeded_ids: Vec::new(),
                removed_ids: Vec::new(),
            }
        }
    }
}

/// `POST /api/system/essential-designer/install`
/// Installs the curated Essential Designer ~800 pack (from local library + parallel Google Fonts download)
/// into Windows System (`C:\Windows\Fonts`, single UAC) or User (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`)
/// using the async batch job engine with live progress & cancellation.
pub fn handle_install_essential_designer(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let body = read_body(&mut req);
    let payload: InstallEssentialDesignerPayload = serde_json::from_str(&body).unwrap_or_default();

    let selected_categories = match parse_selected_categories(payload.categories.as_deref()) {
        Ok(cats) => cats,
        Err(err) => {
            respond_json(
                req,
                400,
                serde_json::json!({ "success": false, "error": err }),
                cors_origin,
                json_header,
            );
            return;
        }
    };

    let clean_scope = match payload
        .scope
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
    {
        Some(ref s) if s == "user" => "user".to_string(),
        _ => "system".to_string(),
    };
    let explicit_max_fonts = payload.max_fonts.map(|m| m.clamp(1, 2000));
    let is_async = payload.is_async.unwrap_or(true);

    let owner_dir = {
        let st = state.read().unwrap();
        st.data_dir.to_string_lossy().to_string()
    };

    // Reuse an already-running Essential Designer install job for this workspace to prevent duplicates
    if is_async {
        if let Some(existing) = list_batch_jobs_for_owner(&owner_dir).into_iter().find(|j| {
            j.kind == ESSENTIAL_JOB_KIND && matches!(j.status.as_str(), "running" | "queued")
        }) {
            respond_json(
                req,
                200,
                serde_json::json!({
                    "success": true,
                    "async": true,
                    "jobId": existing.job_id,
                    "job": existing
                }),
                cors_origin,
                json_header,
            );
            return;
        }
    }

    let (job, cancel_flag) = create_batch_job_for_owner(
        Some(owner_dir),
        ESSENTIAL_JOB_KIND,
        &clean_scope,
        0,
        "Preparing Essential Designer ~800 workstation font pack...",
    );
    let job_id = job.job_id.clone();

    if is_async {
        let state_bg = Arc::clone(state);
        let jid_bg = job_id.clone();
        std::thread::spawn(move || {
            let _ = execute_essential_designer_install(
                &jid_bg,
                state_bg,
                selected_categories,
                clean_scope,
                explicit_max_fonts,
                cancel_flag,
            );
        });

        let snapshot: BatchJobProgress = get_batch_job(&job_id).unwrap_or(job);
        respond_json(
            req,
            200,
            serde_json::json!({
                "success": true,
                "async": true,
                "jobId": snapshot.job_id,
                "job": snapshot
            }),
            cors_origin,
            json_header,
        );
        return;
    }

    let res = execute_essential_designer_install(
        &job_id,
        Arc::clone(state),
        selected_categories,
        clean_scope,
        explicit_max_fonts,
        cancel_flag,
    );
    let job_snapshot = get_batch_job(&job_id);
    respond_json(
        req,
        200,
        serde_json::json!({
            "success": res.success,
            "async": false,
            "jobId": job_id,
            "scope": res.scope,
            "installedCount": res.succeeded,
            "skippedCount": res.skipped,
            "failedCount": res.failed,
            "total": res.total,
            "elapsedSeconds": res.elapsed_seconds,
            "localReadyCount": job_snapshot.as_ref().and_then(|j| j.local_ready_count).unwrap_or(0),
            "downloadedCount": job_snapshot.as_ref().and_then(|j| j.downloaded_count).unwrap_or(0),
            "alreadyInstalledCount": job_snapshot.as_ref().and_then(|j| j.already_installed_count).unwrap_or(0),
            "failedFamilies": job_snapshot.as_ref().and_then(|j| j.failed_families.clone()).unwrap_or_default(),
            "message": res.message,
            "error": res.error
        }),
        cors_origin,
        json_header,
    );
}

#[allow(clippy::too_many_arguments)]
fn download_and_extract_pack_016(
    job_id: &str,
    state: &Arc<RwLock<AppState>>,
    pack_016_dir: &Path,
    state_data_dir: &Path,
    cancel_flag: &Arc<AtomicBool>,
    local_files_count: usize,
    already_installed_families_count: usize,
    started: Instant,
) -> Result<Vec<PathBuf>, String> {
    use std::io::{Read, Write};

    let (manifest, _, _) = crate::engine::FontPackManifest::fetch_remote_or_default();
    let pack = manifest
        .packs
        .into_iter()
        .find(|p| p.id == "pack-essential-016")
        .or_else(|| {
            crate::engine::FontPackManifest::default_manifest()
                .packs
                .into_iter()
                .find(|p| p.id == "pack-essential-016")
        })
        .ok_or_else(|| "pack-essential-016 not found in manifest".to_string())?;

    let cache_dir = state_data_dir.join("Cache").join("PackArchives");
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let part_file = cache_dir.join("fontivo-essential-016.zip.part");

    update_batch_job(job_id, |p| {
        p.step_index = Some(2);
        p.step_total = Some(3);
        p.phase = "downloading".to_string();
        p.percent = 6;
        p.local_ready_count = Some(local_files_count);
        p.already_installed_count = Some(already_installed_families_count);
        p.current_font = "pack-essential-016.zip".to_string();
        p.message = "Step 2/3: Downloading Essential Designer Pack #16 (single ZIP bundle)...".to_string();
    });

    let agent = ureq::builder()
        .timeout_connect(Duration::from_secs(25))
        .timeout_read(Duration::from_secs(180))
        .build();
    let resp = agent
        .get(&pack.download_url)
        .set("User-Agent", "Fontivo-App/1.2.3")
        .call()
        .map_err(|e| format!("Pack #16 download failed: {}", e))?;

    let total_bytes = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(pack.compressed_size);

    let mut reader = resp.into_reader();
    let mut out = fs::File::create(&part_file).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 65_536];
    let mut downloaded: u64 = 0;
    let mut last_tick = Instant::now();

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(out);
            let _ = fs::remove_file(&part_file);
            return Err("Cancelled".to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        if last_tick.elapsed().as_millis() >= 200 {
            last_tick = Instant::now();
            let pct = if total_bytes > 0 {
                6 + ((downloaded as f64 / total_bytes as f64) * 29.0).round() as u8
            } else {
                20
            };
            let mb_done = downloaded as f64 / (1024.0 * 1024.0);
            let mb_total = total_bytes.max(1) as f64 / (1024.0 * 1024.0);
            update_batch_job(job_id, |p| {
                p.percent = pct.min(35);
                p.elapsed_seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
                p.message = format!(
                    "Step 2/3: Downloading Essential Designer Pack #16 ({:.1} / {:.1} MB)...",
                    mb_done, mb_total
                );
            });
        }
    }
    drop(out);

    update_batch_job(job_id, |p| {
        p.phase = "verifying".to_string();
        p.percent = 36;
        p.message = "Step 2/3: Verifying Pack #16 SHA-256 & extracting...".to_string();
    });

    match crate::engine::DownloadManager::verify_sha256(&part_file, &pack.sha256) {
        Ok(true) => {}
        Ok(false) => {
            let _ = fs::remove_file(&part_file);
            return Err("Pack #16 SHA-256 verification failed".to_string());
        }
        Err(e) => {
            let _ = fs::remove_file(&part_file);
            return Err(e);
        }
    }

    let archive_file = fs::File::open(&part_file).map_err(|e| e.to_string())?;
    let report = crate::engine::SafeZipExtractor::extract(
        archive_file,
        pack_016_dir,
        Some(pack.uncompressed_size * 2 + (100 * 1024 * 1024)),
        Some(50_000),
        |_, _, _| {},
    );
    let _ = fs::remove_file(&part_file);

    let report = report?;
    let font_paths: Vec<PathBuf> = report
        .extracted_files
        .into_iter()
        .filter(|p| is_font_file_ext(p) && is_valid_font_header(p))
        .collect();

    if !font_paths.is_empty() {
        let _ = index_downloaded_fonts_into_state(state, &font_paths);
    }

    update_batch_job(job_id, |p| {
        p.percent = 45;
        p.downloaded_count = Some(font_paths.len());
        p.message = format!(
            "Step 2/3: Extracted {} fonts from Essential Designer Pack #16.",
            font_paths.len()
        );
    });

    Ok(font_paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_css2_font_faces_extracts_multi_weight_ttfs() {
        let css = r#"
@font-face {
  font-family: 'Inter';
  font-style: normal;
  font-weight: 400;
  src: url(https://fonts.gstatic.com/s/inter/v18/Inter-Regular.ttf) format('truetype');
}
@font-face {
  font-family: 'Inter';
  font-style: normal;
  font-weight: 700;
  src: url(https://fonts.gstatic.com/s/inter/v18/Inter-Bold.ttf) format('truetype');
}
@font-face {
  font-family: 'Inter';
  font-style: italic;
  font-weight: 400;
  src: url(https://fonts.gstatic.com/s/inter/v18/Inter-Italic.ttf) format('truetype');
}
"#;
        let parsed = parse_css2_font_faces(css);
        assert_eq!(parsed.len(), 3);
        assert_eq!(
            parsed[0],
            (
                400,
                false,
                "https://fonts.gstatic.com/s/inter/v18/Inter-Regular.ttf".to_string()
            )
        );
        assert_eq!(
            parsed[1],
            (
                700,
                false,
                "https://fonts.gstatic.com/s/inter/v18/Inter-Bold.ttf".to_string()
            )
        );
        assert_eq!(
            parsed[2],
            (
                400,
                true,
                "https://fonts.gstatic.com/s/inter/v18/Inter-Italic.ttf".to_string()
            )
        );
    }

    #[test]
    fn test_select_lightweight_family_files_caps_and_skips_installed() {
        let mut installed = HashSet::new();
        installed.insert("inter-regular.ttf".to_string());

        let cands = vec![
            LocalFontCandidate {
                id: 1,
                path: PathBuf::from("C:\\tmp\\Inter-Regular.ttf"),
                display_name: "Inter Regular".to_string(),
                raw_name: "Inter-Regular.ttf".to_string(),
                weight: 400,
                is_italic: false,
                is_variable: false,
            },
            LocalFontCandidate {
                id: 2,
                path: PathBuf::from("C:\\tmp\\Inter-Bold.ttf"),
                display_name: "Inter Bold".to_string(),
                raw_name: "Inter-Bold.ttf".to_string(),
                weight: 700,
                is_italic: false,
                is_variable: false,
            },
            LocalFontCandidate {
                id: 3,
                path: PathBuf::from("C:\\tmp\\Inter-Medium.ttf"),
                display_name: "Inter Medium".to_string(),
                raw_name: "Inter-Medium.ttf".to_string(),
                weight: 500,
                is_italic: false,
                is_variable: false,
            },
            LocalFontCandidate {
                id: 4,
                path: PathBuf::from("C:\\tmp\\Inter-ThinItalic.ttf"),
                display_name: "Inter Thin Italic".to_string(),
                raw_name: "Inter-ThinItalic.ttf".to_string(),
                weight: 100,
                is_italic: true,
                is_variable: false,
            },
        ];

        let chosen = select_lightweight_family_files(cands, &installed, 2);
        assert_eq!(chosen.len(), 2);
        assert_eq!(chosen[0].weight, 700);
        assert_eq!(chosen[1].weight, 500);
    }

    #[test]
    fn test_build_essential_designer_status_contract() {
        let win_fonts = vec![
            WindowsFontItem {
                id: "win-1".to_string(),
                name: "Segoe UI".to_string(),
                family: "Segoe UI".to_string(),
                path: "C:\\Windows\\Fonts\\segoeui.ttf".to_string(),
                size: 1000,
                hive: "HKLM".to_string(),
                is_system_core: true,
                is_essential_creative: false,
                is_uninstallable: false,
                pending_reboot_delete: false,
            },
            WindowsFontItem {
                id: "win-2".to_string(),
                name: "Cairo Regular".to_string(),
                family: "Cairo".to_string(),
                path: "C:\\Windows\\Fonts\\Cairo-Regular.ttf".to_string(),
                size: 1000,
                hive: "HKLM".to_string(),
                is_system_core: false,
                is_essential_creative: true,
                is_uninstallable: true,
                pending_reboot_delete: false,
            },
            WindowsFontItem {
                id: "win-3".to_string(),
                name: "Cairo Bold".to_string(),
                family: "Cairo".to_string(),
                path: "C:\\Windows\\Fonts\\Cairo-Bold.ttf".to_string(),
                size: 1000,
                hive: "HKLM".to_string(),
                is_system_core: false,
                is_essential_creative: true,
                is_uninstallable: true,
                pending_reboot_delete: false,
            },
        ];

        let status = build_essential_designer_status(&win_fonts, &[], &[]);
        assert!(status.success);
        assert_eq!(status.target_total_fonts, 1000);
        assert_eq!(status.essential_target_count, 800);
        assert_eq!(status.windows_core_count, 1);
        assert_eq!(status.essential_installed_count, 2);
        assert_eq!(status.installed_families_count, 1);
        assert_eq!(status.local_only_families_count, 0);
        assert_eq!(
            status.installed_families_count
                + status.local_only_families_count
                + status.google_download_families_count,
            status.total_catalog_families
        );
        assert_eq!(status.categories.len(), 5);

        let arabic_cat = status
            .categories
            .iter()
            .find(|c| c.id == "arabic_essential")
            .expect("arabic_essential category");
        assert_eq!(arabic_cat.installed_families_count, 1);
        assert_eq!(arabic_cat.installed_fonts_count, 2);
        assert_eq!(arabic_cat.local_only_families_count, 0);
        assert_eq!(
            arabic_cat.installed_families_count
                + arabic_cat.local_only_families_count
                + arabic_cat.google_download_families_count,
            arabic_cat.family_count
        );
        let cairo = arabic_cat
            .families
            .iter()
            .find(|f| f.name == "Cairo")
            .expect("Cairo family");
        assert!(cairo.installed);

        // Verify exact camelCase JSON keys
        let json = serde_json::to_value(&status).expect("json serialize");
        for key in [
            "success",
            "targetTotalFonts",
            "windowsCoreCount",
            "essentialInstalledCount",
            "essentialTargetCount",
            "localReadyCount",
            "totalCatalogFamilies",
            "installedFamiliesCount",
            "localOnlyFamiliesCount",
            "googleDownloadFamiliesCount",
            "categories",
        ] {
            assert!(
                json.get(key).is_some(),
                "Missing top-level JSON key '{}'",
                key
            );
        }
        let first_cat = &json["categories"][0];
        for key in ["localOnlyFamiliesCount", "googleDownloadFamiliesCount"] {
            assert!(
                first_cat.get(key).is_some(),
                "Missing category JSON key '{}'",
                key
            );
        }
    }

    #[test]
    fn test_parse_selected_categories_validation() {
        let all = parse_selected_categories(None).unwrap();
        assert_eq!(all.len(), 5);

        let subset =
            parse_selected_categories(Some(&["ui_ux".to_string(), "arabic_essential".to_string()]))
                .unwrap();
        assert_eq!(
            subset,
            vec![
                EssentialDesignerCategory::UiUx,
                EssentialDesignerCategory::ArabicEssential
            ]
        );

        let err = parse_selected_categories(Some(&["nonexistent_cat".to_string()]));
        assert!(err.is_err());
    }

    #[test]
    fn test_local_first_recursive_discovery_across_all_managed_folders() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "fontivo_local_first_discovery_{}_{}",
            std::process::id(),
            nanos
        ));
        let _ = fs::remove_dir_all(&root);

        // Place valid TTF headers across ALL 6 Fontivo managed directories (including deeply nested Packs)
        let samples = [
            (
                root.join("Fonts")
                    .join("EssentialDesigner")
                    .join("Inter")
                    .join("Inter-Regular.ttf"),
                "Inter",
            ),
            (
                root.join("Fonts")
                    .join("Google")
                    .join("Josefin Sans")
                    .join("JosefinSans-Bold.ttf"),
                "Josefin Sans",
            ),
            (
                root.join("Fonts")
                    .join("Packs")
                    .join("pack-essential-007")
                    .join("Library")
                    .join("Latin")
                    .join("Families")
                    .join("Montserrat")
                    .join("Montserrat-Bold.ttf"),
                "Montserrat",
            ),
            (
                root.join("Fonts")
                    .join("Imported")
                    .join("Studio")
                    .join("Cairo")
                    .join("Cairo-Regular.ttf"),
                "Cairo",
            ),
            (
                root.join("Fonts")
                    .join("Custom")
                    .join("JetBrainsMono-Regular.ttf"),
                "JetBrains Mono",
            ),
            (
                root.join("Downloads")
                    .join("BigShoulders-Bold.ttf"),
                "Big Shoulders",
            ),
        ];

        for (p, _) in &samples {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, [0x00u8, 0x01, 0x00, 0x00, 0x00, 0x0A]).unwrap();
        }

        let roots = vec![
            root.join("Fonts").join("EssentialDesigner"),
            root.join("Fonts").join("Google"),
            root.join("Fonts").join("Packs"),
            root.join("Fonts").join("Imported"),
            root.join("Fonts").join("Custom"),
            root.join("Downloads"),
        ];
        let discovered = scan_managed_font_dirs_recursive(&roots);
        assert_eq!(discovered.len(), samples.len());

        // Simulate post-"Restore Pure Windows Core Only" state (0 Essential fonts installed in Windows):
        // All 6 families MUST be classified as localOnly (NOT requiring Google Fonts download!)
        let status = build_essential_designer_status(&[], &[], &discovered);
        assert_eq!(status.installed_families_count, 0);
        assert_eq!(status.local_only_families_count, 6);
        assert_eq!(status.local_ready_count, 6);
        assert_eq!(
            status.google_download_families_count,
            status.total_catalog_families - 6
        );

        for (_, fam_name) in &samples {
            let found = status
                .categories
                .iter()
                .flat_map(|c| c.families.iter())
                .find(|f| f.name == *fam_name)
                .unwrap_or_else(|| panic!("Missing family '{}' in catalog status", fam_name));
            assert!(!found.installed);
            assert!(
                found.local_available,
                "Family '{}' must be discovered locally across managed Fontivo directories",
                fam_name
            );
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_pack_016_layout_discovered_locally_under_packs_dir() {
        let uniq = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("fontivo_pack016_test_{}", uniq));
        let p016 = root
            .join("Fonts")
            .join("Packs")
            .join("pack-essential-016")
            .join("ui_ux")
            .join("Inter")
            .join("Inter-Regular.ttf");
        fs::create_dir_all(p016.parent().unwrap()).unwrap();
        fs::write(&p016, [0x00u8, 0x01, 0x00, 0x00, 0x00, 0x0A]).unwrap();

        let roots = collect_managed_local_font_dirs(&root);
        let discovered = scan_managed_font_dirs_recursive(&roots);
        assert!(discovered.iter().any(|p| p == &p016));
        let _ = fs::remove_dir_all(&root);
    }
}
