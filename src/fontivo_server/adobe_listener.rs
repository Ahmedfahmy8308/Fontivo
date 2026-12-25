use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Response, Server, StatusCode};

use super::state::{AppState, PendingAdobeDocument};

/// Number of parallel background worker threads scanning open Adobe documents.
pub const ADOBE_SCAN_WORKERS: usize = 4;

/// Bounded worker pool size range for the port `27715` Adobe CC HTTP/JSON-RPC bridge.
const ADOBE_BRIDGE_MIN_WORKERS: usize = 4;
const ADOBE_BRIDGE_MAX_WORKERS: usize = 8;

/// Bounded request queue depth for the port `27715` HTTP/JSON-RPC bridge.
const ADOBE_BRIDGE_QUEUE_CAPACITY: usize = 64;

/// Bounded background document scan queue depth.
const ADOBE_SCAN_QUEUE_CAPACITY: usize = 32;

/// Minimum stability window for a modified design file's `(mtime, len)` before re-scanning.
/// Prevents disk contention with Photoshop while the user is mid-`Ctrl+S` on multi-GB files.
pub const SAVE_DEBOUNCE_DURATION: Duration = Duration::from_millis(2500);

/// Maximum size of a Windows `.lnk` file read by the native MS-SHLLINK parser (2 MB).
#[cfg(windows)]
const MAX_LNK_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Live atomic count of Adobe document scans currently executing in background workers.
static ACTIVE_ADOBE_SCANS: AtomicUsize = AtomicUsize::new(0);

/// Ensures only one global window monitor + scan worker pool is started per process.
static WINDOW_MONITOR_STARTED: AtomicBool = AtomicBool::new(false);

/// RAII guard ensuring `ACTIVE_ADOBE_SCANS` is always decremented even on early exit.
struct ScanCountGuard;

