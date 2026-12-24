use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::RemoveFontResourceW;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_SZ,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, WM_FONTCHANGE};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchFontTarget {
    pub id: usize,
    pub path: String,
    pub display_name: String,
    pub raw_name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchInstallSpec {
    pub targets: Vec<BatchFontTarget>,
    /// `"system"` (C:\Windows\Fonts + HKLM) or `"user"` (%LOCALAPPDATA%\Microsoft\Windows\Fonts + HKCU)
    pub scope: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchUninstallSpec {
    pub targets: Vec<BatchFontTarget>,
    pub include_system: bool,
    pub include_user: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FailedFamilyEntry {
    pub family: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchJobProgress {
    pub job_id: String,
    pub kind: String,
    pub scope: String,
    pub status: String,
    pub phase: String,
    pub total: usize,
    pub processed: usize,
    pub succeeded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub scheduled_reboot: usize,
    pub percent: u8,
    pub fonts_per_sec: f64,
    pub eta_seconds: f64,
    pub elapsed_seconds: f64,
    pub current_font: String,
    pub elevated: bool,
    pub cancelled: bool,
    pub message: String,
    pub error: Option<String>,
    pub backup_id: Option<String>,
    pub started_at: u64,
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_index: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_total: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_ready_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloaded_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub already_installed_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_families: Option<Vec<FailedFamilyEntry>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchResultPayload {
    pub success: bool,
    pub elevated: bool,
    pub cancelled: bool,
    pub scope: String,
    pub total: usize,
    pub processed: usize,
    pub succeeded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub scheduled_reboot: usize,
    pub elapsed_seconds: f64,
    pub message: String,
    pub error: Option<String>,
    pub backup_id: Option<String>,
    #[serde(default)]
    pub succeeded_ids: Vec<usize>,
    #[serde(default)]
    pub removed_ids: Vec<usize>,
}

struct BatchJobRecord {
    owner_dir: Option<String>,
    progress: BatchJobProgress,
    cancel_flag: Arc<AtomicBool>,
    cancel_file: Option<PathBuf>,
}

static BATCH_JOBS: OnceLock<Mutex<HashMap<String, BatchJobRecord>>> = OnceLock::new();
static JOB_SEQ: AtomicUsize = AtomicUsize::new(1);

fn jobs_store() -> &'static Mutex<HashMap<String, BatchJobRecord>> {
    BATCH_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn create_batch_job(
    kind: &str,
    scope: &str,
    total: usize,
    initial_message: &str,
) -> (BatchJobProgress, Arc<AtomicBool>) {
    create_batch_job_for_owner(None, kind, scope, total, initial_message)
}

pub fn create_batch_job_for_owner(
    owner_dir: Option<String>,
    kind: &str,
    scope: &str,
    total: usize,
    initial_message: &str,
) -> (BatchJobProgress, Arc<AtomicBool>) {
    let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let now = now_unix_secs();
    let job_id = format!("batch-{}-{}-{}", kind, now, seq);
    let cancel_flag = Arc::new(AtomicBool::new(false));

    let progress = BatchJobProgress {
        job_id: job_id.clone(),
        kind: kind.to_string(),
        scope: scope.to_string(),
        status: "running".to_string(),
        phase: "scanning".to_string(),
        total,
        processed: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        scheduled_reboot: 0,
        percent: 0,
        fonts_per_sec: 0.0,
        eta_seconds: 0.0,
        elapsed_seconds: 0.0,
        current_font: String::new(),
        elevated: false,
        cancelled: false,
        message: initial_message.to_string(),
        error: None,
        backup_id: None,
        started_at: now,
        updated_at: now,
        step_index: None,
        step_total: None,
        local_ready_count: None,
        downloaded_count: None,
        already_installed_count: None,
        failed_families: None,
    };

    {
        let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            job_id,
            BatchJobRecord {
                owner_dir,
                progress: progress.clone(),
                cancel_flag: Arc::clone(&cancel_flag),
                cancel_file: None,
            },
        );
    }

    (progress, cancel_flag)
}

pub fn update_batch_job<F>(job_id: &str, f: F)
where
    F: FnOnce(&mut BatchJobProgress),
{
    let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(rec) = map.get_mut(job_id) {
        f(&mut rec.progress);
        rec.progress.updated_at = now_unix_secs();
    }
}

pub fn attach_job_cancel_file(job_id: &str, cancel_file: PathBuf) {
    let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(rec) = map.get_mut(job_id) {
        if rec.cancel_flag.load(Ordering::SeqCst) {
            let _ = fs::write(&cancel_file, b"cancel");
        }
        rec.cancel_file = Some(cancel_file);
    }
}

pub fn get_batch_job(job_id: &str) -> Option<BatchJobProgress> {
    let map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    map.get(job_id).map(|r| r.progress.clone())
}

pub fn list_batch_jobs() -> Vec<BatchJobProgress> {
    let map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    let mut list: Vec<BatchJobProgress> = map.values().map(|r| r.progress.clone()).collect();
    list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    list
}

pub fn list_batch_jobs_for_owner(owner_dir: &str) -> Vec<BatchJobProgress> {
    let map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    let mut list: Vec<BatchJobProgress> = map
        .values()
        .filter(|r| match r.owner_dir.as_deref() {
            Some(owner) => owner.eq_ignore_ascii_case(owner_dir),
            None => true,
        })
        .map(|r| r.progress.clone())
        .collect();
    list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    list
}

pub fn cancel_batch_job(job_id: &str) -> Option<BatchJobProgress> {
    let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(rec) = map.get_mut(job_id) {
        rec.cancel_flag.store(true, Ordering::SeqCst);
        if let Some(ref cf) = rec.cancel_file {
            let _ = fs::write(cf, b"cancel");
        }
        if matches!(rec.progress.status.as_str(), "running" | "queued") {
            rec.progress.cancelled = true;
            rec.progress.phase = "cancelling".to_string();
            rec.progress.message = "Cancelling operation...".to_string();
            rec.progress.updated_at = now_unix_secs();
        }
        Some(rec.progress.clone())
    } else {
        None
    }
}

pub fn clear_finished_batch_jobs() -> usize {
    let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    let before = map.len();
    map.retain(|_, rec| matches!(rec.progress.status.as_str(), "running" | "queued"));
    before.saturating_sub(map.len())
}

pub fn clear_finished_batch_jobs_for_owner(owner_dir: &str) -> usize {
    let mut map = jobs_store().lock().unwrap_or_else(|e| e.into_inner());
    let before = map.len();
    map.retain(|_, rec| {
        let belongs = match rec.owner_dir.as_deref() {
            Some(owner) => owner.eq_ignore_ascii_case(owner_dir),
            None => true,
        };
        if !belongs {
            return true;
        }
        matches!(rec.progress.status.as_str(), "running" | "queued")
    });
    before.saturating_sub(map.len())
}

/// Writes progress JSON atomically to a file so a parent process polling an elevated worker
/// always observes valid JSON.
pub fn write_progress_file(path: &Path, progress: &BatchJobProgress) {
    if let Ok(json) = serde_json::to_string(progress) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, path).is_err() {
                let _ = fs::write(path, &json);
                let _ = fs::remove_file(&tmp);
            }
        } else {
            let _ = fs::write(path, &json);
        }
    }
}

pub fn read_progress_file(path: &Path) -> Option<BatchJobProgress> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<BatchJobProgress>(&text).ok()
}

