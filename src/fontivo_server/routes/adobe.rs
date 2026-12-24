use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};
use tiny_http::{Header, Request};

use super::common::{decode_base64_bytes, read_body, respond_json, respond_json_str};
use crate::google::GoogleFontsManager;
use crate::scanner::adobe_scanner::{
    AdobeScanner, DesignFontItem, DesignInspectionResult, ScanMetadata,
};
use crate::server::adobe_listener::{AdobeListener, ADOBE_SCAN_WORKERS};
use crate::server::security::{
    validate_design_bytes, validate_design_file, MAX_DESIGN_FILE_SIZE_BYTES,
};
use crate::server::state::{AppState, PendingAdobeDocument};

/// Maximum design file size advertised to clients in GB.
pub const MAX_DESIGN_FILE_SIZE_GB: u64 = 5;

/// Per-document cache of raw extracted font names (keyed by `doc_id`) so live 4-tier
/// resolution always evaluates every detected font against the latest library + Google catalog.
static DOC_EXTRACTED_FONTS: OnceLock<RwLock<HashMap<String, Vec<String>>>> = OnceLock::new();

pub fn register_document_extracted_fonts(doc_id: &str, font_names: Vec<String>) {
    let map = DOC_EXTRACTED_FONTS.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(mut guard) = map.write() {
        guard.insert(doc_id.to_string(), font_names);
    }
}