impl ScanCountGuard {
    fn new() -> Self {
        ACTIVE_ADOBE_SCANS.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for ScanCountGuard {
    fn drop(&mut self) {
        ACTIVE_ADOBE_SCANS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Decision returned by `SaveDebounceTracker::observe_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebounceDecision {
    /// File fingerprint `(mtime_ms, file_len)` has not changed since last dispatched scan.
    Unchanged,
    /// File was recently modified or is still being written — waiting for 2.5s stability.
    Debouncing,
    /// File fingerprint is stable for >= 2.5s (or untouched old file on initial open).
    ReadyToScan,
}

#[derive(Debug, Clone)]
struct FileStabilityState {
    last_seen_fp: (u128, u64),
    stable_since: Instant,
    last_dispatched_fp: Option<(u128, u64)>,
}

/// Tracks `(mtime_ms, file_len)` stability per open Adobe document so Fontivo waits until
/// a save operation finishes (stable >= 2.5s) before reading the file from disk.
#[derive(Debug, Default)]
pub struct SaveDebounceTracker {
    entries: HashMap<String, FileStabilityState>,
}

impl SaveDebounceTracker {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// Evaluates whether `doc_id` with fingerprint `(mtime_ms, file_len)` should be scanned now.
    ///
    /// - `modified_age`: wall-clock age since the file's last OS modification timestamp.
    ///   For a brand-new open document whose file hasn't been touched in >= 2.5s, scanning
    ///   begins immediately with zero artificial delay.
    /// - For recently written or modified files, waits until `(mtime_ms, file_len)` remains
    ///   unchanged for at least `SAVE_DEBOUNCE_DURATION` (2.5 seconds).
    pub fn observe_at(
        &mut self,
        doc_id: &str,
        mtime_ms: u128,
        file_len: u64,
        modified_age: Option<Duration>,
        now: Instant,
    ) -> DebounceDecision {
        let fp = (mtime_ms, file_len);

        match self.entries.get_mut(doc_id) {
            None => {
                let already_settled = modified_age.is_some_and(|age| age >= SAVE_DEBOUNCE_DURATION);
                let stable_since = if already_settled {
                    now.checked_sub(SAVE_DEBOUNCE_DURATION).unwrap_or(now)
                } else {
                    now
                };
                self.entries.insert(
                    doc_id.to_string(),
                    FileStabilityState {
                        last_seen_fp: fp,
                        stable_since,
                        last_dispatched_fp: None,
                    },
                );
                if already_settled {
                    DebounceDecision::ReadyToScan
                } else {
                    DebounceDecision::Debouncing
                }
            }
            Some(entry) => {
                if entry.last_dispatched_fp == Some(fp) {
                    entry.last_seen_fp = fp;
                    return DebounceDecision::Unchanged;
                }

                if entry.last_seen_fp != fp {
                    // File is actively being written by Photoshop/Illustrator — reset debounce timer
                    entry.last_seen_fp = fp;
                    entry.stable_since = now;
                    return DebounceDecision::Debouncing;
                }

                if now.duration_since(entry.stable_since) >= SAVE_DEBOUNCE_DURATION {
                    DebounceDecision::ReadyToScan
                } else {
                    DebounceDecision::Debouncing
                }
            }
        }
    }

    /// Marks `(mtime_ms, file_len)` as dispatched so identical fingerprints are deduplicated.
    pub fn mark_dispatched(&mut self, doc_id: &str, mtime_ms: u128, file_len: u64) {
        if let Some(entry) = self.entries.get_mut(doc_id) {
            entry.last_dispatched_fp = Some((mtime_ms, file_len));
        }
    }

    /// Drops state for closed documents to keep memory bounded.
    pub fn retain_docs(&mut self, active_ids: &HashSet<String>) {
        self.entries.retain(|k, _| active_ids.contains(k));
    }
}

struct AdobeScanJob {
    doc_id: String,
    app_name: String,
    window_title: String,
    doc_name: String,
    file_path: PathBuf,
    mtime_ms: u128,
    file_len: u64,
    detected_at: u64,
}

type CompletedScanRecord = (u128, u64, PendingAdobeDocument);

pub struct AdobeListener;

impl AdobeListener {
    /// Returns the live number of background Adobe document scans currently in progress.
    pub fn active_scan_count() -> usize {
        ACTIVE_ADOBE_SCANS.load(Ordering::Relaxed)
    }

    /// Returns the configured parallel scan worker count.
    pub const fn scan_worker_count() -> usize {
        ADOBE_SCAN_WORKERS
    }

    /// Starts the Adobe CC Auto-Activation HTTP/JSON-RPC bridge on `127.0.0.1:<port>` backed
    /// by a bounded multi-threaded worker pool (4–8 worker threads) alongside the async
    /// parallel Adobe active-document monitor.
    pub fn start(state: Arc<RwLock<AppState>>, port: u16) {
        Self::start_window_monitor(Arc::clone(&state));
        Self::start_http_bridge(state, port);
    }

    /// Starts only the multi-threaded HTTP/JSON-RPC bridge listener on `127.0.0.1:<port>`.
    pub fn start_http_bridge(state: Arc<RwLock<AppState>>, port: u16) {
        let addr = format!("127.0.0.1:{}", port);
        let server = match Server::http(&addr) {
            Ok(s) => {
                println!(
                    " Adobe CC Auto-Activation Listener running on http://{}",
                    addr
                );
                s
            }
            Err(e) => {
                eprintln!(
                    "[!] Failed to bind Adobe CC listener on port {}: {}",
                    port, e
                );
                return;
            }
        };

        let worker_count = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(ADOBE_BRIDGE_MIN_WORKERS)
            .clamp(ADOBE_BRIDGE_MIN_WORKERS, ADOBE_BRIDGE_MAX_WORKERS);

        let (tx, rx) = mpsc::sync_channel::<tiny_http::Request>(ADOBE_BRIDGE_QUEUE_CAPACITY);
        let shared_rx = Arc::new(Mutex::new(rx));

        for idx in 0..worker_count {
            let rx_arc = Arc::clone(&shared_rx);
            let state_arc = Arc::clone(&state);
            let _ = thread::Builder::new()
                .name(format!("fontivo-adobe-bridge-{}", idx))
                .spawn(move || loop {
                    let req = {
                        let Ok(guard) = rx_arc.lock() else {
                            break;
                        };
                        match guard.recv() {
                            Ok(r) => r,
                            Err(_) => break,
                        }
                    };
                    Self::handle_bridge_request(req, &state_arc, port);
                });
        }

        let _ = thread::Builder::new()
            .name("fontivo-adobe-accept".to_string())
            .spawn(move || {
                for req in server.incoming_requests() {
                    if tx.send(req).is_err() {
                        break;
                    }
                }
            });
    }

    /// Matches a library font accurately using `routes::adobe::matches_design_font` for PostScript
    /// names (preventing naive substring collisions like `"Inter"` or `"MyriadPro-Regular"` hitting
    /// unrelated fonts) while preserving exact family lookup ONLY when `target_ps` is absent/empty
    /// (e.g. `{"family":"Cairo"}`), so `{"postScriptName":"Poppins-BlackItalic","family":"Poppins"}`
    /// never falls back to `Poppins-Regular`.
    fn find_matching_library_font(
        fonts: &[crate::server::state::FontRecord],
        target_ps: Option<&str>,
        target_fam: Option<&str>,
    ) -> Option<crate::server::state::FontRecord> {
        if let Some(ps) = target_ps.map(str::trim).filter(|s| !s.is_empty()) {
            return fonts
                .iter()
                .find(|f| super::routes::adobe::matches_design_font(ps, f))
                .cloned();
        }
        if let Some(fam) = target_fam.map(str::trim).filter(|s| !s.is_empty()) {
            return fonts
                .iter()
                .find(|f| {
                    f.family
                        .as_deref()
                        .is_some_and(|ff| ff.eq_ignore_ascii_case(fam))
                        || f.display_name
                            .as_deref()
                            .is_some_and(|dd| dd.eq_ignore_ascii_case(fam))
                })
                .cloned();
        }
        None
    }

    fn handle_bridge_request(
        mut req: tiny_http::Request,
        state: &Arc<RwLock<AppState>>,
        port: u16,
    ) {
        let url = req.url().to_string();
        let method = req.method().to_string();

        // Origin & CORS Security Validation: Protect against cross-site attacks
        let origin_header = req
            .headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case("Origin"));
        let validated_origin =
            match super::security::validate_origin(origin_header.map(|h| h.value.as_str()), port) {
                Ok(val) => val,
                Err(e) => {
                    let res = Response::from_string(format!("403 Forbidden: {}", e))
                        .with_status_code(StatusCode(403));
                    let _ = req.respond(res);
                    return;
                }
            };

        // Never set wildcard '*' for sensitive Adobe socket endpoints
        let cors_origin_str =
            validated_origin.unwrap_or_else(|| format!("http://127.0.0.1:{}", port));
        let cors_header = Header::from_bytes(
            &b"Access-Control-Allow-Origin"[..],
            cors_origin_str.as_bytes(),
        )
        .unwrap();
        let cors_methods = Header::from_bytes(
            &b"Access-Control-Allow-Methods"[..],
            &b"GET, POST, OPTIONS"[..],
        )
        .unwrap();
        let cors_headers =
            Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"Content-Type"[..]).unwrap();
        let json_header =
            Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();

        if method == "OPTIONS" {
            let mut res = Response::from_string("");
            res.add_header(cors_header);
            res.add_header(cors_methods);
            res.add_header(cors_headers);
            let _ = req.respond(res);
            return;
        }

        if method == "GET" && (url == "/" || url.is_empty()) {
            let body = serde_json::json!({
                "status": "ok",
                "app": "Fontivo",
                "version": env!("CARGO_PKG_VERSION"),
                "fontBaseCompatible": true,
                "maxFileSizeGb": 5,
                "supportsPsb": true,
                "smartPsdSeeker": true,
                "parallelWorkers": ADOBE_SCAN_WORKERS,
                "scanningCount": Self::active_scan_count()
            })
            .to_string();
            let mut res = Response::from_string(body);
            res.add_header(cors_header);
            res.add_header(json_header);
            let _ = req.respond(res);
        } else if method == "GET" && url.starts_with("/status") {
            let count = {
                let st = state.read().unwrap();
                st.active_font_ids.len()
            };
            let body = serde_json::json!({
                "running": true,
                "activeFonts": count,
                "maxFileSizeGb": 5,
                "supportsPsb": true,
                "smartPsdSeeker": true,
                "parallelWorkers": ADOBE_SCAN_WORKERS,
                "scanningCount": Self::active_scan_count()
            })
            .to_string();
            let mut res = Response::from_string(body);
            res.add_header(cors_header);
            res.add_header(json_header);
            let _ = req.respond(res);
        } else if method == "POST"
            && (url.starts_with("/activate") || url == "/" || url == "/rpc" || url == "/jsonrpc")
        {
            let mut body = String::new();
            let _ = req
                .as_reader()
                .take(10 * 1024 * 1024)
                .read_to_string(&mut body);

            // Check for JSON-RPC 2.0 payload from Adobe Photoshop CEP
            if body.contains("\"jsonrpc\"") {
                Self::handle_json_rpc(&body, state, cors_header, json_header, req);
                return;
            }

            #[derive(serde::Deserialize)]
            struct ActivateReq {
                #[serde(rename = "postscriptName")]
                post_script_name: Option<String>,
                family: Option<String>,
            }

            let parsed: Result<ActivateReq, _> = serde_json::from_str(&body);
            let mut activated_name = None;

            if let Ok(data) = parsed {
                let mut st = state.write().unwrap();
                let found = Self::find_matching_library_font(
                    &st.fonts,
                    data.post_script_name.as_deref(),
                    data.family.as_deref(),
                );

                if let Some(font) = found {
                    let _ = st.activator.activate_ram(&font.path);
                    st.active_font_ids.insert(font.id);
                    if let Some(f_mut) = st.fonts.iter_mut().find(|f| f.id == font.id) {
                        f_mut.is_active = true;
                    }
                    st.save_active_fonts();
                    activated_name = Some(font.display_name.unwrap_or(font.name));
                }
            }

            let res_body = if let Some(name) = activated_name {
                println!(" Adobe CC auto-activated font: {}", name);
                serde_json::json!({ "success": true, "font": name }).to_string()
            } else {
                r#"{"success":false,"message":"Font not found in library"}"#.to_string()
            };

            let mut res = Response::from_string(res_body);
            res.add_header(cors_header);
            res.add_header(json_header);
            let _ = req.respond(res);
        } else if method == "POST" && url.starts_with("/deactivate") {
            let mut body = String::new();
            let _ = req
                .as_reader()
                .take(10 * 1024 * 1024)
                .read_to_string(&mut body);

            #[derive(serde::Deserialize)]
            struct DeactivateReq {
                #[serde(rename = "postscriptName")]
                post_script_name: Option<String>,
                family: Option<String>,
            }

            let parsed: Result<DeactivateReq, _> = serde_json::from_str(&body);
            if let Ok(data) = parsed {
                let mut st = state.write().unwrap();
                let target_ps = data.post_script_name.map(|s| s.to_lowercase());
                let target_fam = data.family.map(|s| s.to_lowercase());

                let found = st
                    .fonts
                    .iter()
                    .find(|f| {
                        if let Some(ref ps) = target_ps {
                            if let Some(ref f_ps) = f.post_script_name {
                                if f_ps.to_lowercase() == *ps {
                                    return true;
                                }
                            }
                        }
                        if let Some(ref fam) = target_fam {
                            if let Some(ref f_fam) = f.family {
                                if f_fam.to_lowercase() == *fam {
                                    return true;
                                }
                            }
                        }
                        false
                    })
                    .cloned();

                if let Some(font) = found {
                    let _ = st.activator.deactivate_ram(&font.path);
                    st.active_font_ids.remove(&font.id);
                    if let Some(f_mut) = st.fonts.iter_mut().find(|f| f.id == font.id) {
                        f_mut.is_active = false;
                    }
                    st.save_active_fonts();
                }
            }

            let mut res = Response::from_string(r#"{"success":true}"#);
            res.add_header(cors_header);
            res.add_header(json_header);
            let _ = req.respond(res);
        } else {
            let mut res = Response::from_string("Not Found").with_status_code(StatusCode(404));
            res.add_header(cors_header);
            let _ = req.respond(res);
        }
    }

    /// Handles Adobe Photoshop / Illustrator CEP JSON-RPC 2.0 messages over loopback socket
    pub fn handle_json_rpc(
        body: &str,
        state: &Arc<RwLock<AppState>>,
        cors_header: Header,
        json_header: Header,
        req: tiny_http::Request,
    ) {
        #[derive(serde::Deserialize)]
        struct JsonRpcMessage {
            #[allow(dead_code)]
            jsonrpc: Option<String>,
            id: Option<serde_json::Value>,
            method: Option<String>,
            params: Option<serde_json::Value>,
        }

        let parsed: Result<JsonRpcMessage, _> = serde_json::from_str(body);
        let res_str = match parsed {
            Err(_) => {
                r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}"#
                    .to_string()
            }
            Ok(msg) => {
                let req_id = msg.id.unwrap_or(serde_json::Value::Null);
                let method = msg.method.unwrap_or_default();
                match method.as_str() {
                    "queryMissingFonts" => {
                        let mut results = Vec::new();
                        let mut st = state.write().unwrap();
                        if let Some(params) = msg.params {
                            let font_queries =
                                if let Some(arr) = params.get("fonts").and_then(|v| v.as_array()) {
                                    arr.clone()
                                } else if let Some(arr) = params.as_array() {
                                    arr.clone()
                                } else {
                                    vec![]
                                };

                            for q in font_queries {
                                let (target_ps, target_fam) = if let Some(s) = q.as_str() {
                                    (Some(s), Some(s))
                                } else {
                                    (
                                        q.get("postscriptName")
                                            .or_else(|| q.get("postScriptName"))
                                            .and_then(|v| v.as_str()),
                                        q.get("family").and_then(|v| v.as_str()),
                                    )
                                };

                                let found = Self::find_matching_library_font(
                                    &st.fonts, target_ps, target_fam,
                                );

                                if let Some(font) = found {
                                    let _ = st.activator.activate_ram(&font.path);
                                    st.active_font_ids.insert(font.id);
                                    if let Some(f_mut) =
                                        st.fonts.iter_mut().find(|f| f.id == font.id)
                                    {
                                        f_mut.is_active = true;
                                    }
                                    results.push(serde_json::json!({
                                        "font": font.display_name.unwrap_or(font.name),
                                        "postscriptName": font.post_script_name,
                                        "status": "activated",
                                        "available": true
                                    }));
                                } else {
                                    results.push(serde_json::json!({
                                        "font": target_ps.or(target_fam).unwrap_or_default(),
                                        "status": "missing",
                                        "available": false
                                    }));
                                }
                            }
                            st.save_active_fonts();
                        }

                        let resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "status": "ok",
                                "resolvedFonts": results,
                                "activeCount": st.active_font_ids.len()
                            }
                        });
                        resp.to_string()
                    }
                    "activate" | "activateFont" => {
                        let mut activated_name = None;
                        if let Some(params) = msg.params {
                            let target_ps = params
                                .get("postscriptName")
                                .or_else(|| params.get("postScriptName"))
                                .and_then(|v| v.as_str());
                            let target_fam = params.get("family").and_then(|v| v.as_str());

                            let mut st = state.write().unwrap();
                            let found =
                                Self::find_matching_library_font(&st.fonts, target_ps, target_fam);

                            if let Some(font) = found {
                                let _ = st.activator.activate_ram(&font.path);
                                st.active_font_ids.insert(font.id);
                                if let Some(f_mut) = st.fonts.iter_mut().find(|f| f.id == font.id) {
                                    f_mut.is_active = true;
                                }
                                st.save_active_fonts();
                                activated_name = Some(font.display_name.unwrap_or(font.name));
                            }
                        }

                        let resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "success": activated_name.is_some(),
                                "font": activated_name
                            }
                        });
                        resp.to_string()
                    }
                    "deactivate" | "deactivateFont" => {
                        if let Some(params) = msg.params {
                            let target_ps = params
                                .get("postscriptName")
                                .or_else(|| params.get("postScriptName"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_lowercase());
                            let target_fam = params
                                .get("family")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_lowercase());

                            let mut st = state.write().unwrap();
                            let found = st
                                .fonts
                                .iter()
                                .find(|f| {
                                    if let Some(ref ps) = target_ps {
                                        if let Some(ref f_ps) = f.post_script_name {
                                            if f_ps.to_lowercase() == *ps {
                                                return true;
                                            }
                                        }
                                    }
                                    if let Some(ref fam) = target_fam {
                                        if let Some(ref f_fam) = f.family {
                                            if f_fam.to_lowercase() == *fam {
                                                return true;
                                            }
                                        }
                                    }
                                    false
                                })
                                .cloned();

                            if let Some(font) = found {
                                let _ = st.activator.deactivate_ram(&font.path);
                                st.active_font_ids.remove(&font.id);
                                if let Some(f_mut) = st.fonts.iter_mut().find(|f| f.id == font.id) {
                                    f_mut.is_active = false;
                                }
                                st.save_active_fonts();
                            }
                        }

                        let resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "success": true }
                        });
                        resp.to_string()
                    }
                    "status" | "ping" => {
                        let count = {
                            let st = state.read().unwrap();
                            st.active_font_ids.len()
                        };
                        let resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "running": true,
                                "app": "Fontivo",
                                "version": env!("CARGO_PKG_VERSION"),
                                "activeFonts": count,
                                "maxFileSizeGb": 5,
                                "supportsPsb": true,
                                "smartPsdSeeker": true,
                                "parallelWorkers": ADOBE_SCAN_WORKERS,
                                "scanningCount": Self::active_scan_count()
                            }
                        });
                        resp.to_string()
                    }
                    _ => {
                        let resp = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32601, "message": "Method not found" }
                        });
                        resp.to_string()
                    }
                }
            }
        };

        let mut res = Response::from_string(res_str);
        res.add_header(cors_header);
        res.add_header(json_header);
        let _ = req.respond(res);
    }

    /// Parses a Photoshop / Illustrator / InDesign window title into `(AppName, DocumentFileName)`.
    /// Example: `"Poster.psd @ 100% (RGB/8) * - Adobe Photoshop 2025"` -> `Some(("Photoshop", "Poster.psd"))`
    /// Supports `.psd`, `.psb`, `.ai`, `.indd`, `.pdf`, `.eps`.
    pub fn parse_adobe_window_title(app_exe: &str, title: &str) -> Option<(String, String)> {
        let exe_low = app_exe.to_ascii_lowercase();
        let app_name = if exe_low.contains("photoshop") {
            "Photoshop"
        } else if exe_low.contains("illustrator") {
            "Illustrator"
        } else if exe_low.contains("indesign") {
            "InDesign"
        } else {
            return None;
        };

        let trimmed = title.trim();
        if trimmed.is_empty() {
            return None;
        }

        // Extract the left-hand segment before " @ " or " - Adobe"
        let head = trimmed
            .split(" @ ")
            .next()
            .unwrap_or(trimmed)
            .split(" - Adobe")
            .next()
            .unwrap_or(trimmed)
            .trim()
            .trim_end_matches('*')
            .trim();

        let lower = head.to_ascii_lowercase();
        let valid_exts = [".psd", ".psb", ".ai", ".indd", ".pdf", ".eps"];
        for ext in valid_exts {
            if let Some(idx) = lower.rfind(ext) {
                let end = idx + ext.len();
                let candidate = head[..end].trim();
                let file_name = Path::new(candidate)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(candidate)
                    .trim();
                if !file_name.is_empty() {
                    return Some((app_name.to_string(), file_name.to_string()));
                }
            }
        }

        None
    }

    /// Decodes ANSI bytes using the active Windows codepage (`CP_ACP`, e.g. CP1256 on Arabic Windows)
    /// so `0x1C` `.lnk` `LocalBasePath` entries with non-ASCII paths never turn into `U+FFFD`.
    #[cfg(windows)]
    fn decode_lnk_ansi_bytes(bytes: &[u8]) -> String {
        if bytes.is_empty() {
            return String::new();
        }
        if bytes.is_ascii() {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        if bytes.len() <= i32::MAX as usize {
            #[link(name = "kernel32")]
            extern "system" {
                fn MultiByteToWideChar(
                    code_page: u32,
                    dw_flags: u32,
                    lp_multi_byte_str: *const u8,
                    cb_multi_byte: i32,
                    lp_wide_char_str: *mut u16,
                    cch_wide_char: i32,
                ) -> i32;
            }
            const CP_ACP: u32 = 0;
            unsafe {
                let needed = MultiByteToWideChar(
                    CP_ACP,
                    0,
                    bytes.as_ptr(),
                    bytes.len() as i32,
                    std::ptr::null_mut(),
                    0,
                );
                if needed > 0 {
                    let mut wide = vec![0u16; needed as usize];
                    let written = MultiByteToWideChar(
                        CP_ACP,
                        0,
                        bytes.as_ptr(),
                        bytes.len() as i32,
                        wide.as_mut_ptr(),
                        needed,
                    );
                    if written > 0 {
                        return String::from_utf16_lossy(&wide[..written as usize]);
                    }
                }
            }
        }
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[cfg(not(windows))]
    fn decode_lnk_ansi_bytes(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// Extracts an exact UTF-16LE path from Windows `LinkTargetIDList` items (`0x2F` drive root +
    /// `0xBEEF0004` v3/v7/v8/v9 long-filename extension blocks). Works cross-platform with zero
    /// codepage assumptions, fixing Arabic/Unicode shortcuts whose `LinkInfo` header is `0x1C`.
    fn parse_lnk_idlist_unicode_path(id_list: &[u8]) -> Option<String> {
        let mut p = 0usize;
        let mut drive: Option<String> = None;
        let mut segments: Vec<String> = Vec::new();

        while p + 2 <= id_list.len() {
            let sz = u16::from_le_bytes([id_list[p], id_list[p + 1]]) as usize;
            if sz < 2 {
                break;
            }
            let item_end = p.checked_add(sz)?;
            if item_end > id_list.len() {
                break;
            }
            let item = &id_list[p..item_end];
            p = item_end;

            if item.len() < 3 {
                continue;
            }
            match item[2] {
                // Drive root SHITEMID (e.g. "C:\")
                0x2F if item.len() >= 6 => {
                    let root_bytes = &item[3..6];
                    if root_bytes[0].is_ascii_alphabetic()
                        && root_bytes[1] == b':'
                        && (root_bytes[2] == b'\\' || root_bytes[2] == b'/')
                    {
                        drive = Some(format!("{}:\\", root_bytes[0] as char));
                    }
                }
                // File/folder SHITEMIDs carrying optional BEEF0004 Unicode long-name extension
                0x31 | 0x32 | 0x35 | 0x36 => {
                    if drive.is_none() {
                        continue;
                    }
                    let mut found_ext = None;
                    let mut k = 4usize;
                    while item.len() >= 12 && k + 4 <= item.len() {
                        if item[k..k + 4] == [0x04, 0x00, 0xEF, 0xBE] {
                            let ext_start = k - 4;
                            let ext_sz =
                                u16::from_le_bytes([item[ext_start], item[ext_start + 1]]) as usize;
                            let ext_ver =
                                u16::from_le_bytes([item[ext_start + 2], item[ext_start + 3]]);
                            let name_off = if ext_ver >= 9 {
                                46
                            } else if ext_ver == 8 {
                                42
                            } else if ext_ver == 7 {
                                38
                            } else if ext_ver >= 3 {
                                20
                            } else {
                                break;
                            };
                            let ext_end = ext_start.saturating_add(ext_sz).min(item.len());
                            if ext_start + name_off + 2 <= ext_end {
                                // Exclude trailing 2-byte FirstOffset field when present
                                let str_end = ext_end.saturating_sub(2);
                                if ext_start + name_off + 2 <= str_end {
                                    let slice = &item[ext_start + name_off..str_end];
                                    let mut units = Vec::new();
                                    let mut u = 0usize;
                                    while u + 1 < slice.len() {
                                        let code = u16::from_le_bytes([slice[u], slice[u + 1]]);
                                        if code == 0 {
                                            break;
                                        }
                                        units.push(code);
                                        u += 2;
                                    }
                                    let seg = String::from_utf16_lossy(&units).trim().to_string();
                                    if !seg.is_empty() {
                                        found_ext = Some(seg);
                                    }
                                }
                            }
                            break;
                        }
                        k += 1;
                    }
                    if let Some(seg) = found_ext {
                        segments.push(seg);
                    } else {
                        // Missing BEEF0004 on a path segment after drive root: avoid returning a truncated path.
                        return None;
                    }
                }
                _ => {}
            }
        }

        if let Some(drv) = drive {
            if !segments.is_empty() {
                return Some(format!("{}{}", drv, segments.join("\\")));
            }
        }
        None
    }

    /// Reads `RELATIVE_PATH` and `WORKING_DIR` from the MS-SHLLINK `StringData` section.
    #[cfg(windows)]
    fn parse_lnk_string_data(
        bytes: &[u8],
        start_offset: usize,
        link_flags: u32,
    ) -> (Option<String>, Option<String>) {
        const FLAG_HAS_NAME: u32 = 0x0000_0004;
        const FLAG_HAS_RELATIVE_PATH: u32 = 0x0000_0008;
        const FLAG_HAS_WORKING_DIR: u32 = 0x0000_0010;
        const FLAG_IS_UNICODE: u32 = 0x0000_0080;

        let is_unicode = (link_flags & FLAG_IS_UNICODE) != 0;
        let mut cursor = start_offset;
        let mut rel_path = None;
        let mut work_dir = None;

        for flag in [FLAG_HAS_NAME, FLAG_HAS_RELATIVE_PATH, FLAG_HAS_WORKING_DIR] {
            if (link_flags & flag) == 0 {
                continue;
            }
            if cursor + 2 > bytes.len() {
                break;
            }
            let char_count = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
            cursor += 2;
            let byte_len = if is_unicode {
                match char_count.checked_mul(2) {
                    Some(n) => n,
                    None => break,
                }
            } else {
                char_count
            };
            let end = match cursor.checked_add(byte_len) {
                Some(e) if e <= bytes.len() => e,
                _ => break,
            };
            let val = if is_unicode {
                let mut units = Vec::with_capacity(char_count);
                let mut i = cursor;
                while i + 1 < end {
                    units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
                    i += 2;
                }
                String::from_utf16_lossy(&units)
            } else {
                Self::decode_lnk_ansi_bytes(&bytes[cursor..end])
            };
            cursor = end;
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                if flag == FLAG_HAS_RELATIVE_PATH {
                    rel_path = Some(trimmed);
                } else if flag == FLAG_HAS_WORKING_DIR {
                    work_dir = Some(trimmed);
                }
            }
        }

        (rel_path, work_dir)
    }

    /// Pure-Rust MS-SHLLINK (`.lnk`) binary parser (ZERO child processes / ZERO PowerShell).
    ///
    /// Resolution priority (preserves exact Arabic/Unicode paths on Windows 11 `0x1C` shortcuts):
    /// 1. `LinkInfo` Unicode (`LocalBasePathUnicode` + `CommonPathSuffixUnicode`, `header >= 0x24`)
    /// 2. `LinkTargetIDList` drive root (`0x2F`) + `BEEF0004` UTF-16LE long filenames
    /// 3. `LinkInfo` ANSI (`LocalBasePath` + `CommonPathSuffix`) / UNC decoded with `CP_ACP` on Windows
    pub fn parse_windows_lnk_bytes(bytes: &[u8]) -> Option<String> {
        const SHELL_LINK_HEADER_SIZE: usize = 0x4C; // 76 bytes
        const LINK_CLSID: [u8; 16] = [
            0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x46,
        ];
        const FLAG_HAS_LINK_TARGET_ID_LIST: u32 = 0x0000_0001;
        const FLAG_HAS_LINK_INFO: u32 = 0x0000_0002;
        const LINK_INFO_VOLUME_AND_LOCAL_PATH: u32 = 0x0000_0001;
        const LINK_INFO_COMMON_NETWORK_LINK: u32 = 0x0000_0002;

        fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
            let s = buf.get(off..off.checked_add(2)?)?;
            Some(u16::from_le_bytes([s[0], s[1]]))
        }

        fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
            let s = buf.get(off..off.checked_add(4)?)?;
            Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        }

        fn read_ansi_nul(buf: &[u8], off: usize) -> String {
            if off >= buf.len() {
                return String::new();
            }
            let slice = &buf[off..];
            let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
            AdobeListener::decode_lnk_ansi_bytes(&slice[..end])
        }

        fn read_utf16le_nul(buf: &[u8], off: usize) -> String {
            if off >= buf.len() {
                return String::new();
            }
            let mut units = Vec::new();
            let mut i = off;
            while i + 1 < buf.len() {
                let code = u16::from_le_bytes([buf[i], buf[i + 1]]);
                if code == 0 {
                    break;
                }
                units.push(code);
                i += 2;
            }
            String::from_utf16_lossy(&units)
        }

        fn combine_path(base: &str, suffix: &str) -> String {
            let b = base.trim();
            let s = suffix.trim();
            if b.is_empty() {
                return s.to_string();
            }
            if s.is_empty() {
                return b.to_string();
            }
            if b.ends_with('\\') || b.ends_with('/') || s.starts_with('\\') || s.starts_with('/') {
                format!("{}{}", b, s)
            } else {
                format!("{}\\{}", b, s)
            }
        }

        if bytes.len() < SHELL_LINK_HEADER_SIZE {
            return None;
        }
        if read_u32_le(bytes, 0)? as usize != SHELL_LINK_HEADER_SIZE {
            return None;
        }
        if bytes.get(4..20)? != LINK_CLSID {
            return None;
        }

        let link_flags = read_u32_le(bytes, 20)?;
        let mut cursor = SHELL_LINK_HEADER_SIZE;
        let mut idlist_unicode_path: Option<String> = None;

        // Parse LinkTargetIDList when present (also provides exact UTF-16LE path via BEEF0004)
        if (link_flags & FLAG_HAS_LINK_TARGET_ID_LIST) != 0 {
            let id_list_size = read_u16_le(bytes, cursor)? as usize;
            let id_start = cursor.checked_add(2)?;
            let id_end = id_start.checked_add(id_list_size)?;
            if id_end > bytes.len() {
                return None;
            }
            idlist_unicode_path = Self::parse_lnk_idlist_unicode_path(&bytes[id_start..id_end]);
            cursor = id_end;
        }

        // Parse LinkInfo structure when present
        if (link_flags & FLAG_HAS_LINK_INFO) != 0 && cursor.checked_add(28).is_some_and(|e| e <= bytes.len()) {
            let li_start = cursor;
            let link_info_size = read_u32_le(bytes, li_start)? as usize;
            let link_info_header_size = read_u32_le(bytes, li_start + 4)? as usize;
            if link_info_size >= 28 && link_info_header_size >= 28 {
                let li_end = li_start.checked_add(link_info_size)?;
                if li_end <= bytes.len() {
                    let li = &bytes[li_start..li_end];
                    let link_info_flags = read_u32_le(li, 8)?;
                    let local_base_path_off = read_u32_le(li, 16)? as usize;
                    let common_net_link_off = read_u32_le(li, 20)? as usize;
                    let common_path_suffix_off = read_u32_le(li, 24)? as usize;

                    let (local_base_uni_off, common_suffix_uni_off) =
                        if link_info_header_size >= 0x24 && li.len() >= 36 {
                            (read_u32_le(li, 28)? as usize, read_u32_le(li, 32)? as usize)
                        } else {
                            (0, 0)
                        };

                    // 1. Prefer LinkInfo Unicode fields when present (header >= 0x24)
                    if (link_info_flags & LINK_INFO_VOLUME_AND_LOCAL_PATH) != 0
                        && local_base_uni_off > 0
                        && local_base_uni_off < li.len()
                    {
                        let base = read_utf16le_nul(li, local_base_uni_off);
                        let suffix =
                            if common_suffix_uni_off > 0 && common_suffix_uni_off < li.len() {
                                read_utf16le_nul(li, common_suffix_uni_off)
                            } else {
                                String::new()
                            };
                        let combined = combine_path(&base, &suffix);
                        if !combined.is_empty() {
                            return Some(combined);
                        }
                    }

                    // 2. Prefer LinkTargetIDList BEEF0004 UTF-16LE path over lossy ANSI LinkInfo
                    if let Some(ref uni_path) = idlist_unicode_path {
                        return Some(uni_path.clone());
                    }

                    // 3. Local disk ANSI LocalBasePath (decoded via CP_ACP on Windows)
                    if (link_info_flags & LINK_INFO_VOLUME_AND_LOCAL_PATH) != 0
                        && local_base_path_off > 0
                        && local_base_path_off < li.len()
                    {
                        let base = read_ansi_nul(li, local_base_path_off);
                        let suffix =
                            if common_path_suffix_off > 0 && common_path_suffix_off < li.len() {
                                read_ansi_nul(li, common_path_suffix_off)
                            } else {
                                String::new()
                            };
                        let combined = combine_path(&base, &suffix);
                        if !combined.is_empty() {
                            return Some(combined);
                        }
                    }

                    // 4. Network share (UNC) CommonNetworkRelativeLink + CommonPathSuffix
                    if (link_info_flags & LINK_INFO_COMMON_NETWORK_LINK) != 0
                        && common_net_link_off > 0
                        && common_net_link_off
                            .checked_add(20)
                            .is_some_and(|e| e <= li.len())
                    {
                        let cn_slice = &li[common_net_link_off..];
                        let cn_size = read_u32_le(cn_slice, 0)? as usize;
                        if cn_size >= 20 && cn_size <= cn_slice.len() {
                            let cn = &cn_slice[..cn_size];
                            let net_name_off = read_u32_le(cn, 8)? as usize;

                            if net_name_off > 0x14 && cn.len() >= 24 {
                                let net_name_uni_off = read_u32_le(cn, 20)? as usize;
                                if net_name_uni_off > 0 && net_name_uni_off < cn.len() {
                                    let base = read_utf16le_nul(cn, net_name_uni_off);
                                    let suffix = if common_suffix_uni_off > 0
                                        && common_suffix_uni_off < li.len()
                                    {
                                        read_utf16le_nul(li, common_suffix_uni_off)
                                    } else if common_path_suffix_off > 0
                                        && common_path_suffix_off < li.len()
                                    {
                                        read_ansi_nul(li, common_path_suffix_off)
                                    } else {
                                        String::new()
                                    };
                                    let combined = combine_path(&base, &suffix);
                                    if !combined.is_empty() {
                                        return Some(combined);
                                    }
                                }
                            }

                            if net_name_off > 0 && net_name_off < cn.len() {
                                let base = read_ansi_nul(cn, net_name_off);
                                let suffix = if common_path_suffix_off > 0
                                    && common_path_suffix_off < li.len()
                                {
                                    read_ansi_nul(li, common_path_suffix_off)
                                } else {
                                    String::new()
                                };
                                let combined = combine_path(&base, &suffix);
                                if !combined.is_empty() {
                                    return Some(combined);
                                }
                            }
                        }
                    }
                }
            }
        }

        idlist_unicode_path
    }

    /// Resolves candidate target paths from `.lnk` bytes, falling back to Unicode `StringData`
    /// (`WORKING_DIR` + `expected_name` / `RELATIVE_PATH`) when `LinkInfo` / `IDList` cannot resolve.
    #[cfg(windows)]
    fn resolve_lnk_target_candidates(
        bytes: &[u8],
        lnk_path: &Path,
        expected_name: &str,
    ) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(primary) = Self::parse_windows_lnk_bytes(bytes) {
            out.push(PathBuf::from(primary));
        }
        if bytes.len() >= 0x4C {
            let flags = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            let mut cursor = 0x4Cusize;
            let mut ok = true;
            if (flags & 0x01) != 0 {
                if cursor + 2 <= bytes.len() {
                    let id_sz = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
                    cursor = cursor.saturating_add(2).saturating_add(id_sz);
                } else {
                    ok = false;
                }
            }
            if ok && (flags & 0x02) != 0 {
                if cursor + 4 <= bytes.len() {
                    let li_sz = u32::from_le_bytes([
                        bytes[cursor],
                        bytes[cursor + 1],
                        bytes[cursor + 2],
                        bytes[cursor + 3],
                    ]) as usize;
                    cursor = cursor.saturating_add(li_sz);
                } else {
                    ok = false;
                }
            }
            if ok && cursor <= bytes.len() {
                let (rel_path, work_dir) = Self::parse_lnk_string_data(bytes, cursor, flags);
                if let Some(wd) = work_dir {
                    out.push(PathBuf::from(wd).join(expected_name));
                }
                if let (Some(rp), Some(parent)) = (rel_path, lnk_path.parent()) {
                    out.push(parent.join(rp));
                }
            }
        }
        out
    }

    /// Resolves an open document's full disk path from `%APPDATA%\Microsoft\Windows\Recent\<doc>.lnk`
    /// using our native pure-Rust MS-SHLLINK binary parser in < 0.2ms with ZERO child processes.
    #[cfg(windows)]
    fn resolve_from_windows_recent(doc_name: &str) -> Option<PathBuf> {
        let appdata = env::var("APPDATA").ok()?;
        let recent_dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Recent");
        if !recent_dir.is_dir() {
            return None;
        }

        // Guard against any path separators in window titles
        let clean_name = Path::new(doc_name).file_name()?.to_str()?;
        let expected_lnk_low = format!("{}.lnk", clean_name).to_ascii_lowercase();
        let mut lnk_path = recent_dir.join(format!("{}.lnk", clean_name));
        if !lnk_path.is_file() {
            let entries = fs::read_dir(&recent_dir).ok()?;
            let mut found = None;
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                    if fname.to_ascii_lowercase() == expected_lnk_low && p.is_file() {
                        found = Some(p);
                        break;
                    }
                }
            }
            lnk_path = found?;
        }

        let meta = fs::metadata(&lnk_path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_LNK_FILE_BYTES {
            return None;
        }

        let bytes = fs::read(&lnk_path).ok()?;
        for target in Self::resolve_lnk_target_candidates(&bytes, &lnk_path, clean_name) {
            if target.is_file() {
                if let Some(target_name) = target.file_name().and_then(|s| s.to_str()) {
                    if target_name.eq_ignore_ascii_case(clean_name) {
                        return Some(target);
                    }
                }
            }
        }
        None
    }

    #[cfg(not(windows))]
    fn resolve_from_windows_recent(_doc_name: &str) -> Option<PathBuf> {
        None
    }

    /// Searches candidate directories for a design file matching `doc_name`, checking root directories directly first,
    /// then Windows Recent shortcuts (for custom work folders/drives), then a bounded recursive walk.
    pub fn resolve_adobe_document_path(
        doc_name: &str,
        search_roots: &[PathBuf],
    ) -> Option<PathBuf> {
        let target_low = doc_name.to_ascii_lowercase();

        // 1. Instant direct root check (e.g. Downloads/doc_name, Desktop/doc_name)
        for root in search_roots {
            if !root.exists() || !root.is_dir() {
                continue;
            }
            let direct = root.join(doc_name);
            if direct.exists() && direct.is_file() {
                return Some(direct);
            }
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                            if fname.to_ascii_lowercase() == target_low {
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }

        // 2. Check Windows Recent shortcuts (%APPDATA%\Microsoft\Windows\Recent\<doc>.lnk)
        // using native pure-Rust binary parser (< 0.2ms, zero PowerShell).
        if let Some(recent_match) = Self::resolve_from_windows_recent(doc_name) {
            return Some(recent_match);
        }

        // 3. Bounded recursive search for subdirectories (e.g. project subfolders)
        fn walk_limited(
            dir: &Path,
            target_low: &str,
            depth: usize,
            visited: &mut usize,
        ) -> Option<PathBuf> {
            if depth > 3 || *visited > 3000 {
                return None;
            }
            let entries = fs::read_dir(dir).ok()?;
            for entry in entries.flatten() {
                *visited += 1;
                if *visited > 3000 {
                    return None;
                }
                let p = entry.path();
                if p.is_file() {
                    if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                        if fname.to_ascii_lowercase() == target_low {
                            return Some(p);
                        }
                    }
                } else if p.is_dir() && depth < 3 {
                    let dir_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if !dir_name.starts_with('.') && !dir_name.eq_ignore_ascii_case("node_modules")
                    {
                        if let Some(found) = walk_limited(&p, target_low, depth + 1, visited) {
                            return Some(found);
                        }
                    }
                }
            }
            None
        }

        for root in search_roots {
            if root.exists() && root.is_dir() {
                let mut visited = 0usize;
                if let Some(found) = walk_limited(root, &target_low, 0, &mut visited) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// Collects standard user design directories (Downloads, Desktop, Documents, Pictures + custom downloads + OneDrive)
    fn default_design_search_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        // Custom Fontivo downloads directory first
        roots.push(crate::engine::downloader::LibraryStorageManager::get_downloads_dir());

        if let Ok(profile) = env::var("USERPROFILE") {
            let base = PathBuf::from(profile);
            roots.push(base.join("Downloads"));
            roots.push(base.join("Desktop"));
            roots.push(base.join("Documents"));
            roots.push(base.join("Pictures"));
            let onedrive = base.join("OneDrive");
            if onedrive.exists() {
                roots.push(onedrive.join("Desktop"));
                roots.push(onedrive.join("Documents"));
                roots.push(onedrive.join("Pictures"));
            }
        }
        roots
    }

    #[cfg(windows)]
    fn enumerate_open_adobe_windows() -> (Vec<String>, Vec<(String, String, String)>) {
        use windows::core::{BOOL, PWSTR};
        use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GetWindowTextLengthW, GetWindowTextW,
            GetWindowThreadProcessId, IsWindowVisible,
        };

        struct Collector {
            running_apps: HashSet<String>,
            seen_doc_ids: HashSet<String>,
            docs: Vec<(String, String, String)>, // (app_name, window_title, doc_name)
        }

        struct ChildCtx<'a> {
            exe_name: &'a str,
            collector: &'a mut Collector,
        }

        unsafe extern "system" fn enum_child_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 || len > 512 {
                return BOOL(1);
            }
            let mut title_buf = vec![0u16; (len + 1) as usize];
            let read_len = GetWindowTextW(hwnd, &mut title_buf);
            if read_len <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..read_len as usize]);
            let ctx = &mut *(lparam.0 as *mut ChildCtx);
            if let Some((app, doc_name)) =
                AdobeListener::parse_adobe_window_title(ctx.exe_name, &title)
            {
                let key = format!(
                    "{}::{}",
                    app.to_ascii_lowercase(),
                    doc_name.to_ascii_lowercase()
                );
                if ctx.collector.seen_doc_ids.insert(key) {
                    ctx.collector.docs.push((app, title, doc_name));
                }
            }
            BOOL(1)
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 || len > 512 {
                return BOOL(1);
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return BOOL(1);
            }

            let proc_handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(h) => h,
                Err(_) => return BOOL(1),
            };

            let mut exe_buf = [0u16; 512];
            let mut exe_len = exe_buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                proc_handle,
                PROCESS_NAME_WIN32,
                PWSTR(exe_buf.as_mut_ptr()),
                &mut exe_len,
            )
            .is_ok();
            let _ = CloseHandle(proc_handle);

            if !ok || exe_len == 0 {
                return BOOL(1);
            }

            let exe_path = String::from_utf16_lossy(&exe_buf[..exe_len as usize]);
            let exe_name = Path::new(&exe_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            let is_adobe = exe_name == "photoshop.exe"
                || exe_name == "illustrator.exe"
                || exe_name == "indesign.exe";
            if !is_adobe {
                return BOOL(1);
            }

            let mut title_buf = vec![0u16; (len + 1) as usize];
            let read_len = GetWindowTextW(hwnd, &mut title_buf);
            let title = if read_len > 0 {
                String::from_utf16_lossy(&title_buf[..read_len as usize])
            } else {
                String::new()
            };

            let collector = &mut *(lparam.0 as *mut Collector);
            let app_label = if exe_name.contains("photoshop") {
                "Photoshop"
            } else if exe_name.contains("illustrator") {
                "Illustrator"
            } else {
                "InDesign"
            };
            collector.running_apps.insert(app_label.to_string());

            if let Some((app, doc_name)) =
                AdobeListener::parse_adobe_window_title(&exe_name, &title)
            {
                let key = format!(
                    "{}::{}",
                    app.to_ascii_lowercase(),
                    doc_name.to_ascii_lowercase()
                );
                if collector.seen_doc_ids.insert(key) {
                    collector.docs.push((app, title, doc_name));
                }
            }

            // Also scan child MDI / OWL document windows so all open tabs & floating docs are detected
            let mut child_ctx = ChildCtx {
                exe_name: &exe_name,
                collector,
            };
            let _ = EnumChildWindows(
                Some(hwnd),
                Some(enum_child_cb),
                LPARAM(&mut child_ctx as *mut ChildCtx as isize),
            );

            BOOL(1)
        }

        let mut collector = Collector {
            running_apps: HashSet::new(),
            seen_doc_ids: HashSet::new(),
            docs: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_cb),
                LPARAM(&mut collector as *mut Collector as isize),
            );
        }

        let mut apps: Vec<String> = collector.running_apps.into_iter().collect();
        apps.sort();
        (apps, collector.docs)
    }

    #[cfg(not(windows))]
    fn enumerate_open_adobe_windows() -> (Vec<String>, Vec<(String, String, String)>) {
        (Vec::new(), Vec::new())
    }

    /// Starts the async non-blocking Adobe Active Document Monitor backed by a bounded 4-worker
    /// background scan pool with `(doc_id, mtime)` deduplication and a 2.5-second Save Debounce.
    ///
    /// Lock Discipline:
    /// - NEVER holds `state.read()` or `state.write()` during disk I/O, path resolution, or scanning.
    /// - Takes `state.read()` for < 1ms ONLY to match extracted font names against library records.
    /// - Takes `state.write()` for < 1ms ONLY to update `running_adobe_apps` and `pending_adobe_docs`.
    pub fn start_window_monitor(state: Arc<RwLock<AppState>>) {
        if WINDOW_MONITOR_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }

        let (scan_tx, scan_rx) = mpsc::sync_channel::<AdobeScanJob>(ADOBE_SCAN_QUEUE_CAPACITY);
        let shared_rx = Arc::new(Mutex::new(scan_rx));
        let in_flight: Arc<Mutex<HashSet<(String, u128)>>> = Arc::new(Mutex::new(HashSet::new()));
        let completed_scans: Arc<Mutex<HashMap<String, CompletedScanRecord>>> =
            Arc::new(Mutex::new(HashMap::new()));

        // Spawn bounded parallel document scan workers (up to 4 concurrent scans)
        for idx in 0..ADOBE_SCAN_WORKERS {
            let rx_arc = Arc::clone(&shared_rx);
            let state_arc = Arc::clone(&state);
            let in_flight_arc = Arc::clone(&in_flight);
            let completed_arc = Arc::clone(&completed_scans);

            let _ = thread::Builder::new()
                .name(format!("fontivo-adobe-scan-{}", idx))
                .spawn(move || loop {
                    let job = {
                        let Ok(guard) = rx_arc.lock() else {
                            break;
                        };
                        match guard.recv() {
                            Ok(j) => j,
                            Err(_) => break,
                        }
                    };

                    Self::execute_background_scan_job(
                        job,
                        &state_arc,
                        &in_flight_arc,
                        &completed_arc,
                    );
                });
        }

        // Lightweight monitor coordinator loop (ZERO state lock during window enumeration / path resolution)
        let _ = thread::Builder::new()
            .name("fontivo-adobe-monitor".to_string())
            .spawn(move || {
                let mut path_cache: HashMap<String, PathBuf> = HashMap::new();
                let mut miss_retry_after: HashMap<String, Instant> = HashMap::new();
                let mut debounce_tracker = SaveDebounceTracker::new();
                let mut session_docs: HashMap<String, (String, String, String)> = HashMap::new();
                let search_roots = Self::default_design_search_roots();
                let miss_cooldown = Duration::from_secs(15);

                loop {
                    let (running_apps, open_docs) = Self::enumerate_open_adobe_windows();
                    let running_set: HashSet<String> = running_apps
                        .iter()
                        .map(|a| a.to_ascii_lowercase())
                        .collect();

                    // Prune documents only when their host Adobe app exits.
                    // Photoshop 2026/2027 OWL tabbed UI exposes only the active tab in Win32
                    // window titles, so pruning absent tabs after 2s would erase all other open tabs.
                    session_docs.retain(|_, (app_name, _, _)| {
                        running_set.contains(&app_name.to_ascii_lowercase())
                    });

                    // Merge currently observed open documents into the active session map
                    for (app_name, window_title, doc_name) in open_docs {
                        let doc_id = format!(
                            "{}::{}",
                            app_name.to_ascii_lowercase(),
                            doc_name.to_ascii_lowercase()
                        );
                        session_docs.insert(doc_id, (app_name, window_title, doc_name));
                    }

                    let active_ids: HashSet<String> = session_docs.keys().cloned().collect();
                    debounce_tracker.retain_docs(&active_ids);
                    if let Ok(mut done_map) = completed_scans.lock() {
                        done_map.retain(|k, _| active_ids.contains(k));
                    }

                    let now_inst = Instant::now();
                    let now_sys = SystemTime::now();
                    let now_sec = now_sys
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();

                    let mut sorted_session: Vec<(String, (String, String, String))> = session_docs
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    sorted_session.sort_by(|a, b| a.0.cmp(&b.0));

                    let mut active_pending = Vec::with_capacity(sorted_session.len());

                    for (doc_id, (app_name, window_title, doc_name)) in sorted_session {
                        let key = doc_name.to_ascii_lowercase();
                        // Path resolution runs with ZERO state locks held
                        let resolved_path: Option<PathBuf> =
                            if let Some(cached_path) = path_cache.get(&key).cloned() {
                                if cached_path.is_file() {
                                    Some(cached_path)
                                } else {
                                    path_cache.remove(&key);
                                    None
                                }
                            } else if miss_retry_after
                                .get(&key)
                                .is_some_and(|retry_at| now_inst < *retry_at)
                            {
                                None
                            } else if let Some(found) =
                                Self::resolve_adobe_document_path(&doc_name, &search_roots)
                            {
                                miss_retry_after.remove(&key);
                                path_cache.insert(key, found.clone());
                                Some(found)
                            } else {
                                miss_retry_after.insert(key, now_inst + miss_cooldown);
                                None
                            };

                        if let Some(ref file_path) = resolved_path {
                            if let Ok(meta) = fs::metadata(file_path) {
                                let file_len = meta.len();
                                let modified_sys = meta.modified().ok();
                                let mtime_ms = modified_sys
                                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                    .map(|d| d.as_millis())
                                    .unwrap_or(0);
                                let modified_age =
                                    modified_sys.and_then(|t| now_sys.duration_since(t).ok());

                                // Apply 2.5s Save Debounce before dispatching background scan
                                let decision = debounce_tracker.observe_at(
                                    &doc_id,
                                    mtime_ms,
                                    file_len,
                                    modified_age,
                                    now_inst,
                                );

                                if decision == DebounceDecision::ReadyToScan {
                                    let dedup_key = (doc_id.clone(), mtime_ms);
                                    let should_queue = in_flight
                                        .lock()
                                        .map(|mut set| set.insert(dedup_key.clone()))
                                        .unwrap_or(false);

                                    if should_queue {
                                        let job = AdobeScanJob {
                                            doc_id: doc_id.clone(),
                                            app_name: app_name.clone(),
                                            window_title: window_title.clone(),
                                            doc_name: doc_name.clone(),
                                            file_path: file_path.clone(),
                                            mtime_ms,
                                            file_len,
                                            detected_at: now_sec,
                                        };
                                        if scan_tx.try_send(job).is_ok() {
                                            debounce_tracker
                                                .mark_dispatched(&doc_id, mtime_ms, file_len);
                                        } else if let Ok(mut set) = in_flight.lock() {
                                            set.remove(&dedup_key);
                                        }
                                    }
                                }
                            }
                        }

                        // Pull latest completed scan result for this document (non-blocking)
                        let existing_completed = completed_scans
                            .lock()
                            .ok()
                            .and_then(|map| map.get(&doc_id).map(|(_, _, d)| d.clone()));

                        if let Some(mut doc) = existing_completed {
                            doc.window_title = window_title;
                            active_pending.push(doc);
                        } else {
                            active_pending.push(PendingAdobeDocument {
                                id: doc_id,
                                app_name,
                                window_title,
                                document_name: doc_name,
                                file_path: resolved_path
                                    .as_ref()
                                    .map(|p| p.to_string_lossy().to_string()),
                                detected_at: now_sec,
                                matched_fonts: Vec::new(),
                                missing_fonts: Vec::new(),
                                matched_font_ids: Vec::new(),
                                already_active_count: 0,
                                total_fonts: 0,
                                dismissed: false,
                                activated: false,
                            });
                        }
                    }

                    // Brief <1ms write lock ONLY to publish updated running apps & live open Adobe docs
                    if let Ok(mut st) = state.write() {
                        st.running_adobe_apps = running_apps;

                        for doc in &mut active_pending {
                            if st.dismissed_adobe_doc_ids.contains(&doc.id) {
                                doc.dismissed = true;
                            }
                            if let Some(prev) =
                                st.pending_adobe_docs.iter().find(|p| p.id == doc.id)
                            {
                                if prev.activated {
                                    doc.activated = true;
                                }
                                if prev.dismissed {
                                    doc.dismissed = true;
                                }
                                // Keep previously scanned fonts if worker result arrived right before this write
                                if doc.total_fonts == 0 && prev.total_fonts > 0 {
                                    doc.matched_fonts = prev.matched_fonts.clone();
                                    doc.missing_fonts = prev.missing_fonts.clone();
                                    doc.matched_font_ids = prev.matched_font_ids.clone();
                                    doc.already_active_count = prev.already_active_count;
                                    doc.total_fonts = prev.total_fonts;
                                }
                            }
                        }

                        st.pending_adobe_docs = active_pending;
                    }

                    thread::sleep(Duration::from_secs(1));
                }
            });
    }

    /// Executes a single background design file scan without holding any `AppState` lock during
    /// disk validation or binary PSD/PSB scanning.
    fn execute_background_scan_job(
        job: AdobeScanJob,
        state: &Arc<RwLock<AppState>>,
        in_flight: &Arc<Mutex<HashSet<(String, u128)>>>,
        completed_scans: &Arc<Mutex<HashMap<String, CompletedScanRecord>>>,
    ) {
        let _scan_guard = ScanCountGuard::new();

        // 1. Validate & scan file on disk with ZERO AppState lock held!
        let extracted = if super::security::validate_design_file(&job.file_path).is_ok() {
            crate::scanner::adobe_scanner::AdobeScanner::extract_font_names_with_meta(
                &job.file_path,
            )
            .ok()
        } else {
            None
        };

        // 2. Match extracted fonts using a < 1ms read lock snapshot
        let pending_doc = if let Some(scan_meta) = extracted {
            let raw_names = scan_meta.fonts.clone();
            super::routes::adobe::register_document_extracted_fonts(&job.doc_id, raw_names);

            let inspection = {
                let st = state.read().unwrap();
                super::routes::adobe::build_design_inspection_with_meta(
                    scan_meta,
                    job.file_path.to_string_lossy().to_string(),
                    job.doc_name.clone(),
                    &st,
                )
            };

            PendingAdobeDocument {
                id: job.doc_id.clone(),
                app_name: job.app_name,
                window_title: job.window_title,
                document_name: job.doc_name,
                file_path: Some(job.file_path.to_string_lossy().to_string()),
                detected_at: job.detected_at,
                matched_fonts: inspection.available_fonts,
                missing_fonts: inspection.missing_fonts,
                matched_font_ids: inspection.available_ids,
                already_active_count: inspection.already_active_count,
                total_fonts: inspection.total_fonts,
                dismissed: false,
                activated: false,
            }
        } else {
            PendingAdobeDocument {
                id: job.doc_id.clone(),
                app_name: job.app_name,
                window_title: job.window_title,
                document_name: job.doc_name,
                file_path: Some(job.file_path.to_string_lossy().to_string()),
                detected_at: job.detected_at,
                matched_fonts: Vec::new(),
                missing_fonts: Vec::new(),
                matched_font_ids: Vec::new(),
                already_active_count: 0,
                total_fonts: 0,
                dismissed: false,
                activated: false,
            }
        };

        if let Ok(mut done_map) = completed_scans.lock() {
            done_map.insert(
                job.doc_id.clone(),
                (job.mtime_ms, job.file_len, pending_doc.clone()),
            );
        }

        if let Ok(mut inflight_set) = in_flight.lock() {
            inflight_set.remove(&(job.doc_id.clone(), job.mtime_ms));
        }

        // 3. Brief < 1ms write lock to publish the finished scan immediately to UI consumers
        if let Ok(mut st) = state.write() {
            let mut updated = pending_doc;
            if st.dismissed_adobe_doc_ids.contains(&updated.id) {
                updated.dismissed = true;
            }
            if let Some(existing) = st
                .pending_adobe_docs
                .iter_mut()
                .find(|d| d.id == updated.id)
            {
                if existing.dismissed {
                    updated.dismissed = true;
                }
                if existing.activated
                    && updated.matched_font_ids.is_empty()
                    && updated.missing_fonts.is_empty()
                {
                    updated.activated = true;
                }
                *existing = updated;
            } else {
                st.pending_adobe_docs.push(updated);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AdobeListener;
    use crate::server::state::FontRecord;

    fn make_font(
        id: usize,
        name: &str,
        family: &str,
        style: &str,
        ps: &str,
        weight: u16,
    ) -> FontRecord {
        FontRecord {
            id,
            name: name.to_string(),
            path: format!("/fonts/{}", name),
            category: "02 - English Fonts".to_string(),
            sub_category: None,
            family: Some(family.to_string()),
            format: "TTF".to_string(),
            size: 1024,
            is_arabic: false,
            is_latin: true,
            is_bilingual: false,
            is_variable: false,
            weight,
            source: "local".to_string(),
            is_active: false,
            is_favorite: false,
            display_name: Some(format!("{} {}", family, style)),
            style: Some(style.to_string()),
            post_script_name: Some(ps.to_string()),
            glyph_count: Some(250),
            has_tashkeel: false,
            has_extended_arabic: false,
            has_arabic_numerals: false,
            has_western_numerals: true,
            is_local: true,
        }
    }

    #[test]
    fn test_find_matching_library_font_enforces_strict_ps_parity_without_family_fallback() {
        let fonts = vec![
            make_font(1, "Poppins-Regular.ttf", "Poppins", "Regular", "Poppins-Regular", 400),
            make_font(2, "Cairo-Bold.ttf", "Cairo", "Bold", "Cairo-Bold", 700),
        ];

        // When postScriptName is supplied alongside family, a missing weight/italic must NOT
        // silently fall back to Poppins-Regular via family lookup.
        assert!(
            AdobeListener::find_matching_library_font(
                &fonts,
                Some("Poppins-BlackItalic"),
                Some("Poppins"),
            )
            .is_none()
        );

        // Exact PostScript match succeeds
        let matched_ps = AdobeListener::find_matching_library_font(
            &fonts,
            Some("Cairo-Bold"),
            Some("Cairo"),
        )
        .expect("Cairo-Bold must match");
        assert_eq!(matched_ps.id, 2);

        // Family-only query (no postScriptName) still resolves exact family match
        let matched_fam =
            AdobeListener::find_matching_library_font(&fonts, None, Some("Cairo"))
                .expect("Family-only Cairo query must match");
        assert_eq!(matched_fam.id, 2);
    }
}