pub fn is_valid_font_header(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "fon") {
        return false;
    }
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 4];
    if f.read(&mut header).unwrap_or(0) < 4 {
        return false;
    }
    header == [0x00, 0x01, 0x00, 0x00]
        || &header == b"OTTO"
        || &header == b"ttcf"
        || &header == b"true"
        || ext == "fon"
}

#[cfg(windows)]
fn compute_progress_metrics(
    processed: usize,
    total: usize,
    started: Instant,
) -> (u8, f64, f64, f64) {
    let elapsed = started.elapsed().as_secs_f64();
    let pct = if total == 0 {
        100
    } else {
        ((processed.min(total) as f64 / total as f64) * 100.0).round() as u8
    };
    let speed = if elapsed > 0.05 && processed > 0 {
        (processed as f64 / elapsed * 10.0).round() / 10.0
    } else {
        0.0
    };
    let eta = if speed > 0.1 && total > processed {
        (((total - processed) as f64 / speed) * 10.0).round() / 10.0
    } else {
        0.0
    };
    (pct.min(100), speed, eta, (elapsed * 100.0).round() / 100.0)
}

#[cfg(windows)]
fn broadcast_font_change_once() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_FONTCHANGE, WPARAM(0), LPARAM(0));
    }
}

#[cfg(windows)]
fn get_windows_system_fonts_dir() -> PathBuf {
    let win_dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    PathBuf::from(win_dir).join("Fonts")
}

#[cfg(windows)]
fn get_windows_user_fonts_dir() -> PathBuf {
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        std::env::var("USERPROFILE")
            .map(|p| format!("{}\\AppData\\Local", p))
            .unwrap_or_else(|_| "C:\\".to_string())
    });
    PathBuf::from(local_app_data)
        .join("Microsoft")
        .join("Windows")
        .join("Fonts")
}

#[cfg(windows)]
fn get_adobe_fonts_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(|a| PathBuf::from(a).join("Adobe").join("Fonts"))
}

#[cfg(windows)]
fn collect_registry_filenames(root_key: HKEY) -> HashSet<String> {
    let mut set = HashSet::new();
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0"
        .encode_utf16()
        .collect();
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root_key, PCWSTR(subkey.as_ptr()), None, KEY_READ, &mut hkey).is_ok() {
            let mut index = 0u32;
            let mut name_buf = vec![0u16; 512];
            let mut data_buf = vec![0u8; 1024];
            loop {
                let mut name_len = name_buf.len() as u32;
                let mut data_len = data_buf.len() as u32;
                let mut val_type = 0u32;
                let res = RegEnumValueW(
                    hkey,
                    index,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                );
                if res.is_err() {
                    break;
                }
                let data_u16 = std::slice::from_raw_parts(
                    data_buf.as_ptr() as *const u16,
                    (data_len / 2) as usize,
                );
                let val = String::from_utf16_lossy(data_u16)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string();
                if let Some(fname) = Path::new(&val).file_name().and_then(|f| f.to_str()) {
                    set.insert(fname.to_ascii_lowercase());
                }
                index += 1;
            }
            let _ = RegCloseKey(hkey);
        }
    }
    set
}

#[cfg(windows)]
fn find_matching_registry_value_names(
    root_key: HKEY,
    target_filenames_lower: &HashSet<String>,
) -> Vec<String> {
    let mut matched = Vec::new();
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0"
        .encode_utf16()
        .collect();
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root_key, PCWSTR(subkey.as_ptr()), None, KEY_READ, &mut hkey).is_ok() {
            let mut index = 0u32;
            let mut name_buf = vec![0u16; 512];
            let mut data_buf = vec![0u8; 1024];
            loop {
                let mut name_len = name_buf.len() as u32;
                let mut data_len = data_buf.len() as u32;
                let mut val_type = 0u32;
                let res = RegEnumValueW(
                    hkey,
                    index,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                );
                if res.is_err() {
                    break;
                }
                let val_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let data_u16 = std::slice::from_raw_parts(
                    data_buf.as_ptr() as *const u16,
                    (data_len / 2) as usize,
                );
                let val_data = String::from_utf16_lossy(data_u16)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string();

                if let Some(fname) = Path::new(&val_data).file_name().and_then(|f| f.to_str()) {
                    let fname_low = fname.to_ascii_lowercase();
                    if target_filenames_lower.contains(&fname_low)
                        && !super::protected::is_protected_system_font(
                            &val_name, &val_name, &val_data,
                        )
                    {
                        matched.push(val_name);
                    }
                }
                index += 1;
            }
            let _ = RegCloseKey(hkey);
        }
    }
    matched
}

/// Checks whether uninstalling the given targets touches `C:\Windows\Fonts` or `HKLM`,
/// so Fontivo only requests UAC elevation when system-level fonts/keys actually need removal.
pub fn batch_uninstall_needs_elevation(spec: &BatchUninstallSpec) -> bool {
    #[cfg(windows)]
    {
        if !spec.include_system || super::elevation::is_running_as_admin() {
            return false;
        }
        let target_filenames: HashSet<String> = spec
            .targets
            .iter()
            .filter_map(|t| {
                let fname = Path::new(&t.path)
                    .file_name()
                    .and_then(|f| f.to_str())?
                    .to_ascii_lowercase();
                if super::protected::is_protected_system_font(&t.display_name, &t.raw_name, &t.path)
                    || super::protected::is_protected_system_font(&fname, &fname, &fname)
                {
                    None
                } else {
                    Some(fname)
                }
            })
            .collect();

        if target_filenames.is_empty() {
            return false;
        }

        let win_fonts_dir = get_windows_system_fonts_dir();
        if let Ok(entries) = fs::read_dir(&win_fonts_dir) {
            for entry in entries.flatten() {
                if let Some(fname) = entry.file_name().to_str() {
                    if target_filenames.contains(&fname.to_ascii_lowercase()) {
                        return true;
                    }
                }
            }
        }

        let hklm_matches =
            find_matching_registry_value_names(HKEY_LOCAL_MACHINE, &target_filenames);
        !hklm_matches.is_empty()
    }
    #[cfg(not(windows))]
    {
        let _ = spec;
        false
    }
}