fn get_document_extracted_fonts(doc: &PendingAdobeDocument) -> Vec<String> {
    let map = DOC_EXTRACTED_FONTS.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = map.read() {
        if let Some(names) = guard.get(&doc.id) {
            if !names.is_empty() {
                return names.clone();
            }
        }
    }
    // Pure in-memory fallback from PendingAdobeDocument matched + missing lists
    // (NEVER performs disk I/O while AppState read lock is held)
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in doc.matched_fonts.iter().chain(doc.missing_fonts.iter()) {
        if AdobeScanner::is_internal_adobe_non_font(&item.name) {
            continue;
        }
        if seen.insert(item.name.to_ascii_lowercase()) {
            out.push(item.name.clone());
        }
    }
    out
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAdobeFont {
    pub name: String,
    pub status: String, // "system" | "local" | "google" | "missing"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_id: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_family: Option<String>,
    pub active: bool,
    #[serde(default)]
    pub in_ram: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdobeFontCounts {
    pub total: usize,
    pub system: usize,
    pub local: usize,
    pub google: usize,
    pub missing: usize,
    pub active: usize,
    #[serde(default)]
    pub in_ram: usize,
}

/// Normalizes a font or family name into an alphanumeric lowercase comparison key.
pub fn normalize_font_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Strips common PostScript / Adobe weight & style suffixes (e.g. `-Bold`, `-SemiBoldItalic`, `MT`, `PS`)
/// and returns a normalized family comparison key.
pub fn normalize_family_key(raw: &str) -> String {
    let trimmed = raw.trim();
    // Strip PostScript subset prefix if any remained (e.g. ABCDEF+Cairo-Bold)
    let without_subset = if let Some(idx) = trimmed.find('+') {
        if idx == 6 {
            &trimmed[7..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    // Split on '-' or '_' first if the right-hand side looks like a style token
    let base = if let Some((left, _right)) = without_subset.split_once('-') {
        left
    } else if let Some((left, _right)) = without_subset.split_once('_') {
        left
    } else {
        without_subset
    };

    let mut key = normalize_font_key(base);

    // Iteratively strip trailing style/foundry suffixes
    const SUFFIXES: &[&str] = &[
        "extrabolditalic",
        "extralightitalic",
        "semibolditalic",
        "demibolditalic",
        "ultrabolditalic",
        "ultralightitalic",
        "bolditalic",
        "boldoblique",
        "mediumitalic",
        "lightitalic",
        "thinitalic",
        "blackitalic",
        "heavyitalic",
        "extrabold",
        "extralight",
        "ultrabold",
        "ultralight",
        "semibold",
        "demibold",
        "regular",
        "normal",
        "medium",
        "italic",
        "oblique",
        "condensed",
        "expanded",
        "narrow",
        "bold",
        "light",
        "thin",
        "black",
        "heavy",
        "roman",
        "book",
        "variable",
        "psmt",
        "mt",
        "ps",
    ];

    loop {
        let mut stripped = false;
        for suf in SUFFIXES {
            if key.len() > suf.len() + 2 && key.ends_with(suf) {
                key.truncate(key.len() - suf.len());
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }

    key
}

/// Splits a font name/style string into lowercase alphanumeric tokens across separators
/// (`-`, `_`, whitespace) and camelCase boundaries (e.g. `CondensedBold` -> `["condensed", "bold"]`).
fn split_font_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = raw.trim().chars().collect();

    for i in 0..chars.len() {
        let ch = chars[i];
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        if !current.is_empty() && ch.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_is_lower = chars
                .get(i + 1)
                .map(|c| c.is_ascii_lowercase())
                .unwrap_or(false);
            if prev.is_ascii_lowercase() || (prev.is_ascii_uppercase() && next_is_lower) {
                tokens.push(std::mem::take(&mut current));
            }
        }
        current.push(ch.to_ascii_lowercase());
    }

    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Detects the font width class on token boundaries so `MyriadPro-Regular` (`0`)
/// never falsely matches `Myriad Pro-Condensed` / `MyriadPro-Cond` (`-1`).
/// Returns `-2` (compressed/extra-condensed), `-1` (condensed/narrow), `0` (normal), or `1` (expanded/extended/wide).
pub fn parse_width_class(raw: &str) -> i8 {
    let tokens = split_font_tokens(raw);
    for (idx, tok) in tokens.iter().enumerate() {
        let next = tokens.get(idx + 1).map(String::as_str).unwrap_or("");
        match tok.as_str() {
            "compressed" | "extracondensed" | "ultracondensed" | "xcond" | "xcondensed" => {
                return -2;
            }
            "extra" | "ultra" if matches!(next, "condensed" | "cond") => return -2,
            "extra" | "ultra" if matches!(next, "expanded" | "extended" | "exp" | "extd") => {
                return 1;
            }
            "condensed" | "cond" | "semicondensed" | "semicond" | "narrow" => return -1,
            "semi" if matches!(next, "condensed" | "cond") => return -1,
            "expanded" | "extended" | "semiexpanded" | "extraexpanded" | "ultraexpanded"
            | "wide" | "exp" | "extd" => return 1,
            "semi" if matches!(next, "expanded" | "extended" | "exp" | "extd") => return 1,
            _ => {}
        }
    }
    0
}

/// Evaluates whether a font record satisfies an extracted Adobe document font request.
/// Checks exact PostScript name, exact display name, or exact family + weight + italic + width.
/// Strictly enforces weight, italic, and width parity so a `Raleway-Thin`, `Poppins-Regular`,
/// or `MyriadPro-Cond` can NEVER falsely satisfy a `Raleway-ExtraBold`, `Poppins-BlackItalic`,
/// or `MyriadPro-Regular` request.
pub fn matches_design_font(raw_name: &str, f: &crate::server::state::FontRecord) -> bool {
    let exact_key = normalize_font_key(raw_name);
    let fam_key = normalize_family_key(raw_name);
    let (req_weight, req_italic) = GoogleFontsManager::parse_style_weight_italic(raw_name);

    let file_stem = f
        .name
        .trim_end_matches(".ttf")
        .trim_end_matches(".otf")
        .trim_end_matches(".TTF")
        .trim_end_matches(".OTF");

    // 1. Exact PostScript / Display match (always wins)
    if let Some(ref ps) = f.post_script_name {
        let k = normalize_font_key(ps);
        if !k.is_empty() && k == exact_key {
            return true;
        }
    }
    if let Some(ref disp) = f.display_name {
        let k = normalize_font_key(disp);
        if !k.is_empty() && k == exact_key {
            return true;
        }
    }
    // Only fall back to filename exact match when internal PostScript metadata is absent,
    // so a misnamed Regular file (e.g. Poppins-BlackItalic.ttf containing Poppins-Regular)
    // can never falsely satisfy an exact weight/italic request.
    if f.post_script_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        let stem_exact = normalize_font_key(file_stem);
        if !stem_exact.is_empty() && stem_exact == exact_key {
            return true;
        }
    }

    // 2. Family match — MUST ALSO match exact weight & italic (unless variable font on matching italic axis)
    let family_matches = f
        .family
        .as_deref()
        .map(|fam| normalize_font_key(fam) == fam_key || normalize_family_key(fam) == fam_key)
        .unwrap_or(false)
        || f.post_script_name
            .as_deref()
            .map(|ps| normalize_family_key(ps) == fam_key)
            .unwrap_or(false)
        || f.display_name
            .as_deref()
            .map(|disp| normalize_family_key(disp) == fam_key)
            .unwrap_or(false)
        || normalize_family_key(file_stem) == fam_key;

    if !family_matches {
        return false;
    }

    let style_hint = f
        .style
        .as_deref()
        .or(f.post_script_name.as_deref())
        .or(f.display_name.as_deref())
        .unwrap_or(file_stem);
    let (parsed_w, style_italic) = GoogleFontsManager::parse_style_weight_italic(style_hint);
    let ps_italic = f
        .post_script_name
        .as_deref()
        .map(|ps| GoogleFontsManager::parse_style_weight_italic(ps).1)
        .unwrap_or(false);
    let cand_italic = style_italic || ps_italic;
    let cand_weight = if f.weight > 0 { f.weight } else { parsed_w };

    if cand_italic != req_italic {
        return false;
    }

    let req_width = parse_width_class(raw_name);
    let cand_width = [
        f.family.as_deref(),
        f.post_script_name.as_deref(),
        f.display_name.as_deref(),
        f.style.as_deref(),
        Some(file_stem),
    ]
    .into_iter()
    .flatten()
    .map(parse_width_class)
    .find(|&w| w != 0)
    .unwrap_or(0);

    if cand_width != req_width {
        return false;
    }

    if f.is_variable {
        return true;
    }
    cand_weight == req_weight
}

/// Resolves a list of detected Adobe font names across 4 tiers:
/// 1. `"system"`  — already installed in Windows (`source == "system"`)
/// 2. `"local"`   — available on disk in Fontivo local/cloud/downloaded library (`fontId` included)
/// 3. `"google"`  — matched by normalized family name against the full 1,961+ Google Fonts catalog (`googleFamily` included)
/// 4. `"missing"` — not found locally or on Google Fonts
pub fn resolve_fonts_four_tier(
    names: &[String],
    st: &AppState,
    google_catalog_map: &HashMap<String, String>,
) -> (Vec<ResolvedAdobeFont>, AdobeFontCounts) {
    let mut resolved = Vec::with_capacity(names.len());
    let mut counts = AdobeFontCounts::default();

    for raw_name in names {
        if AdobeScanner::is_internal_adobe_non_font(raw_name) {
            continue;
        }

        let exact_key = normalize_font_key(raw_name);
        let fam_key = normalize_family_key(raw_name);

        // Tier 1: System font already installed in Windows
        if let Some(sys_font) = st
            .fonts
            .iter()
            .filter(|f| f.source == "system")
            .find(|f| matches_design_font(raw_name, f))
        {
            counts.system += 1;
            counts.active += 1;
            resolved.push(ResolvedAdobeFont {
                name: raw_name.clone(),
                status: "system".to_string(),
                font_id: Some(sys_font.id),
                google_family: None,
                active: true,
                in_ram: false,
            });
            continue;
        }

        // Tier 2: Local / Cloud / Already-downloaded Google Font on disk in Fontivo library
        if let Some(local_font) = st
            .fonts
            .iter()
            .filter(|f| f.source != "system" && (f.is_local || Path::new(&f.path).exists()))
            .find(|f| matches_design_font(raw_name, f))
        {
            let is_active = local_font.is_active || st.active_font_ids.contains(&local_font.id);
            counts.local += 1;
            if is_active {
                counts.active += 1;
                counts.in_ram += 1;
            }
            resolved.push(ResolvedAdobeFont {
                name: raw_name.clone(),
                status: "local".to_string(),
                font_id: Some(local_font.id),
                google_family: if local_font.source == "google" {
                    local_font.family.clone()
                } else {
                    None
                },
                active: is_active,
                in_ram: is_active,
            });
            continue;
        }

        // Tier 3: Match against full live 1,961+ Google Fonts catalog
        if let Some(gf_family) = google_catalog_map
            .get(&exact_key)
            .or_else(|| google_catalog_map.get(&fam_key))
        {
            counts.google += 1;
            resolved.push(ResolvedAdobeFont {
                name: raw_name.clone(),
                status: "google".to_string(),
                font_id: None,
                google_family: Some(gf_family.clone()),
                active: false,
                in_ram: false,
            });
            continue;
        }

        // Tier 4: Missing
        counts.missing += 1;
        resolved.push(ResolvedAdobeFont {
            name: raw_name.clone(),
            status: "missing".to_string(),
            font_id: None,
            google_family: None,
            active: false,
            in_ram: false,
        });
    }

    counts.total = resolved.len();
    (resolved, counts)
}

/// Builds a normalized lookup map `{ normalized_family_key -> canonical Google Family Name }`
/// from the full live Google Fonts catalog (1,961+ families).
pub fn build_google_catalog_lookup() -> HashMap<String, String> {
    let (catalog, _src) = GoogleFontsManager::get_full_catalog(false);
    let mut map = HashMap::with_capacity(catalog.len());
    for entry in catalog {
        let key = normalize_font_key(&entry.family);
        if !key.is_empty() {
            map.entry(key).or_insert(entry.family);
        }
    }
    map
}

fn build_design_inspection_result(
    names: Vec<String>,
    file_path: String,
    file_name: String,
    scan_ms: u64,
    scan_method: &str,
    file_size_bytes: u64,
    st: &AppState,
) -> DesignInspectionResult {
    let mut items = Vec::new();
    let mut available_ids = Vec::new();
    let mut available_fonts = Vec::new();
    let mut missing_fonts = Vec::new();
    let mut already_active = 0;

    for name in names {
        if AdobeScanner::is_internal_adobe_non_font(&name) {
            continue;
        }
        // Prioritize Windows system fonts first (matches resolve_fonts_four_tier Tier 1)
        let match_font = st
            .fonts
            .iter()
            .filter(|f| f.source == "system")
            .find(|f| matches_design_font(&name, f))
            .or_else(|| {
                st.fonts.iter().find(|f| {
                    if f.source == "system" {
                        return false;
                    }
                    if !f.is_local && !Path::new(&f.path).exists() {
                        return false;
                    }
                    matches_design_font(&name, f)
                })
            });

        if let Some(f) = match_font {
            if f.is_active || f.source == "system" {
                already_active += 1;
                items.push(DesignFontItem {
                    name: name.clone(),
                    status: if f.source == "system" {
                        "system".to_string()
                    } else {
                        "active".to_string()
                    },
                    font_id: Some(f.id),
                    id: Some(f.id),
                    matched_id: Some(f.id),
                    available: true,
                    is_matched: true,
                    is_active: true,
                    family: f.family.clone(),
                    path: Some(f.path.clone()),
                    post_script_name: f.post_script_name.clone(),
                    style: f.style.clone(),
                });
            } else {
                let item = DesignFontItem {
                    name: name.clone(),
                    status: "available".to_string(),
                    font_id: Some(f.id),
                    id: Some(f.id),
                    matched_id: Some(f.id),
                    available: true,
                    is_matched: true,
                    is_active: false,
                    family: f.family.clone(),
                    path: Some(f.path.clone()),
                    post_script_name: f.post_script_name.clone(),
                    style: f.style.clone(),
                };
                if !available_ids.contains(&f.id) {
                    available_ids.push(f.id);
                }
                available_fonts.push(item.clone());
                items.push(item);
            }
        } else {
            let item = DesignFontItem {
                name: name.clone(),
                status: "missing".to_string(),
                font_id: None,
                id: None,
                matched_id: None,
                available: false,
                is_matched: false,
                is_active: false,
                family: None,
                path: None,
                post_script_name: None,
                style: None,
            };
            missing_fonts.push(item.clone());
            items.push(item);
        }
    }

    let matched_count = items.iter().filter(|i| i.is_matched).count();

    DesignInspectionResult {
        success: true,
        file_path,
        file_name,
        total_fonts: items.len(),
        total_detected: items.len(),
        matched_count,
        already_active_count: already_active,
        available_ids,
        available_fonts,
        missing_fonts,
        fonts: items,
        scan_ms,
        scan_method: scan_method.to_string(),
        file_size_bytes,
    }
}

/// Builds a `DesignInspectionResult` from already-extracted `ScanMetadata` so callers can perform
/// all disk I/O and binary scanning OUTSIDE any `AppState` lock.
pub fn build_design_inspection_with_meta(
    meta: ScanMetadata,
    file_path: String,
    file_name: String,
    st: &AppState,
) -> DesignInspectionResult {
    build_design_inspection_result(
        meta.fonts,
        file_path,
        file_name,
        meta.scan_ms,
        meta.scan_method,
        meta.file_size_bytes,
        st,
    )
}

pub fn inspect_design_helper(path: &Path, st: &AppState) -> Result<DesignInspectionResult, String> {
    let meta = AdobeScanner::extract_font_names_with_meta(path)?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    Ok(build_design_inspection_with_meta(
        meta,
        path.to_string_lossy().to_string(),
        file_name,
        st,
    ))
}

pub fn inspect_design_bytes_helper(
    file_name: &str,
    bytes: &[u8],
    st: &AppState,
) -> Result<DesignInspectionResult, String> {
    validate_design_bytes(file_name, bytes).map_err(|e| e.to_string())?;
    let meta = AdobeScanner::extract_font_names_from_bytes_with_meta(bytes);
    Ok(build_design_inspection_with_meta(
        meta,
        file_name.to_string(),
        file_name.to_string(),
        st,
    ))
}

pub fn handle_inspect_design(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let body = read_body(&mut req);
    #[derive(Deserialize)]
    struct InspectReq {
        #[serde(rename = "filePath")]
        file_path: String,
    }

    if let Ok(data) = serde_json::from_str::<InspectReq>(&body) {
        let path = Path::new(&data.file_path);

        // Security check: validate 5 GB size limit and authentic file magic signatures (incl. .psb)
        if let Err(sec_err) = validate_design_file(path) {
            respond_json(
                req,
                400,
                serde_json::json!({ "success": false, "error": sec_err.to_string() }),
                cors_origin,
                json_header,
            );
            return;
        }

        // Perform all disk I/O & smart binary PSD/PSB seeking OUTSIDE any AppState lock!
        let scan_meta = match AdobeScanner::extract_font_names_with_meta(path) {
            Ok(meta) => meta,
            Err(e) => {
                respond_json(
                    req,
                    400,
                    serde_json::json!({ "success": false, "error": e }),
                    cors_origin,
                    json_header,
                );
                return;
            }
        };

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let google_map = build_google_catalog_lookup();

        let (inspection, raw_names, resolved_fonts, counts) = {
            let st = state.read().unwrap();
            let inspection = build_design_inspection_with_meta(
                scan_meta,
                path.to_string_lossy().to_string(),
                file_name,
                &st,
            );
            let raw_names: Vec<String> = inspection.fonts.iter().map(|f| f.name.clone()).collect();
            let (resolved_fonts, counts) = resolve_fonts_four_tier(&raw_names, &st, &google_map);
            (inspection, raw_names, resolved_fonts, counts)
        };

        // Cache extracted font names for direct manual activation without polluting live open Adobe documents
        let doc_id = format!("manual::{}", inspection.file_name.to_ascii_lowercase());
        register_document_extracted_fonts(&doc_id, raw_names);

        let mut val = serde_json::to_value(&inspection).unwrap_or_default();
        if let Some(obj) = val.as_object_mut() {
            obj.insert("documentId".to_string(), serde_json::json!(doc_id));
            obj.insert(
                "resolvedFonts".to_string(),
                serde_json::json!(resolved_fonts),
            );
            obj.insert("counts".to_string(), serde_json::json!(counts));
            obj.insert(
                "maxFileSizeGb".to_string(),
                serde_json::json!(MAX_DESIGN_FILE_SIZE_GB),
            );
            obj.insert("supportsPsb".to_string(), serde_json::json!(true));
            obj.insert("smartPsdSeeker".to_string(), serde_json::json!(true));
            obj.insert(
                "parallelWorkers".to_string(),
                serde_json::json!(ADOBE_SCAN_WORKERS),
            );
            obj.insert(
                "scanningCount".to_string(),
                serde_json::json!(AdobeListener::active_scan_count()),
            );
        }
        respond_json(req, 200, val, cors_origin, json_header);
        return;
    }

    respond_json(
        req,
        400,
        serde_json::json!({ "success": false, "error": "Malformed JSON request" }),
        cors_origin,
        json_header,
    );
}

/// POST /api/inspect-design-upload: inspects dropped/uploaded design file bytes natively from WebView2.
/// Supports raw binary body (`?fileName=foo.psd&autoActivate=true` or `X-File-Name` header)
/// AND JSON (`{ "fileName": "foo.psd", "data": "<base64>", "autoActivate": true }`).
pub fn handle_inspect_design_upload(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    query_params: &HashMap<String, String>,
    cors_origin: Header,
    json_header: Header,
) {
    let is_json = req
        .headers()
        .iter()
        .find(|h| {
            h.field
                .as_str()
                .as_str()
                .eq_ignore_ascii_case("Content-Type")
        })
        .map(|h| {
            h.value
                .as_str()
                .to_ascii_lowercase()
                .contains("application/json")
        })
        .unwrap_or(false);

    let header_file_name = req
        .headers()
        .iter()
        .find(|h| {
            h.field
                .as_str()
                .as_str()
                .eq_ignore_ascii_case("X-File-Name")
        })
        .map(|h| super::common::urlencoding_decode(h.value.as_str()));

    let mut raw_body = Vec::new();
    let max_read = MAX_DESIGN_FILE_SIZE_BYTES + 1;
    let _ = req.as_reader().take(max_read).read_to_end(&mut raw_body);

    if raw_body.len() as u64 > MAX_DESIGN_FILE_SIZE_BYTES {
        respond_json(
            req,
            413,
            serde_json::json!({ "success": false, "error": "Uploaded design file exceeds 100 MB limit" }),
            cors_origin,
            json_header,
        );
        return;
    }

    let query_auto_activate = query_params
        .get("autoActivate")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    let (file_name, file_bytes, auto_activate) = if is_json {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct UploadJsonReq {
            #[serde(alias = "file_name", alias = "name")]
            file_name: String,
            #[serde(alias = "base64", alias = "content")]
            data: String,
            #[serde(default)]
            auto_activate: Option<bool>,
        }

        match serde_json::from_slice::<UploadJsonReq>(&raw_body) {
            Ok(payload) => match decode_base64_bytes(&payload.data) {
                Some(bytes) => (
                    payload.file_name,
                    bytes,
                    payload.auto_activate.unwrap_or(query_auto_activate),
                ),
                None => {
                    respond_json(
                        req,
                        400,
                        serde_json::json!({ "success": false, "error": "Invalid base64 encoding in design file upload" }),
                        cors_origin,
                        json_header,
                    );
                    return;
                }
            },
            Err(_) => {
                respond_json(
                    req,
                    400,
                    serde_json::json!({ "success": false, "error": "Invalid JSON design upload payload" }),
                    cors_origin,
                    json_header,
                );
                return;
            }
        }
    } else {
        let fname = query_params
            .get("fileName")
            .cloned()
            .or(header_file_name)
            .unwrap_or_default();
        if fname.trim().is_empty() {
            respond_json(
                req,
                400,
                serde_json::json!({ "success": false, "error": "Missing fileName query parameter or X-File-Name header" }),
                cors_origin,
                json_header,
            );
            return;
        }
        (fname, raw_body, query_auto_activate)
    };

    // Keep only the basename (strip any client-supplied path segments)
    let clean_file_name = Path::new(&file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&file_name)
        .to_string();

    if let Err(sec_err) = validate_design_bytes(&clean_file_name, &file_bytes) {
        respond_json(
            req,
            400,
            serde_json::json!({ "success": false, "error": sec_err.to_string() }),
            cors_origin,
            json_header,
        );
        return;
    }

    // Extract font metadata OUTSIDE any AppState lock
    let scan_meta = AdobeScanner::extract_font_names_from_bytes_with_meta(&file_bytes);

    let mut result = {
        let st = state.read().unwrap();
        build_design_inspection_with_meta(
            scan_meta,
            clean_file_name.clone(),
            clean_file_name.clone(),
            &st,
        )
    };

    if auto_activate && !result.available_fonts.is_empty() {
        let mut st = state.write().unwrap();
        let mut newly_activated_ids = Vec::new();
        for item in &result.available_fonts {
            if let (Some(fid), Some(ref p)) = (item.font_id, &item.path) {
                if Path::new(p).exists() && st.activator.activate_ram(p).is_ok() {
                    st.active_font_ids.insert(fid);
                    newly_activated_ids.push(fid);
                }
            }
        }
        if !newly_activated_ids.is_empty() {
            for f in &mut st.fonts {
                if newly_activated_ids.contains(&f.id) {
                    f.is_active = true;
                }
            }
            st.save_active_fonts();
            for item in &mut result.fonts {
                if let Some(fid) = item.font_id {
                    if newly_activated_ids.contains(&fid) {
                        item.is_active = true;
                        item.status = "active".to_string();
                    }
                }
            }
            result.already_active_count += newly_activated_ids.len();
            result
                .available_ids
                .retain(|id| !newly_activated_ids.contains(id));
            result.available_fonts.retain(|item| {
                !item
                    .font_id
                    .map(|id| newly_activated_ids.contains(&id))
                    .unwrap_or(false)
            });
        }
    }

    let google_map = build_google_catalog_lookup();
    let raw_names: Vec<String> = result.fonts.iter().map(|f| f.name.clone()).collect();
    let (resolved_fonts, counts) = {
        let st = state.read().unwrap();
        resolve_fonts_four_tier(&raw_names, &st, &google_map)
    };

    let doc_id = format!("manual::{}", clean_file_name.to_ascii_lowercase());
    register_document_extracted_fonts(&doc_id, raw_names);

    let mut val = serde_json::to_value(&result).unwrap_or_default();
    if let Some(obj) = val.as_object_mut() {
        obj.insert("documentId".to_string(), serde_json::json!(doc_id));
        obj.insert(
            "resolvedFonts".to_string(),
            serde_json::json!(resolved_fonts),
        );
        obj.insert("counts".to_string(), serde_json::json!(counts));
        obj.insert(
            "maxFileSizeGb".to_string(),
            serde_json::json!(MAX_DESIGN_FILE_SIZE_GB),
        );
        obj.insert("supportsPsb".to_string(), serde_json::json!(true));
        obj.insert("smartPsdSeeker".to_string(), serde_json::json!(true));
        obj.insert(
            "parallelWorkers".to_string(),
            serde_json::json!(ADOBE_SCAN_WORKERS),
        );
        obj.insert(
            "scanningCount".to_string(),
            serde_json::json!(AdobeListener::active_scan_count()),
        );
    }

    respond_json_str(
        req,
        200,
        serde_json::to_string(&val).unwrap_or_default(),
        cors_origin,
        json_header,
    );
}

/// GET /api/adobe/pending-activations
/// Returns ALL detected open Adobe design documents (Photoshop/Illustrator/InDesign)
/// plus manually scanned documents, with full 4-tier per-font resolution
/// (`system` | `local` | `google` | `missing`) and summary counts.
pub fn handle_pending_activations(
    req: Request,
    state: &Arc<RwLock<AppState>>,
    query_params: &HashMap<String, String>,
    cors_origin: Header,
    json_header: Header,
) {
    let include_dismissed = query_params
        .get("includeDismissed")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    let google_map = build_google_catalog_lookup();

    let (running_apps, enriched_docs, total_pending_fonts) = {
        let st = state.read().unwrap();
        let filtered_docs: Vec<PendingAdobeDocument> = st
            .pending_adobe_docs
            .iter()
            .filter(|d| !d.id.starts_with("manual::") && (include_dismissed || !d.dismissed))
            .cloned()
            .collect();

        let mut total_pending = 0usize;
        let mut docs_out = Vec::with_capacity(filtered_docs.len());

        for doc in filtered_docs {
            let raw_names = get_document_extracted_fonts(&doc);
            let (resolved_fonts, counts) = resolve_fonts_four_tier(&raw_names, &st, &google_map);

            let actionable_local_ids: Vec<usize> = resolved_fonts
                .iter()
                .filter(|f| f.status == "local" && !f.active)
                .filter_map(|f| f.font_id)
                .collect();
            let actionable_google_count = resolved_fonts
                .iter()
                .filter(|f| f.status == "google")
                .count();

            let pending_for_doc = actionable_local_ids.len() + actionable_google_count;
            if !doc.activated {
                total_pending += pending_for_doc;
            }

            docs_out.push(serde_json::json!({
                "id": doc.id,
                "app": doc.app_name,
                "appName": doc.app_name,
                "windowTitle": doc.window_title,
                "documentName": doc.document_name,
                "filePath": doc.file_path,
                "detectedAt": doc.detected_at,
                "dismissed": doc.dismissed,
                "activated": doc.activated || (counts.total > 0 && pending_for_doc == 0),
                "fonts": resolved_fonts,
                "counts": counts,
                "totalFonts": counts.total,
                "alreadyActiveCount": counts.active,
                "matchedFontIds": actionable_local_ids,
                "matchedFonts": doc.matched_fonts,
                "missingFonts": doc.missing_fonts
            }));
        }

        (st.running_adobe_apps.clone(), docs_out, total_pending)
    };

    respond_json(
        req,
        200,
        serde_json::json!({
            "success": true,
            "runningApps": running_apps,
            "documents": enriched_docs,
            "totalPendingFonts": total_pending_fonts,
            "maxFileSizeGb": MAX_DESIGN_FILE_SIZE_GB,
            "supportsPsb": true,
            "smartPsdSeeker": true,
            "parallelWorkers": ADOBE_SCAN_WORKERS,
            "scanningCount": AdobeListener::active_scan_count()
        }),
        cors_origin,
        json_header,
    );
}

/// GET /api/adobe/status
/// Returns live Adobe Bridge status, running Adobe CC apps, active scan telemetry,
/// and v1.2.1 capability flags (5 GB support, .psb support, smart PSD seeker, 4 parallel workers).
pub fn handle_adobe_status(
    req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let (running_apps, pending_docs_count, active_fonts_count) = {
        let st = state.read().unwrap();
        let pending = st
            .pending_adobe_docs
            .iter()
            .filter(|d| !d.id.starts_with("manual::") && !d.dismissed)
            .count();
        (
            st.running_adobe_apps.clone(),
            pending,
            st.active_font_ids.len(),
        )
    };

    respond_json(
        req,
        200,
        serde_json::json!({
            "success": true,
            "running": true,
            "runningApps": running_apps,
            "pendingDocuments": pending_docs_count,
            "activeFonts": active_fonts_count,
            "maxFileSizeGb": MAX_DESIGN_FILE_SIZE_GB,
            "supportsPsb": true,
            "smartPsdSeeker": true,
            "parallelWorkers": ADOBE_SCAN_WORKERS,
            "scanningCount": AdobeListener::active_scan_count()
        }),
        cors_origin,
        json_header,
    );
}

/// POST /api/adobe/activate-document
/// 1-click activates all `"local"` fonts in RAM AND automatically downloads + activates all
/// `"google"` matched fonts from Google Fonts into RAM.
/// Also supports activating a single font from a document via `{ documentId, fontName }`,
/// or dismissing a document banner when `dismissOnly: true`.
pub fn handle_activate_document(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let body = read_body(&mut req);
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct ActivateDocReq {
        #[serde(alias = "id")]
        document_id: Option<String>,
        file_path: Option<String>,
        font_name: Option<String>,
        #[serde(default)]
        dismiss_only: bool,
        #[serde(default)]
        dismiss: bool,
    }

    let payload = serde_json::from_str::<ActivateDocReq>(&body).unwrap_or_default();
    let dismiss_only = payload.dismiss_only || payload.dismiss;
    let target_single_font = payload
        .font_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    // Handle dismiss-only immediately
    if dismiss_only {
        let mut st = state.write().unwrap();
        let doc_idx = st.pending_adobe_docs.iter().position(|d| {
            if let Some(ref target_id) = payload.document_id {
                if d.id == *target_id {
                    return true;
                }
            }
            if let Some(ref target_path) = payload.file_path {
                if d.file_path
                    .as_deref()
                    .map(|p| p.eq_ignore_ascii_case(target_path))
                    .unwrap_or(false)
                {
                    return true;
                }
            }
            payload.document_id.is_none() && payload.file_path.is_none() && !d.dismissed
        });

        if let Some(idx) = doc_idx {
            let doc_id = st.pending_adobe_docs[idx].id.clone();
            st.pending_adobe_docs[idx].dismissed = true;
            st.dismissed_adobe_doc_ids.insert(doc_id.clone());
            respond_json(
                req,
                200,
                serde_json::json!({
                    "success": true,
                    "dismissed": true,
                    "documentId": doc_id,
                    "activatedCount": 0,
                    "activatedIds": []
                }),
                cors_origin,
                json_header,
            );
            return;
        }
        respond_json(
            req,
            404,
            serde_json::json!({ "success": false, "error": "Pending Adobe document not found" }),
            cors_origin,
            json_header,
        );
        return;
    }

    let google_map = build_google_catalog_lookup();

    // If caller supplied a direct `filePath` that isn't already tracked in `pending_adobe_docs`,
    // scan it OUTSIDE any `AppState` lock first so we never block writers during disk I/O.
    let fallback_scanned_names: Option<(String, Vec<String>)> =
        if let Some(ref fp) = payload.file_path {
            let already_in_pending = {
                let st = state.read().unwrap();
                st.pending_adobe_docs.iter().any(|d| {
                    if let Some(ref target_id) = payload.document_id {
                        if d.id == *target_id {
                            return true;
                        }
                    }
                    d.file_path
                        .as_deref()
                        .map(|p| p.eq_ignore_ascii_case(fp))
                        .unwrap_or(false)
                })
            };
            if !already_in_pending {
                let p = Path::new(fp);
                if p.exists() && validate_design_file(p).is_ok() {
                    AdobeScanner::extract_font_names(p)
                        .ok()
                        .map(|names| (fp.clone(), names))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

    type AdobeResolvedPlan = (String, Vec<usize>, Vec<(String, String)>);
    // Step 1: Resolve target document and collect local font IDs + exact (raw_name, google_family) pairs to activate
    let resolved_plan: Option<AdobeResolvedPlan> = {
        let st = state.read().unwrap();
        let found_doc = st.pending_adobe_docs.iter().find(|d| {
            if let Some(ref target_id) = payload.document_id {
                if d.id == *target_id {
                    return true;
                }
            }
            if let Some(ref target_path) = payload.file_path {
                if d.file_path
                    .as_deref()
                    .map(|p| p.eq_ignore_ascii_case(target_path))
                    .unwrap_or(false)
                {
                    return true;
                }
            }
            payload.document_id.is_none() && payload.file_path.is_none() && !d.dismissed
        });

        if let Some(doc) = found_doc {
            let raw_names = get_document_extracted_fonts(doc);
            let (resolved_fonts, _) = resolve_fonts_four_tier(&raw_names, &st, &google_map);
            let mut local_ids = Vec::new();
            let mut google_requests: Vec<(String, String)> = Vec::new();

            for rf in resolved_fonts {
                if let Some(ref single) = target_single_font {
                    let matches_single = rf.name.eq_ignore_ascii_case(single)
                        || rf
                            .google_family
                            .as_deref()
                            .map(|g| g.eq_ignore_ascii_case(single))
                            .unwrap_or(false);
                    if !matches_single {
                        continue;
                    }
                }
                if rf.status == "local" && !rf.active {
                    if let Some(fid) = rf.font_id {
                        if !local_ids.contains(&fid) {
                            local_ids.push(fid);
                        }
                    }
                } else if rf.status == "google" {
                    if let Some(gf) = rf.google_family {
                        if !google_requests
                            .iter()
                            .any(|(rn, _)| rn.eq_ignore_ascii_case(&rf.name))
                        {
                            google_requests.push((rf.name.clone(), gf));
                        }
                    }
                }
            }

            Some((doc.id.clone(), local_ids, google_requests))
        } else if let Some((cached_id, raw_names)) = payload.document_id.as_ref().and_then(|id| {
            DOC_EXTRACTED_FONTS
                .get()
                .and_then(|m| m.read().ok())
                .and_then(|g| g.get(id).cloned())
                .filter(|v| !v.is_empty())
                .map(|v| (id.clone(), v))
        }) {
            let (resolved_fonts, _) = resolve_fonts_four_tier(&raw_names, &st, &google_map);
            let mut local_ids = Vec::new();
            let mut google_requests: Vec<(String, String)> = Vec::new();
            for rf in resolved_fonts {
                if let Some(ref single) = target_single_font {
                    let matches_single = rf.name.eq_ignore_ascii_case(single)
                        || rf
                            .google_family
                            .as_deref()
                            .map(|g| g.eq_ignore_ascii_case(single))
                            .unwrap_or(false);
                    if !matches_single {
                        continue;
                    }
                }
                if rf.status == "local" && !rf.active {
                    if let Some(fid) = rf.font_id {
                        if !local_ids.contains(&fid) {
                            local_ids.push(fid);
                        }
                    }
                } else if rf.status == "google" {
                    if let Some(gf) = rf.google_family {
                        if !google_requests
                            .iter()
                            .any(|(rn, _)| rn.eq_ignore_ascii_case(&rf.name))
                        {
                            google_requests.push((rf.name.clone(), gf));
                        }
                    }
                }
            }
            Some((cached_id, local_ids, google_requests))
        } else if let Some((fp, raw_names)) = fallback_scanned_names {
            let (resolved_fonts, _) = resolve_fonts_four_tier(&raw_names, &st, &google_map);
            let mut local_ids = Vec::new();
            let mut google_requests: Vec<(String, String)> = Vec::new();
            for rf in resolved_fonts {
                if let Some(ref single) = target_single_font {
                    let matches_single = rf.name.eq_ignore_ascii_case(single)
                        || rf
                            .google_family
                            .as_deref()
                            .map(|g| g.eq_ignore_ascii_case(single))
                            .unwrap_or(false);
                    if !matches_single {
                        continue;
                    }
                }
                if rf.status == "local" && !rf.active {
                    if let Some(fid) = rf.font_id {
                        if !local_ids.contains(&fid) {
                            local_ids.push(fid);
                        }
                    }
                } else if rf.status == "google" {
                    if let Some(gf) = rf.google_family {
                        if !google_requests
                            .iter()
                            .any(|(rn, _)| rn.eq_ignore_ascii_case(&rf.name))
                        {
                            google_requests.push((rf.name.clone(), gf));
                        }
                    }
                }
            }
            Some((fp, local_ids, google_requests))
        } else {
            None
        }
    };

    let (doc_id, local_ids, google_requests) = match resolved_plan {
        Some(plan) => plan,
        None => {
            respond_json(
                req,
                404,
                serde_json::json!({ "success": false, "error": "Pending Adobe document not found" }),
                cors_origin,
                json_header,
            );
            return;
        }
    };

    // Step 2: Activate all matched local fonts in RAM
    let mut activated_ids = Vec::new();
    let mut local_activated_count = 0usize;
    if !local_ids.is_empty() {
        let mut st = state.write().unwrap();
        for fid in &local_ids {
            if let Some(font) = st.fonts.iter().find(|f| f.id == *fid).cloned() {
                let usable = AppState::resolve_usable_font_path(&font.path);
                if usable.exists() && st.activator.activate_ram(&usable.to_string_lossy()).is_ok() {
                    st.active_font_ids.insert(*fid);
                    activated_ids.push(*fid);
                    local_activated_count += 1;
                }
            }
        }
        if !activated_ids.is_empty() {
            for f in &mut st.fonts {
                if activated_ids.contains(&f.id) {
                    f.is_active = true;
                }
            }
            st.save_active_fonts();
        }
    }

    // Step 3: Download + index + activate all matched Google Fonts (exact weight/italic style) into RAM
    let mut google_families_activated = Vec::new();
    let mut failed_google_families = Vec::new();

    for (raw_name, family) in google_requests {
        let download_url = GoogleFontsManager::resolve_download_url_for_style(&family, &raw_name);
        match crate::engine::DownloadManager::download_and_index_google_font_style(
            &family,
            &raw_name,
            &download_url,
            state,
        ) {
            Ok(record) => {
                let mut st = state.write().unwrap();
                if st.activator.activate_ram(&record.path).is_ok() {
                    st.active_font_ids.insert(record.id);
                    if let Some(f_mut) = st.fonts.iter_mut().find(|f| f.id == record.id) {
                        f_mut.is_active = true;
                    }
                    st.save_active_fonts();
                    if !activated_ids.contains(&record.id) {
                        activated_ids.push(record.id);
                    }
                    google_families_activated.push(raw_name);
                } else {
                    failed_google_families.push(raw_name);
                }
            }
            Err(_) => {
                failed_google_families.push(raw_name);
            }
        }
    }

    if !activated_ids.is_empty() {
        let st = state.read().unwrap();
        st.activator.broadcast_font_change();
    }

    // Step 4: Update pending document status in AppState
    {
        let mut st = state.write().unwrap();
        if let Some(doc) = st.pending_adobe_docs.iter_mut().find(|d| d.id == doc_id) {
            doc.already_active_count += activated_ids.len();
            if target_single_font.is_none() && failed_google_families.is_empty() {
                doc.activated = true;
            }
        }
    }

    let google_downloaded_count = google_families_activated.len();
    let total_activated = activated_ids.len();

    respond_json(
        req,
        200,
        serde_json::json!({
            "success": true,
            "documentId": doc_id,
            "fontName": target_single_font,
            "activatedCount": total_activated,
            "activatedIds": activated_ids,
            "localActivatedCount": local_activated_count,
            "googleDownloadedCount": google_downloaded_count,
            "googleFamiliesActivated": google_families_activated,
            "failedGoogleFamilies": failed_google_families,
            "message": format!(
                "Activated {} design fonts in RAM ({} local, {} downloaded from Google Fonts)",
                total_activated, local_activated_count, google_downloaded_count
            )
        }),
        cors_origin,
        json_header,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::state::FontRecord;

    fn make_font(
        id: usize,
        family: &str,
        ps: &str,
        source: &str,
        is_local: bool,
        is_active: bool,
    ) -> FontRecord {
        FontRecord {
            id,
            name: format!("{}.ttf", ps),
            path: format!("C:\\Fake\\{}.ttf", ps),
            category: "02 - English Fonts".to_string(),
            sub_category: None,
            family: Some(family.to_string()),
            format: "TTF".to_string(),
            size: 120_000,
            is_arabic: false,
            is_latin: true,
            is_bilingual: false,
            is_variable: false,
            weight: 400,
            source: source.to_string(),
            is_active,
            is_favorite: false,
            display_name: Some(family.to_string()),
            style: Some("Regular".to_string()),
            post_script_name: Some(ps.to_string()),
            glyph_count: Some(500),
            has_tashkeel: false,
            has_extended_arabic: false,
            has_arabic_numerals: false,
            has_western_numerals: true,
            is_local,
        }
    }

    #[test]
    fn test_normalize_family_key_handles_adobe_postscript_names() {
        assert_eq!(normalize_family_key("Cairo-Bold"), "cairo");
        assert_eq!(
            normalize_family_key("IBMPlexSansArabic-SemiBold"),
            "ibmplexsansarabic"
        );
        assert_eq!(
            normalize_family_key("ABCDEF+OpenSans-ExtraBoldItalic"),
            "opensans"
        );
        assert_eq!(normalize_family_key("ArialMT"), "arial");
        assert_eq!(normalize_family_key("Noto Sans Arabic"), "notosansarabic");
    }

    #[test]
    fn test_resolve_fonts_four_tier_classification() {
        let mut st = AppState::new();
        st.fonts.clear();
        st.active_font_ids.clear();

        // 1. System font
        st.fonts
            .push(make_font(1, "Arial", "ArialMT", "system", true, false));
        // 2. Local custom font (not yet active)
        st.fonts.push(make_font(
            2,
            "Brand Custom",
            "BrandCustom-Bold",
            "local",
            true,
            false,
        ));
        // 3. Google catalog entry
        let mut gmap = HashMap::new();
        gmap.insert("cairo".to_string(), "Cairo".to_string());
        gmap.insert(
            "ibmplexsansarabic".to_string(),
            "IBM Plex Sans Arabic".to_string(),
        );

        let names = vec![
            "ArialMT".to_string(),
            "BrandCustom-Bold".to_string(),
            "Cairo-Bold".to_string(),
            "IBMPlexSansArabic-SemiBold".to_string(),
            "NonExistentProprietaryFont-Regular".to_string(),
        ];

        let (resolved, counts) = resolve_fonts_four_tier(&names, &st, &gmap);
        assert_eq!(counts.total, 5);
        assert_eq!(counts.system, 1);
        assert_eq!(counts.local, 1);
        assert_eq!(counts.google, 2);
        assert_eq!(counts.missing, 1);
        assert_eq!(counts.active, 1);
        assert_eq!(counts.in_ram, 0);

        assert_eq!(resolved[0].status, "system");
        assert_eq!(resolved[0].font_id, Some(1));
        assert!(resolved[0].active);
        assert!(
            !resolved[0].in_ram,
            "Windows system font must NEVER report in_ram = true"
        );

        assert_eq!(resolved[1].status, "local");
        assert_eq!(resolved[1].font_id, Some(2));
        assert!(!resolved[1].active);
        assert!(!resolved[1].in_ram);

        assert_eq!(resolved[2].status, "google");
        assert_eq!(resolved[2].google_family.as_deref(), Some("Cairo"));
        assert!(!resolved[2].active);
        assert!(!resolved[2].in_ram);

        assert_eq!(resolved[3].status, "google");
        assert_eq!(
            resolved[3].google_family.as_deref(),
            Some("IBM Plex Sans Arabic")
        );
        assert!(!resolved[3].in_ram);

        assert_eq!(resolved[4].status, "missing");
        assert_eq!(resolved[4].font_id, None);
        assert_eq!(resolved[4].google_family, None);
        assert!(!resolved[4].in_ram);

        // Verify Gabriola (Windows system font) vs genuinely RAM-activated local font
        st.fonts.push(make_font(
            3,
            "Gabriola",
            "Gabriola",
            "system",
            true,
            false,
        ));
        st.fonts.push(make_font(
            4,
            "Ram Active Studio",
            "RamActiveStudio-Regular",
            "local",
            true,
            true,
        ));
        st.active_font_ids.insert(4);
        let (res2, counts2) = resolve_fonts_four_tier(
            &[
                "Gabriola".to_string(),
                "RamActiveStudio-Regular".to_string(),
            ],
            &st,
            &gmap,
        );
        assert_eq!(counts2.system, 1);
        assert_eq!(counts2.local, 1);
        assert_eq!(counts2.active, 2);
        assert_eq!(counts2.in_ram, 1);
        assert_eq!(res2[0].status, "system");
        assert!(!res2[0].in_ram);
        assert_eq!(res2[1].status, "local");
        assert!(res2[1].active);
        assert!(res2[1].in_ram);
        let json_gab = serde_json::to_value(&res2[0]).unwrap();
        assert_eq!(json_gab["status"], "system");
        assert_eq!(json_gab["inRam"], false);
        let json_ram = serde_json::to_value(&res2[1]).unwrap();
        assert_eq!(json_ram["status"], "local");
        assert_eq!(json_ram["inRam"], true);
    }

    #[test]
    fn test_exact_weight_and_italic_matching_prevents_false_regular_match() {
        let mut st = AppState::new();
        st.fonts.clear();
        st.active_font_ids.clear();

        // Local library only has Poppins Regular (400, upright) and Raleway Thin (100, upright)
        let mut poppins_reg = make_font(10, "Poppins", "Poppins-Regular", "google", true, true);
        poppins_reg.weight = 400;
        poppins_reg.style = Some("Regular".to_string());

        let mut raleway_thin = make_font(11, "Raleway", "Raleway-Thin", "local", true, true);
        raleway_thin.weight = 100;
        raleway_thin.style = Some("Thin".to_string());

        st.fonts.push(poppins_reg);
        st.fonts.push(raleway_thin);

        let mut gmap = HashMap::new();
        gmap.insert("poppins".to_string(), "Poppins".to_string());
        gmap.insert("raleway".to_string(), "Raleway".to_string());

        let names = vec![
            "Poppins-BlackItalic".to_string(),
            "Raleway-ExtraBold".to_string(),
            "Normal RGB".to_string(),
            "PhotoshopKinsokuHard".to_string(),
            "PhotoshopKinsokuSoft".to_string(),
        ];

        let (resolved, counts) = resolve_fonts_four_tier(&names, &st, &gmap);

        // Internal Photoshop tokens must be completely stripped
        assert_eq!(counts.total, 2);
        assert_eq!(counts.local, 0);
        assert_eq!(counts.google, 2);

        // Must route to Google Fonts for exact style download, NOT falsely match Poppins-Regular / Raleway-Thin
        assert_eq!(resolved[0].name, "Poppins-BlackItalic");
        assert_eq!(resolved[0].status, "google");
        assert_eq!(resolved[0].google_family.as_deref(), Some("Poppins"));
        assert!(!resolved[0].active);

        assert_eq!(resolved[1].name, "Raleway-ExtraBold");
        assert_eq!(resolved[1].status, "google");
        assert_eq!(resolved[1].google_family.as_deref(), Some("Raleway"));
        assert!(!resolved[1].active);
    }

    #[test]
    fn test_parse_style_weight_italic_cases() {
        assert_eq!(
            GoogleFontsManager::parse_style_weight_italic("Poppins-BlackItalic"),
            (900, true)
        );
        assert_eq!(
            GoogleFontsManager::parse_style_weight_italic("Raleway-ExtraBold"),
            (800, false)
        );
        assert_eq!(
            GoogleFontsManager::parse_style_weight_italic("Cairo-SemiBold"),
            (600, false)
        );
        assert_eq!(
            GoogleFontsManager::parse_style_weight_italic("BlackOpsOne-Regular"),
            (400, false)
        );
        assert_eq!(
            GoogleFontsManager::parse_style_weight_italic("Roboto-ThinItalic"),
            (100, true)
        );
    }

    #[test]
    fn test_width_parity_prevents_condensed_matching_regular() {
        let mut myriad_cond = make_font(
            10302,
            "Myriad Pro Cond",
            "MyriadPro-Cond",
            "local",
            true,
            false,
        );
        myriad_cond.name = "Myriad Pro-Condensed-2.otf".to_string();
        myriad_cond.display_name = Some("Myriad Pro Cond".to_string());
        myriad_cond.style = Some("Regular".to_string());
        myriad_cond.weight = 400;

        assert!(!matches_design_font("MyriadPro-Regular", &myriad_cond));
        assert!(matches_design_font("MyriadPro-Cond", &myriad_cond));
        assert!(matches_design_font("MyriadPro-Condensed", &myriad_cond));

        let myriad_reg = make_font(
            10303,
            "Myriad Pro",
            "MyriadPro-Regular",
            "local",
            true,
            false,
        );
        assert!(matches_design_font("MyriadPro-Regular", &myriad_reg));
        assert!(!matches_design_font("MyriadPro-Condensed", &myriad_reg));

        // Guard against substring false positives
        assert_eq!(parse_width_class("Second-Regular"), 0);
        assert_eq!(parse_width_class("Condor-Regular"), 0);
        assert_eq!(parse_width_class("Express-Regular"), 0);
        assert_eq!(parse_width_class("HelveticaNeue-CondensedBold"), -1);
        assert_eq!(parse_width_class("HelveticaNeue-ExtraCondensedBold"), -2);
        assert_eq!(parse_width_class("Covington Exp Bold"), 1);
    }
}