/// Multi-threaded Turbo Permanent Installer:
/// - Pre-scans existing files & registry entries with HashSet to skip already-installed fonts in ms
/// - Parallel file copy across all CPU cores with zero mutex contention
/// - Single-open batch Registry write (`HKLM` for system scope, `HKCU` for user scope)
/// - Single `WM_FONTCHANGE` broadcast at completion
pub fn run_turbo_install_worker<F>(
    spec: &BatchInstallSpec,
    cancel_flag: &AtomicBool,
    cancel_file: Option<&Path>,
    mut on_progress: F,
) -> BatchResultPayload
where
    F: FnMut(&BatchJobProgress) + Send,
{
    let started = Instant::now();
    let started_ts = now_unix_secs();
    let scope = if spec.scope.eq_ignore_ascii_case("user") {
        "user"
    } else {
        "system"
    };

    let mut prog = BatchJobProgress {
        job_id: String::new(),
        kind: "install_all_system".to_string(),
        scope: scope.to_string(),
        status: "running".to_string(),
        phase: "scanning".to_string(),
        total: spec.targets.len(),
        processed: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        scheduled_reboot: 0,
        percent: 0,
        fonts_per_sec: 0.0,
        eta_seconds: 0.0,
        elapsed_seconds: 0.0,
        current_font: String::new(),
        elevated: super::elevation::is_running_as_admin(),
        cancelled: false,
        message: "Scanning existing installed fonts...".to_string(),
        error: None,
        backup_id: None,
        started_at: started_ts,
        updated_at: started_ts,
        step_index: None,
        step_total: None,
        local_ready_count: None,
        downloaded_count: None,
        already_installed_count: None,
        failed_families: None,
    };
    on_progress(&prog);

    let is_cancelled = || -> bool {
        cancel_flag.load(Ordering::SeqCst) || cancel_file.map(|p| p.exists()).unwrap_or(false)
    };

    #[cfg(windows)]
    {
        let (dest_dir, target_hive, is_system_scope) = if scope == "system" {
            (get_windows_system_fonts_dir(), HKEY_LOCAL_MACHINE, true)
        } else {
            (get_windows_user_fonts_dir(), HKEY_CURRENT_USER, false)
        };

        if let Err(e) = fs::create_dir_all(&dest_dir) {
            let err_msg = format!(
                "Failed to access target fonts directory '{}': {}",
                dest_dir.display(),
                e
            );
            prog.status = "failed".to_string();
            prog.phase = "failed".to_string();
            prog.error = Some(err_msg.clone());
            prog.message = err_msg.clone();
            on_progress(&prog);
            return BatchResultPayload {
                success: false,
                elevated: prog.elevated,
                cancelled: false,
                scope: scope.to_string(),
                total: spec.targets.len(),
                processed: 0,
                succeeded: 0,
                skipped: 0,
                failed: spec.targets.len(),
                scheduled_reboot: 0,
                elapsed_seconds: started.elapsed().as_secs_f64(),
                message: err_msg.clone(),
                error: Some(err_msg),
                backup_id: None,
                succeeded_ids: Vec::new(),
                removed_ids: Vec::new(),
            };
        }

        // 1. Pre-scan existing files & registry entries into HashSets
        let mut disk_existing: HashSet<String> = HashSet::new();
        if let Ok(entries) = fs::read_dir(&dest_dir) {
            for entry in entries.flatten() {
                if let Some(fname) = entry.file_name().to_str() {
                    disk_existing.insert(fname.to_ascii_lowercase());
                }
            }
        }
        let reg_existing = collect_registry_filenames(target_hive);

        let mut work_items: Vec<&BatchFontTarget> = Vec::with_capacity(spec.targets.len());
        let mut seen_batch_files: HashSet<String> = HashSet::with_capacity(spec.targets.len());
        let mut skipped_count = 0usize;
        let mut failed_pre = 0usize;
        let mut already_ok_ids: Vec<usize> = Vec::new();

        for target in &spec.targets {
            let src_path = Path::new(&target.path);
            let Some(fname) = src_path.file_name().and_then(|f| f.to_str()) else {
                failed_pre += 1;
                continue;
            };
            let fname_low = fname.to_ascii_lowercase();

            if super::protected::is_protected_system_font(
                &target.display_name,
                &target.raw_name,
                &target.path,
            ) || super::protected::is_protected_system_font(&fname_low, &fname_low, &fname_low)
            {
                skipped_count += 1;
                continue;
            }

            if !seen_batch_files.insert(fname_low.clone()) {
                skipped_count += 1;
                continue;
            }

            if disk_existing.contains(&fname_low) && reg_existing.contains(&fname_low) {
                skipped_count += 1;
                already_ok_ids.push(target.id);
                continue;
            }

            if !src_path.is_file() {
                failed_pre += 1;
                continue;
            }

            work_items.push(target);
        }

        let total_all = spec.targets.len();
        let initial_done = skipped_count + failed_pre;
        prog.total = total_all;
        prog.processed = initial_done;
        prog.skipped = skipped_count;
        prog.failed = failed_pre;
        prog.phase = "processing".to_string();
        prog.message = format!(
            "Installing {} new fonts ({} already installed)...",
            work_items.len(),
            skipped_count
        );
        let (pct, speed, eta, elapsed) = compute_progress_metrics(initial_done, total_all, started);
        prog.percent = pct;
        prog.fonts_per_sec = speed;
        prog.eta_seconds = eta;
        prog.elapsed_seconds = elapsed;
        on_progress(&prog);

        // 2. Parallel multi-core copy with atomic work-stealing & thread-local collectors
        let cursor = AtomicUsize::new(0);
        let copied_ok = AtomicUsize::new(0);
        let copied_fail = AtomicUsize::new(0);
        let processed_work = AtomicUsize::new(0);
        let current_file_shared = Mutex::new(String::new());
        let stopped_by_cancel = AtomicBool::new(false);

        let num_workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 16)
            .min(work_items.len().max(1));

        // Thread-local collected results: (reg_name_base, reg_data, ext_upper, file_stem, font_id)
        type CollectedFontEntry = (String, String, String, String, usize);
        let collected_batches: Mutex<Vec<Vec<CollectedFontEntry>>> =
            Mutex::new(Vec::with_capacity(num_workers));

        let progress_gate = Mutex::new((Instant::now(), on_progress));

        std::thread::scope(|scope_handle| {
            for _ in 0..num_workers {
                let work_ref = &work_items;
                let dest_ref = &dest_dir;
                let cursor_ref = &cursor;
                let ok_ref = &copied_ok;
                let fail_ref = &copied_fail;
                let proc_ref = &processed_work;
                let cur_file_ref = &current_file_shared;
                let cancel_ref = &stopped_by_cancel;
                let collected_ref = &collected_batches;
                let gate_ref = &progress_gate;
                let prog_template = prog.clone();

                scope_handle.spawn(move || {
                    let mut local_entries: Vec<CollectedFontEntry> = Vec::new();

                    loop {
                        if cancel_flag.load(Ordering::Relaxed)
                            || cancel_file.map(|p| p.exists()).unwrap_or(false)
                        {
                            cancel_ref.store(true, Ordering::SeqCst);
                            break;
                        }

                        let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                        if idx >= work_ref.len() {
                            break;
                        }

                        let item = work_ref[idx];
                        let src_path = Path::new(&item.path);
                        let fname = src_path
                            .file_name()
                            .and_then(|f| f.to_str())
                            .unwrap_or(&item.raw_name);
                        let dest_file = dest_ref.join(fname);

                        let copy_succeeded = if !is_valid_font_header(src_path) {
                            false
                        } else if dest_file.exists()
                            && fs::metadata(&dest_file).ok().map(|m| m.len())
                                == fs::metadata(src_path).ok().map(|m| m.len())
                        {
                            true
                        } else {
                            let mut ok = false;
                            for attempt in 0..3 {
                                if fs::copy(src_path, &dest_file).is_ok() {
                                    ok = true;
                                    break;
                                }
                                if dest_file.exists() {
                                    if let Ok(meta) = fs::metadata(&dest_file) {
                                        let mut perms = meta.permissions();
                                        if perms.readonly() {
                                            #[allow(clippy::permissions_set_readonly_false)]
                                            perms.set_readonly(false);
                                            let _ = fs::set_permissions(&dest_file, perms);
                                        }
                                    }
                                }
                                if attempt < 2 {
                                    std::thread::sleep(std::time::Duration::from_millis(2));
                                }
                            }
                            ok
                        };

                        if copy_succeeded {
                            let ext_upper = src_path
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("TTF")
                                .to_ascii_uppercase();
                            let file_stem = src_path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or(fname)
                                .to_string();
                            let base_name = if !item.display_name.trim().is_empty() {
                                item.display_name.trim().to_string()
                            } else {
                                file_stem.clone()
                            };
                            let reg_data = if is_system_scope {
                                fname.to_string()
                            } else {
                                dest_file.to_string_lossy().to_string()
                            };
                            local_entries
                                .push((base_name, reg_data, ext_upper, file_stem, item.id));
                            ok_ref.fetch_add(1, Ordering::Relaxed);
                        } else {
                            fail_ref.fetch_add(1, Ordering::Relaxed);
                        }

                        let done_now = proc_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        if (done_now & 31) == 0 || done_now == work_ref.len() {
                            if let Ok(mut cf) = cur_file_ref.try_lock() {
                                *cf = fname.to_string();
                            }
                            if let Ok(mut guard) = gate_ref.try_lock() {
                                if guard.0.elapsed().as_millis() >= 100
                                    || done_now == work_ref.len()
                                {
                                    guard.0 = Instant::now();
                                    let total_done = initial_done + done_now;
                                    let succ = ok_ref.load(Ordering::Relaxed);
                                    let fl = failed_pre + fail_ref.load(Ordering::Relaxed);
                                    let (pct, speed, eta, elapsed) =
                                        compute_progress_metrics(total_done, total_all, started);
                                    let mut snap = prog_template.clone();
                                    snap.processed = total_done;
                                    snap.succeeded = succ;
                                    snap.skipped = skipped_count;
                                    snap.failed = fl;
                                    snap.percent = pct.min(96);
                                    snap.fonts_per_sec = speed;
                                    snap.eta_seconds = eta;
                                    snap.elapsed_seconds = elapsed;
                                    snap.current_font = fname.to_string();
                                    snap.updated_at = now_unix_secs();
                                    (guard.1)(&snap);
                                }
                            }
                        }
                    }

                    let mut all = collected_ref.lock().unwrap_or_else(|e| e.into_inner());
                    all.push(local_entries);
                });
            }
        });

        let mut on_progress = progress_gate
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .1;

        let was_cancelled = stopped_by_cancel.load(Ordering::SeqCst) || is_cancelled();
        let all_batches = collected_batches
            .into_inner()
            .unwrap_or_else(|e| e.into_inner());
        let mut flat_entries: Vec<(String, String, String, String, usize)> = Vec::new();
        for batch in all_batches {
            flat_entries.extend(batch);
        }

        // 3. Single-open batch Registry write for all successfully copied files
        let mut reg_written_ids: Vec<usize> = already_ok_ids;
        let mut reg_failures = 0usize;

        if !flat_entries.is_empty() {
            prog.phase = "registering".to_string();
            prog.percent = 97;
            prog.processed = initial_done + processed_work.load(Ordering::Relaxed);
            prog.succeeded = copied_ok.load(Ordering::Relaxed);
            prog.failed = failed_pre + copied_fail.load(Ordering::Relaxed);
            prog.message = format!(
                "Registering {} fonts in Windows Registry...",
                flat_entries.len()
            );
            prog.updated_at = now_unix_secs();
            on_progress(&prog);

            let subkey: Vec<u16> = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0"
                .encode_utf16()
                .collect();
            let mut hkey = HKEY::default();
            unsafe {
                if RegCreateKeyW(target_hive, PCWSTR(subkey.as_ptr()), &mut hkey).is_ok() {
                    let mut used_reg_names: HashSet<String> =
                        HashSet::with_capacity(flat_entries.len());
                    for (base_name, reg_data, ext_upper, file_stem, font_id) in &flat_entries {
                        let suffix = if ext_upper == "OTF" {
                            "(OpenType)"
                        } else {
                            "(TrueType)"
                        };
                        let mut candidate = if base_name
                            .to_ascii_lowercase()
                            .ends_with(&suffix.to_ascii_lowercase())
                        {
                            base_name.clone()
                        } else {
                            format!("{} {}", base_name, suffix)
                        };
                        if !used_reg_names.insert(candidate.to_ascii_lowercase()) {
                            candidate = format!("{} [{}] {}", base_name, file_stem, suffix);
                            used_reg_names.insert(candidate.to_ascii_lowercase());
                        }

                        let val_name_w: Vec<u16> =
                            format!("{}\0", candidate).encode_utf16().collect();
                        let val_data_w: Vec<u16> =
                            format!("{}\0", reg_data).encode_utf16().collect();

                        let res = RegSetValueExW(
                            hkey,
                            PCWSTR(val_name_w.as_ptr()),
                            None,
                            REG_SZ,
                            Some(std::slice::from_raw_parts(
                                val_data_w.as_ptr() as *const u8,
                                val_data_w.len() * 2,
                            )),
                        );
                        if res.is_ok() {
                            reg_written_ids.push(*font_id);
                        } else {
                            reg_failures += 1;
                        }
                    }
                    let _ = RegCloseKey(hkey);
                } else {
                    reg_failures = flat_entries.len();
                }
            }
        }

        // 4. Single WM_FONTCHANGE broadcast
        if !flat_entries.is_empty() {
            prog.phase = "broadcasting".to_string();
            prog.percent = 99;
            prog.message = "Notifying Windows and design apps...".to_string();
            prog.updated_at = now_unix_secs();
            on_progress(&prog);
            broadcast_font_change_once();
        }

        let succeeded_final = flat_entries.len().saturating_sub(reg_failures);
        let failed_final = failed_pre + copied_fail.load(Ordering::Relaxed) + reg_failures;
        let processed_final = initial_done + processed_work.load(Ordering::Relaxed);
        let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;

        let final_msg = if was_cancelled {
            format!(
                "Cancelled after installing {} fonts ({} already installed) in {:.1}s",
                succeeded_final, skipped_count, elapsed_final
            )
        } else if succeeded_final == 0 && skipped_count > 0 && failed_final == 0 {
            format!(
                "All {} fonts are already installed in Windows ({}).",
                skipped_count,
                if is_system_scope {
                    "C:\\Windows\\Fonts"
                } else {
                    "User Fonts"
                }
            )
        } else {
            format!(
                "Installed {} fonts permanently into {} ({} already installed, {} failed) in {:.1}s",
                succeeded_final,
                if is_system_scope {
                    "C:\\Windows\\Fonts (System)"
                } else {
                    "User Fonts (AppData)"
                },
                skipped_count,
                failed_final,
                elapsed_final
            )
        };

        prog.status = if was_cancelled {
            "cancelled".to_string()
        } else if succeeded_final == 0 && skipped_count == 0 && failed_final > 0 {
            "failed".to_string()
        } else {
            "completed".to_string()
        };
        prog.phase = if was_cancelled {
            "cancelled".to_string()
        } else {
            "done".to_string()
        };
        prog.processed = processed_final;
        prog.succeeded = succeeded_final;
        prog.skipped = skipped_count;
        prog.failed = failed_final;
        prog.percent = if was_cancelled { prog.percent } else { 100 };
        prog.eta_seconds = 0.0;
        prog.elapsed_seconds = elapsed_final;
        prog.cancelled = was_cancelled;
        prog.message = final_msg.clone();
        prog.updated_at = now_unix_secs();
        on_progress(&prog);

        BatchResultPayload {
            success: !(was_cancelled
                || (succeeded_final == 0 && skipped_count == 0 && failed_final > 0)),
            elevated: prog.elevated,
            cancelled: was_cancelled,
            scope: scope.to_string(),
            total: total_all,
            processed: processed_final,
            succeeded: succeeded_final,
            skipped: skipped_count,
            failed: failed_final,
            scheduled_reboot: 0,
            elapsed_seconds: elapsed_final,
            message: final_msg,
            error: None,
            backup_id: None,
            succeeded_ids: reg_written_ids,
            removed_ids: Vec::new(),
        }
    }

    #[cfg(not(windows))]
    {
        let _ = is_cancelled();
        let dest_dir = match crate::engine::lifecycle::get_user_fonts_dir() {
            Ok(d) => d,
            Err(e) => {
                let err = e.to_string();
                return BatchResultPayload {
                    success: false,
                    elevated: false,
                    cancelled: false,
                    scope: scope.to_string(),
                    total: spec.targets.len(),
                    processed: 0,
                    succeeded: 0,
                    skipped: 0,
                    failed: spec.targets.len(),
                    scheduled_reboot: 0,
                    elapsed_seconds: started.elapsed().as_secs_f64(),
                    message: err.clone(),
                    error: Some(err),
                    backup_id: None,
                    succeeded_ids: Vec::new(),
                    removed_ids: Vec::new(),
                };
            }
        };
        let _ = fs::create_dir_all(&dest_dir);
        let mut succeeded = 0usize;
        let mut skipped = 0usize;
        let mut failed = 0usize;
        let mut ok_ids = Vec::new();
        for target in &spec.targets {
            if cancel_flag.load(Ordering::Relaxed) {
                break;
            }
            let src = Path::new(&target.path);
            let Some(fname) = src.file_name() else {
                failed += 1;
                continue;
            };
            let dest = dest_dir.join(fname);
            if dest.exists() {
                skipped += 1;
                ok_ids.push(target.id);
                continue;
            }
            if is_valid_font_header(src) && fs::copy(src, &dest).is_ok() {
                succeeded += 1;
                ok_ids.push(target.id);
            } else {
                failed += 1;
            }
        }
        let elapsed = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
        let msg = format!(
            "Installed {} fonts ({} already installed, {} failed) in {:.1}s",
            succeeded, skipped, failed, elapsed
        );
        prog.status = "completed".to_string();
        prog.phase = "done".to_string();
        prog.percent = 100;
        prog.processed = succeeded + skipped + failed;
        prog.succeeded = succeeded;
        prog.skipped = skipped;
        prog.failed = failed;
        prog.elapsed_seconds = elapsed;
        prog.message = msg.clone();
        on_progress(&prog);

        BatchResultPayload {
            success: true,
            elevated: false,
            cancelled: false,
            scope: scope.to_string(),
            total: spec.targets.len(),
            processed: succeeded + skipped + failed,
            succeeded,
            skipped,
            failed,
            scheduled_reboot: 0,
            elapsed_seconds: elapsed,
            message: msg,
            error: None,
            backup_id: None,
            succeeded_ids: ok_ids,
            removed_ids: Vec::new(),
        }
    }
}

/// Multi-threaded Turbo Catalog Uninstaller:
/// - Matches installed fonts by filename across BOTH `C:\Windows\Fonts` (`HKLM`) AND
///   `%LOCALAPPDATA%\Microsoft\Windows\Fonts` (`HKCU`) plus `%APPDATA%\Adobe\Fonts`
/// - Strictly protects all Windows core system fonts
/// - Stops FontCache briefly when elevated, unloads GDI, deletes in parallel across CPU cores,
///   queues locked files for Windows reboot deletion (`MoveFileExW`), batch-cleans Registry once,
///   restarts FontCache, and broadcasts `WM_FONTCHANGE` once.
pub fn run_turbo_uninstall_worker<F>(
    spec: &BatchUninstallSpec,
    cancel_flag: &AtomicBool,
    cancel_file: Option<&Path>,
    mut on_progress: F,
) -> BatchResultPayload
where
    F: FnMut(&BatchJobProgress) + Send,
{
    let started = Instant::now();
    let started_ts = now_unix_secs();
    let is_admin = super::elevation::is_running_as_admin();

    let scope = match (spec.include_system, spec.include_user) {
        (true, true) => "both",
        (true, false) => "system",
        _ => "user",
    };

    let mut prog = BatchJobProgress {
        job_id: String::new(),
        kind: "uninstall_all_catalog".to_string(),
        scope: scope.to_string(),
        status: "running".to_string(),
        phase: "scanning".to_string(),
        total: spec.targets.len(),
        processed: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        scheduled_reboot: 0,
        percent: 0,
        fonts_per_sec: 0.0,
        eta_seconds: 0.0,
        elapsed_seconds: 0.0,
        current_font: String::new(),
        elevated: is_admin,
        cancelled: false,
        message: "Scanning Windows System & User Fonts for matching catalog fonts...".to_string(),
        error: None,
        backup_id: None,
        started_at: started_ts,
        updated_at: started_ts,
        step_index: None,
        step_total: None,
        local_ready_count: None,
        downloaded_count: None,
        already_installed_count: None,
        failed_families: None,
    };
    on_progress(&prog);

    let is_cancelled = || -> bool {
        cancel_flag.load(Ordering::SeqCst) || cancel_file.map(|p| p.exists()).unwrap_or(false)
    };

    // Map lowercased filename -> list of Fontivo target IDs
    let mut target_filenames: HashSet<String> = HashSet::with_capacity(spec.targets.len());
    let mut all_target_ids: Vec<usize> = Vec::with_capacity(spec.targets.len());
    for t in &spec.targets {
        all_target_ids.push(t.id);
        if let Some(fname) = Path::new(&t.path).file_name().and_then(|f| f.to_str()) {
            let fname_low = fname.to_ascii_lowercase();
            if !super::protected::is_protected_system_font(&t.display_name, &t.raw_name, &t.path)
                && !super::protected::is_protected_system_font(&fname_low, &fname_low, &fname_low)
            {
                target_filenames.insert(fname_low);
            }
        }
    }

    #[cfg(windows)]
    {
        let win_fonts_dir = get_windows_system_fonts_dir();
        let user_fonts_dir = get_windows_user_fonts_dir();
        let adobe_fonts_dir = get_adobe_fonts_dir();

        // Collect all files on disk to remove: (path, is_system_dir)
        let mut files_to_remove: Vec<(PathBuf, bool)> = Vec::new();
        let mut seen_remove_paths: HashSet<String> = HashSet::new();

        if spec.include_user && user_fonts_dir.exists() {
            if let Ok(entries) = fs::read_dir(&user_fonts_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_file() {
                        continue;
                    }
                    if let Some(fname) = p.file_name().and_then(|f| f.to_str()) {
                        let low = fname.to_ascii_lowercase();
                        if target_filenames.contains(&low)
                            && !super::protected::is_protected_system_font(
                                &low,
                                &low,
                                &p.to_string_lossy(),
                            )
                            && seen_remove_paths.insert(p.to_string_lossy().to_ascii_lowercase())
                        {
                            files_to_remove.push((p, false));
                        }
                    }
                }
            }
        }

        if spec.include_system && is_admin && win_fonts_dir.exists() {
            if let Ok(entries) = fs::read_dir(&win_fonts_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_file() {
                        continue;
                    }
                    if let Some(fname) = p.file_name().and_then(|f| f.to_str()) {
                        let low = fname.to_ascii_lowercase();
                        if target_filenames.contains(&low)
                            && !super::protected::is_protected_system_font(
                                &low,
                                &low,
                                &p.to_string_lossy(),
                            )
                            && seen_remove_paths.insert(p.to_string_lossy().to_ascii_lowercase())
                        {
                            files_to_remove.push((p, true));
                        }
                    }
                }
            }
        }

        // Collect all matching Registry value names in HKCU and HKLM
        let hkcu_keys = if spec.include_user {
            find_matching_registry_value_names(HKEY_CURRENT_USER, &target_filenames)
        } else {
            Vec::new()
        };
        let hklm_keys = if spec.include_system && is_admin {
            find_matching_registry_value_names(HKEY_LOCAL_MACHINE, &target_filenames)
        } else {
            Vec::new()
        };

        // Also clean any matching hard-links in %APPDATA%\Adobe\Fonts
        if let Some(ref adobe_dir) = adobe_fonts_dir {
            if adobe_dir.exists() {
                if let Ok(entries) = fs::read_dir(adobe_dir) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if let Some(fname) = p.file_name().and_then(|f| f.to_str()) {
                            if target_filenames.contains(&fname.to_ascii_lowercase()) {
                                let _ = fs::remove_file(&p);
                            }
                        }
                    }
                }
            }
        }

        let total_files = files_to_remove.len();
        let total_reg_keys = hkcu_keys.len() + hklm_keys.len();

        if total_files == 0 && total_reg_keys == 0 {
            let elapsed = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
            let msg = format!(
                "No permanently installed Cloud Pack fonts were found in Windows System or User Fonts (checked {} pack fonts).",
                spec.targets.len()
            );
            prog.status = "completed".to_string();
            prog.phase = "done".to_string();
            prog.total = spec.targets.len();
            prog.processed = spec.targets.len();
            prog.skipped = spec.targets.len();
            prog.percent = 100;
            prog.elapsed_seconds = elapsed;
            prog.message = msg.clone();
            prog.updated_at = now_unix_secs();
            on_progress(&prog);

            return BatchResultPayload {
                success: true,
                elevated: is_admin,
                cancelled: false,
                scope: scope.to_string(),
                total: spec.targets.len(),
                processed: spec.targets.len(),
                succeeded: 0,
                skipped: spec.targets.len(),
                failed: 0,
                scheduled_reboot: 0,
                elapsed_seconds: elapsed,
                message: msg,
                error: None,
                backup_id: None,
                succeeded_ids: Vec::new(),
                removed_ids: all_target_ids,
            };
        }

        let has_system_files = files_to_remove.iter().any(|(_, is_sys)| *is_sys);
        let stopped_font_cache =
            is_admin && has_system_files && super::cache::stop_font_cache_service().is_ok();

        let total_work = total_files.max(total_reg_keys);
        prog.total = total_work;
        prog.phase = "processing".to_string();
        prog.message = format!(
            "Uninstalling {} installed font files and {} registry entries...",
            total_files, total_reg_keys
        );
        prog.updated_at = now_unix_secs();
        on_progress(&prog);

        // Parallel multi-threaded file removal
        let cursor = AtomicUsize::new(0);
        let removed_ok = AtomicUsize::new(0);
        let reboot_scheduled = AtomicUsize::new(0);
        let removed_fail = AtomicUsize::new(0);
        let processed_work = AtomicUsize::new(0);
        let stopped_by_cancel = AtomicBool::new(false);

        let num_workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 16)
            .min(total_files.max(1));

        let progress_gate = Mutex::new((Instant::now(), on_progress));

        if total_files > 0 {
            std::thread::scope(|scope_handle| {
                for _ in 0..num_workers {
                    let files_ref = &files_to_remove;
                    let cursor_ref = &cursor;
                    let ok_ref = &removed_ok;
                    let reb_ref = &reboot_scheduled;
                    let fail_ref = &removed_fail;
                    let proc_ref = &processed_work;
                    let cancel_ref = &stopped_by_cancel;
                    let gate_ref = &progress_gate;
                    let prog_template = prog.clone();

                    scope_handle.spawn(move || loop {
                        if cancel_flag.load(Ordering::Relaxed)
                            || cancel_file.map(|p| p.exists()).unwrap_or(false)
                        {
                            cancel_ref.store(true, Ordering::SeqCst);
                            break;
                        }

                        let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                        if idx >= files_ref.len() {
                            break;
                        }

                        let (ref file_path, _) = files_ref[idx];
                        let fname = file_path
                            .file_name()
                            .and_then(|f| f.to_str())
                            .unwrap_or("")
                            .to_string();

                        // Fast-path: delete directly first (~0.05ms on NTFS).
                        // Only invoke expensive GDI RemoveFontResourceW if locked (os error 32).
                        let mut deleted = false;
                        let mut last_err = String::new();
                        let mut wide_path_cache: Option<Vec<u16>> = None;

                        if !file_path.exists() {
                            deleted = true;
                        } else {
                            match fs::remove_file(file_path) {
                                Ok(()) => deleted = true,
                                Err(e) => {
                                    last_err = e.to_string();
                                    // Clear read-only attribute if set and retry
                                    if let Ok(meta) = fs::metadata(file_path) {
                                        let mut perms = meta.permissions();
                                        if perms.readonly() {
                                            #[allow(clippy::permissions_set_readonly_false)]
                                            perms.set_readonly(false);
                                            let _ = fs::set_permissions(file_path, perms);
                                        }
                                    }
                                    if e.raw_os_error() == Some(32) {
                                        let wp: Vec<u16> = file_path
                                            .to_string_lossy()
                                            .encode_utf16()
                                            .chain(std::iter::once(0))
                                            .collect();
                                        let unloaded = unsafe {
                                            RemoveFontResourceW(PCWSTR(wp.as_ptr())).as_bool()
                                        };
                                        wide_path_cache = Some(wp);
                                        if unloaded && fs::remove_file(file_path).is_ok() {
                                            deleted = true;
                                        }
                                    } else if fs::remove_file(file_path).is_ok() {
                                        deleted = true;
                                    }
                                }
                            }
                        }

                        if deleted {
                            ok_ref.fetch_add(1, Ordering::Relaxed);
                        } else if is_admin
                            && (last_err.contains("os error 32")
                                || last_err
                                    .to_ascii_lowercase()
                                    .contains("being used by another process"))
                        {
                            let wp = wide_path_cache.unwrap_or_else(|| {
                                file_path
                                    .to_string_lossy()
                                    .encode_utf16()
                                    .chain(std::iter::once(0))
                                    .collect()
                            });
                            let queued = unsafe {
                                MoveFileExW(
                                    PCWSTR(wp.as_ptr()),
                                    PCWSTR::null(),
                                    MOVEFILE_DELAY_UNTIL_REBOOT,
                                )
                                .is_ok()
                            };
                            if queued {
                                reb_ref.fetch_add(1, Ordering::Relaxed);
                            } else {
                                fail_ref.fetch_add(1, Ordering::Relaxed);
                            }
                        } else {
                            fail_ref.fetch_add(1, Ordering::Relaxed);
                        }

                        let done_now = proc_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        if (done_now & 31) == 0 || done_now == files_ref.len() {
                            if let Ok(mut guard) = gate_ref.try_lock() {
                                if guard.0.elapsed().as_millis() >= 100
                                    || done_now == files_ref.len()
                                {
                                    guard.0 = Instant::now();
                                    let succ = ok_ref.load(Ordering::Relaxed);
                                    let reb = reb_ref.load(Ordering::Relaxed);
                                    let fl = fail_ref.load(Ordering::Relaxed);
                                    let (pct, speed, eta, elapsed) =
                                        compute_progress_metrics(done_now, total_work, started);
                                    let mut snap = prog_template.clone();
                                    snap.processed = done_now;
                                    snap.succeeded = succ;
                                    snap.scheduled_reboot = reb;
                                    snap.failed = fl;
                                    snap.percent = pct.min(95);
                                    snap.fonts_per_sec = speed;
                                    snap.eta_seconds = eta;
                                    snap.elapsed_seconds = elapsed;
                                    snap.current_font = fname;
                                    snap.updated_at = now_unix_secs();
                                    (guard.1)(&snap);
                                }
                            }
                        }
                    });
                }
            });
        }

        let mut on_progress = progress_gate
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .1;
        let was_cancelled = stopped_by_cancel.load(Ordering::SeqCst) || is_cancelled();

        // Single-open batch Registry cleanup for HKCU and HKLM
        prog.phase = "registering".to_string();
        prog.percent = 96;
        prog.message = format!(
            "Cleaning {} Windows Registry font entries...",
            total_reg_keys
        );
        prog.updated_at = now_unix_secs();
        on_progress(&prog);

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0"
            .encode_utf16()
            .collect();
        let mut reg_deleted_count = 0usize;

        unsafe {
            if !hkcu_keys.is_empty() {
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey.as_ptr()),
                    None,
                    KEY_SET_VALUE,
                    &mut hkey,
                )
                .is_ok()
                {
                    for val_name in &hkcu_keys {
                        let w: Vec<u16> = format!("{}\0", val_name).encode_utf16().collect();
                        if RegDeleteValueW(hkey, PCWSTR(w.as_ptr())).is_ok() {
                            reg_deleted_count += 1;
                        }
                    }
                    let _ = RegCloseKey(hkey);
                }
            }

            if !hklm_keys.is_empty() && is_admin {
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(subkey.as_ptr()),
                    None,
                    KEY_SET_VALUE,
                    &mut hkey,
                )
                .is_ok()
                {
                    for val_name in &hklm_keys {
                        let w: Vec<u16> = format!("{}\0", val_name).encode_utf16().collect();
                        if RegDeleteValueW(hkey, PCWSTR(w.as_ptr())).is_ok() {
                            reg_deleted_count += 1;
                        }
                    }
                    let _ = RegCloseKey(hkey);
                }
            }
        }

        if stopped_font_cache {
            let _ = super::cache::start_font_cache_service();
        }

        prog.phase = "broadcasting".to_string();
        prog.percent = 99;
        prog.message = "Refreshing Windows font cache & open apps...".to_string();
        prog.updated_at = now_unix_secs();
        on_progress(&prog);
        broadcast_font_change_once();

        let files_removed = removed_ok.load(Ordering::Relaxed);
        let reb_count = reboot_scheduled.load(Ordering::Relaxed);
        let fail_count = removed_fail.load(Ordering::Relaxed);
        let effective_removed = files_removed.max(reg_deleted_count);
        let elapsed_final = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;

        let final_msg = if was_cancelled {
            format!(
                "Cancelled after uninstalling {} fonts ({} queued for reboot) in {:.1}s",
                effective_removed, reb_count, elapsed_final
            )
        } else if reb_count > 0 {
            format!(
                "Uninstalled {} catalog fonts from Windows ({} locked files queued for deletion on next reboot, {} failed) in {:.1}s",
                effective_removed, reb_count, fail_count, elapsed_final
            )
        } else {
            format!(
                "Uninstalled {} catalog fonts from Windows System & User Fonts ({} registry entries cleaned, {} failed) in {:.1}s",
                effective_removed, reg_deleted_count, fail_count, elapsed_final
            )
        };

        prog.status = if was_cancelled {
            "cancelled".to_string()
        } else {
            "completed".to_string()
        };
        prog.phase = if was_cancelled {
            "cancelled".to_string()
        } else {
            "done".to_string()
        };
        prog.processed = total_work;
        prog.succeeded = effective_removed;
        prog.scheduled_reboot = reb_count;
        prog.failed = fail_count;
        prog.percent = if was_cancelled { prog.percent } else { 100 };
        prog.eta_seconds = 0.0;
        prog.elapsed_seconds = elapsed_final;
        prog.cancelled = was_cancelled;
        prog.message = final_msg.clone();
        prog.updated_at = now_unix_secs();
        on_progress(&prog);

        BatchResultPayload {
            success: !was_cancelled,
            elevated: is_admin,
            cancelled: was_cancelled,
            scope: scope.to_string(),
            total: total_work,
            processed: processed_work
                .load(Ordering::Relaxed)
                .max(reg_deleted_count),
            succeeded: effective_removed,
            skipped: spec
                .targets
                .len()
                .saturating_sub(effective_removed + reb_count + fail_count),
            failed: fail_count,
            scheduled_reboot: reb_count,
            elapsed_seconds: elapsed_final,
            message: final_msg,
            error: None,
            backup_id: None,
            succeeded_ids: Vec::new(),
            removed_ids: all_target_ids,
        }
    }

    #[cfg(not(windows))]
    {
        let _ = is_cancelled();
        let mut removed = 0usize;
        if let Ok(user_dir) = crate::engine::lifecycle::get_user_fonts_dir() {
            if let Ok(entries) = fs::read_dir(&user_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if let Some(fname) = p.file_name().and_then(|f| f.to_str()) {
                        if target_filenames.contains(&fname.to_ascii_lowercase())
                            && fs::remove_file(&p).is_ok()
                        {
                            removed += 1;
                        }
                    }
                }
            }
        }
        let elapsed = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
        let msg = format!("Uninstalled {} catalog fonts in {:.1}s", removed, elapsed);
        prog.status = "completed".to_string();
        prog.phase = "done".to_string();
        prog.percent = 100;
        prog.succeeded = removed;
        prog.processed = spec.targets.len();
        prog.elapsed_seconds = elapsed;
        prog.message = msg.clone();
        on_progress(&prog);

        BatchResultPayload {
            success: true,
            elevated: false,
            cancelled: false,
            scope: scope.to_string(),
            total: spec.targets.len(),
            processed: spec.targets.len(),
            succeeded: removed,
            skipped: spec.targets.len().saturating_sub(removed),
            failed: 0,
            scheduled_reboot: 0,
            elapsed_seconds: elapsed,
            message: msg,
            error: None,
            backup_id: None,
            succeeded_ids: Vec::new(),
            removed_ids: all_target_ids,
        }
    }
}
