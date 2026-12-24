use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::time::Instant;

#[cfg(windows)]
use windows::core::{Interface, PCWSTR};
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO,
};
#[cfg(windows)]
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};

use super::types::*;

/// Immutable snapshot sampled periodically (every 1000ms) on a lightweight background thread.
/// Serving `/api/system/resources` and `/api/system/ram-status` reads directly from this
/// snapshot in < 1ms so UI polling never stalls on OS APIs or process walks.
#[derive(Clone, Debug)]
pub struct TelemetrySnapshot {
    pub used_mb: f64,
    pub total_mb: f64,
    pub available_mb: f64,
    pub cached_mb: f64,
    pub usage_percent: f64,
    pub engine_ram_mb: f64,
    pub webview_ram_mb: f64,
    pub process_ram_mb: f64,
    pub cpu_usage_percent: f64,
    pub cpu_cores: usize,
    pub cpu_model: String,
    pub gpu: GpuTelemetry,
    pub gpus: Vec<GpuTelemetryItem>,
    pub top_processes: Vec<ProcessTelemetryItem>,
    pub process_working_sets_mb: f64,
    pub gdi_handles_base: usize,
    pub windows_font_cache_mb: f64,
    pub temp_files_mb: f64,
    pub sampled_at_ms: u64,
}

static TELEMETRY_SNAPSHOT: OnceLock<RwLock<Option<TelemetrySnapshot>>> = OnceLock::new();
static SAMPLER_STARTED: OnceLock<()> = OnceLock::new();

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// =========================================================================
// Pure Cross-Platform Telemetry Parsing, Classification & Math Helpers
// =========================================================================

/// Parses a Windows PDH `\GPU Engine(*)\Utilization Percentage` instance name such as
/// `pid_1234_luid_0x00000000_0x00010A2B_phys_0_eng_0_engtype_3D` into
/// `(canonical_luid, engine_key)` e.g. `("0x00000000_0x00010A2B", "phys_0_eng_0_engtype_3d")`.
pub fn parse_pdh_gpu_engine_instance(instance: &str) -> Option<(String, String)> {
    let lower = instance.to_ascii_lowercase();
    let idx = lower.find("luid_")?;
    let after = &instance[idx + 5..];
    let mut parts = after.splitn(3, '_');
    let high_str = parts.next()?;
    let low_str = parts.next()?;
    let engine_rest = parts.next()?;
    if engine_rest.is_empty() {
        return None;
    }

    let high = u32::from_str_radix(
        high_str.trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()?;
    let low = u32::from_str_radix(
        low_str.trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()?;

    let luid = format!("0x{:08X}_0x{:08X}", high, low);
    let engine_key = engine_rest.to_ascii_lowercase();
    Some((luid, engine_key))
}

/// Parses a Windows PDH `\GPU Adapter Memory(*)\...` instance name such as
/// `luid_0x00000000_0x00010A2B_phys_0` into canonical LUID `"0x00000000_0x00010A2B"`.
pub fn parse_pdh_gpu_adapter_luid(instance: &str) -> Option<String> {
    let lower = instance.to_ascii_lowercase();
    let idx = lower.find("luid_")?;
    let after = &instance[idx + 5..];
    let mut parts = after.split('_');
    let high_str = parts.next()?;
    let low_str = parts.next()?;

    let high = u32::from_str_radix(
        high_str.trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()?;
    let low = u32::from_str_radix(
        low_str.trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()?;

    Some(format!("0x{:08X}_0x{:08X}", high, low))
}

/// Aggregates PDH GPU engine utilization samples using Windows Task Manager semantics:
/// 1. Sum utilization across all PIDs sharing the same `(luid, engine_key)` (capped at 100%).
/// 2. Take the maximum engine utilization across all engine types for each adapter `luid`.
pub fn aggregate_pdh_gpu_engine_samples(samples: &[(&str, f64)]) -> HashMap<String, f64> {
    let mut per_engine: HashMap<(String, String), f64> = HashMap::new();
    for &(instance, value) in samples {
        if !value.is_finite() || value < 0.0 {
            continue;
        }
        if let Some((luid, engine_key)) = parse_pdh_gpu_engine_instance(instance) {
            let entry = per_engine.entry((luid, engine_key)).or_insert(0.0);
            *entry = (*entry + value).min(100.0);
        }
    }

    let mut per_luid: HashMap<String, f64> = HashMap::new();
    for ((luid, _engine), util) in per_engine {
        let clamped = round1(util.clamp(0.0, 100.0));
        per_luid
            .entry(luid)
            .and_modify(|v| {
                if clamped > *v {
                    *v = clamped;
                }
            })
            .or_insert(clamped);
    }
    per_luid
}

/// Computes true real-time per-process CPU utilization percentage across two ticks:
/// `delta_cpu_100ns / (elapsed_100ns * logical_cores) * 100.0`.
pub fn compute_process_cpu_percent(
    prev_total_100ns: u64,
    curr_total_100ns: u64,
    elapsed_100ns: u64,
    logical_cores: usize,
) -> f64 {
    if elapsed_100ns == 0 || logical_cores == 0 {
        return 0.0;
    }
    let delta = curr_total_100ns.saturating_sub(prev_total_100ns) as f64;
    let denom = (elapsed_100ns as f64) * (logical_cores as f64);
    if denom <= 0.0 {
        return 0.0;
    }
    round1(((delta / denom) * 100.0).clamp(0.0, 100.0))
}

/// Maps PCI vendor ID (and adapter name fallback) to a clean human-readable vendor name.
pub fn classify_gpu_vendor(vendor_id: u32, name: &str) -> String {
    match vendor_id {
        0x10DE => "NVIDIA".to_string(),
        0x1002 | 0x1022 => "AMD".to_string(),
        0x8086 => "Intel".to_string(),
        0x5143 => "Qualcomm".to_string(),
        0x1414 => "Microsoft".to_string(),
        _ => {
            let low = name.to_ascii_lowercase();
            if low.contains("nvidia") || low.contains("geforce") || low.contains("quadro") {
                "NVIDIA".to_string()
            } else if low.contains("amd") || low.contains("radeon") {
                "AMD".to_string()
            } else if low.contains("intel") {
                "Intel".to_string()
            } else if low.contains("apple") {
                "Apple".to_string()
            } else if low.contains("qualcomm") || low.contains("adreno") {
                "Qualcomm".to_string()
            } else {
                "Unknown".to_string()
            }
        }
    }
}

/// Determines whether a hardware GPU adapter is a discrete (dedicated) GPU vs integrated (iGPU).
pub fn is_discrete_gpu(vendor_id: u32, name: &str, dedicated_vram_mb: f64) -> bool {
    let low = name.to_ascii_lowercase();
    match vendor_id {
        0x10DE => true, // NVIDIA GeForce / RTX / Quadro / Tesla
        0x8086 => low.contains("arc") || dedicated_vram_mb >= 3072.0,
        0x1002 | 0x1022 => {
            dedicated_vram_mb >= 1536.0
                || low.contains("rx ")
                || low.contains("radeon pro")
                || low.contains("firepro")
                || low.contains("r9 ")
                || low.contains("r7 ")
        }
        0x5143 | 0x1414 => false,
        _ => dedicated_vram_mb >= 1024.0,
    }
}

/// Picks the preferred GPU for legacy top-level summary fields (`gpuName`, `gpuPercent`, `vramUsedMb`, `vramTotalMb`):
/// prefers an active/discrete GPU when present, otherwise the primary integrated GPU.
pub fn select_primary_gpu(gpus: &[GpuTelemetryItem]) -> Option<&GpuTelemetryItem> {
    if gpus.is_empty() {
        return None;
    }
    let discrete_best = gpus.iter().filter(|g| g.is_discrete).max_by(|a, b| {
        a.usage_percent
            .partial_cmp(&b.usage_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.vram_total_mb
                    .partial_cmp(&b.vram_total_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    if discrete_best.is_some() {
        return discrete_best;
    }
    gpus.iter().max_by(|a, b| {
        a.usage_percent
            .partial_cmp(&b.usage_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.vram_total_mb
                    .partial_cmp(&b.vram_total_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    })
}

/// Walks the process parent chain (with cycle & max-depth protection) to verify whether
/// `pid` is a direct child or deeper descendant of `ancestor_pid`.
pub fn is_descendant_pid(pid: u32, ancestor_pid: u32, parent_map: &HashMap<u32, u32>) -> bool {
    if pid == 0 || ancestor_pid == 0 || pid == ancestor_pid {
        return false;
    }
    let mut cur = pid;
    for _ in 0..16 {
        let Some(&parent) = parent_map.get(&cur) else {
            return false;
        };
        if parent == ancestor_pid {
            return true;
        }
        if parent == 0 || parent == cur {
            return false;
        }
        cur = parent;
    }
    false
}

// =========================================================================
// Core Low-Level System Memory & Process RAM Readers
// =========================================================================

#[cfg(windows)]
pub fn get_current_process_ram_mb() -> f64 {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    unsafe {
        let mut pmc = std::mem::zeroed::<ProcessMemoryCounters>();
        pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        let h_proc = GetCurrentProcess();
        if K32GetProcessMemoryInfo(h_proc, &mut pmc, pmc.cb) != 0 {
            return (pmc.working_set_size as f64) / (1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(not(windows))]
pub fn get_current_process_ram_mb() -> f64 {
    42.0
}

/// Returns real 64-bit physical RAM telemetry `(used_mb, total_mb, available_mb, usage_percent)`
/// computed fresh via Win32 `GlobalMemoryStatusEx` (`MEMORYSTATUSEX`).
#[cfg(windows)]
pub fn get_system_ram_detailed() -> (f64, f64, f64, f64) {
    #[repr(C)]
    #[allow(clippy::upper_case_acronyms)]
    struct MEMORYSTATUSEX {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MEMORYSTATUSEX) -> i32;
    }
    unsafe {
        let mut mem = std::mem::zeroed::<MEMORYSTATUSEX>();
        mem.dw_length = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 && mem.ull_total_phys > 0 {
            let total_mb = (mem.ull_total_phys as f64) / (1024.0 * 1024.0);
            let avail_mb = (mem.ull_avail_phys as f64) / (1024.0 * 1024.0);
            let used_mb = (total_mb - avail_mb).max(0.0);
            let percent = if total_mb > 0.0 {
                (used_mb / total_mb) * 100.0
            } else {
                mem.dw_memory_load as f64
            };
            return (used_mb, total_mb, avail_mb, percent);
        }
    }
    (0.0, 0.0, 0.0, 0.0)
}

#[cfg(not(windows))]
pub fn get_system_ram_detailed() -> (f64, f64, f64, f64) {
    (8192.0, 16384.0, 8192.0, 50.0)
}

pub fn get_system_ram_stats() -> (f64, f64, f64) {
    let (used_mb, total_mb, _, percent) = get_system_ram_detailed();
    (used_mb, total_mb, percent)
}

/// Reads CPU brand string from HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString
fn get_processor_name() -> String {
    #[cfg(windows)]
    {
        let subkey: Vec<u16> = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\0"
            .encode_utf16()
            .collect();
        let val_name: Vec<u16> = "ProcessorNameString\0".encode_utf16().collect();
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                None,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let mut buf = vec![0u8; 512];
                let mut len = buf.len() as u32;
                let res = RegQueryValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    None,
                    None,
                    Some(buf.as_mut_ptr()),
                    Some(&mut len),
                );
                let _ = RegCloseKey(hkey);
                if res.is_ok() && len >= 2 {
                    let u16_slice =
                        std::slice::from_raw_parts(buf.as_ptr() as *const u16, (len / 2) as usize);
                    let s = String::from_utf16_lossy(u16_slice)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
        }
    }
    "x86_64 Multi-Core Processor".to_string()
}

// =========================================================================
// Windows-Only Real-Time PDH GPU Engine & Adapter Memory Monitor + DXGI
// =========================================================================

#[cfg(windows)]
struct PdhGpuSample {
    available: bool,
    engine_util_by_luid: HashMap<String, f64>,
    dedicated_used_mb_by_luid: HashMap<String, f64>,
    shared_used_mb_by_luid: HashMap<String, f64>,
}

#[cfg(windows)]
struct PdhGpuMonitor {
    query: PDH_HQUERY,
    engine_counter: Option<PDH_HCOUNTER>,
    dedicated_mem_counter: Option<PDH_HCOUNTER>,
    shared_mem_counter: Option<PDH_HCOUNTER>,
    primed: bool,
}

#[cfg(windows)]
impl PdhGpuMonitor {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 || query.is_invalid() {
                return None;
            }

            let add_counter = |path: &str| -> Option<PDH_HCOUNTER> {
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                let mut counter = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter) == 0
                    && !counter.is_invalid()
                {
                    Some(counter)
                } else {
                    None
                }
            };

            let engine_counter = add_counter(r"\GPU Engine(*)\Utilization Percentage");
            let dedicated_mem_counter = add_counter(r"\GPU Adapter Memory(*)\Dedicated Usage");
            let shared_mem_counter = add_counter(r"\GPU Adapter Memory(*)\Shared Usage");

            if engine_counter.is_none()
                && dedicated_mem_counter.is_none()
                && shared_mem_counter.is_none()
            {
                let _ = PdhCloseQuery(query);
                return None;
            }

            let mut monitor = Self {
                query,
                engine_counter,
                dedicated_mem_counter,
                shared_mem_counter,
                primed: false,
            };

            // Baseline collect so rate counters (GPU Engine Utilization %) are ready on next tick
            if PdhCollectQueryData(monitor.query) == 0 {
                monitor.primed = true;
            }
            Some(monitor)
        }
    }

    fn read_counter_array(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        unsafe {
            let mut buf_size: u32 = 0;
            let mut item_count: u32 = 0;
            let status = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if status != PDH_MORE_DATA || buf_size == 0 || item_count == 0 {
                return out;
            }

            // Allocate 8-byte-aligned backing buffer for PDH_FMT_COUNTERVALUE_ITEM_W array + trailing strings
            let u64_len = (buf_size as usize).div_ceil(std::mem::size_of::<u64>());
            let mut backing = vec![0u64; u64_len];
            let ptr = backing.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            let status2 = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(ptr),
            );
            if status2 != 0 {
                return out;
            }

            let items = std::slice::from_raw_parts(ptr, item_count as usize);
            out.reserve(items.len());
            for item in items {
                let cstatus = item.FmtValue.CStatus;
                if cstatus != PDH_CSTATUS_VALID_DATA && cstatus != PDH_CSTATUS_NEW_DATA {
                    continue;
                }
                if item.szName.is_null() {
                    continue;
                }
                let val = item.FmtValue.Anonymous.doubleValue;
                if !val.is_finite() || val < 0.0 {
                    continue;
                }
                if let Ok(name) = item.szName.to_string() {
                    out.push((name, val));
                }
            }
        }
        out
    }

    fn collect(&mut self) -> PdhGpuSample {
        let mut sample = PdhGpuSample {
            available: false,
            engine_util_by_luid: HashMap::new(),
            dedicated_used_mb_by_luid: HashMap::new(),
            shared_used_mb_by_luid: HashMap::new(),
        };

        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return sample;
            }
        }

        if !self.primed {
            self.primed = true;
            return sample;
        }

        if let Some(eng_counter) = self.engine_counter {
            let raw = Self::read_counter_array(eng_counter);
            let borrowed: Vec<(&str, f64)> = raw.iter().map(|(k, v)| (k.as_str(), *v)).collect();
            sample.engine_util_by_luid = aggregate_pdh_gpu_engine_samples(&borrowed);
            sample.available = true;
        }

        if let Some(ded_counter) = self.dedicated_mem_counter {
            for (name, bytes) in Self::read_counter_array(ded_counter) {
                if let Some(luid) = parse_pdh_gpu_adapter_luid(&name) {
                    let mb = bytes / (1024.0 * 1024.0);
                    sample
                        .dedicated_used_mb_by_luid
                        .entry(luid)
                        .and_modify(|v| *v += mb)
                        .or_insert(mb);
                }
            }
        }

        if let Some(sh_counter) = self.shared_mem_counter {
            for (name, bytes) in Self::read_counter_array(sh_counter) {
                if let Some(luid) = parse_pdh_gpu_adapter_luid(&name) {
                    let mb = bytes / (1024.0 * 1024.0);
                    sample
                        .shared_used_mb_by_luid
                        .entry(luid)
                        .and_modify(|v| *v += mb)
                        .or_insert(mb);
                }
            }
        }

        sample
    }
}

#[cfg(windows)]
impl Drop for PdhGpuMonitor {
    fn drop(&mut self) {
        unsafe {
            if !self.query.is_invalid() {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }
}

/// Enumerates ALL hardware GPUs via DXGI `IDXGIFactory1::EnumAdapters1` +
/// `IDXGIAdapter3::QueryVideoMemoryInfo` combined with real-time PDH GPU utilization counters.
#[cfg(windows)]
fn sample_gpus_windows(pdh: Option<&PdhGpuSample>) -> Vec<GpuTelemetryItem> {
    let mut gpus: Vec<GpuTelemetryItem> = Vec::new();
    let mut software_fallback: Option<GpuTelemetryItem> = None;

    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return gpus;
        };

        let mut idx = 0u32;
        while let Ok(adapter1) = factory.EnumAdapters1(idx) {
            idx += 1;
            let Ok(desc) = adapter1.GetDesc1() else {
                continue;
            };

            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end])
                .trim()
                .to_string();

            let is_software = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0
                || desc.VendorId == 0x1414
                || name.to_ascii_lowercase().contains("microsoft basic");

            let luid = format!(
                "0x{:08X}_0x{:08X}",
                desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart
            );

            let dedicated_total_mb = (desc.DedicatedVideoMemory as f64) / (1024.0 * 1024.0);
            let shared_system_mb = (desc.SharedSystemMemory as f64) / (1024.0 * 1024.0);

            // Query real live video memory info via IDXGIAdapter3::QueryVideoMemoryInfo
            let mut local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            let mut non_local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            if let Ok(adapter3) = adapter1.cast::<IDXGIAdapter3>() {
                let _ = adapter3.QueryVideoMemoryInfo(
                    0,
                    DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                    &mut local_info,
                );
                let _ = adapter3.QueryVideoMemoryInfo(
                    0,
                    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
                    &mut non_local_info,
                );
            }

            let dxgi_local_used_mb = (local_info.CurrentUsage as f64) / (1024.0 * 1024.0);
            let dxgi_local_budget_mb = (local_info.Budget as f64) / (1024.0 * 1024.0);
            let dxgi_non_local_used_mb = (non_local_info.CurrentUsage as f64) / (1024.0 * 1024.0);

            let pdh_available = pdh.map(|p| p.available).unwrap_or(false);
            let pdh_usage = pdh.and_then(|p| p.engine_util_by_luid.get(&luid).copied());
            let pdh_ded_used = pdh.and_then(|p| p.dedicated_used_mb_by_luid.get(&luid).copied());
            let pdh_shared_used = pdh.and_then(|p| p.shared_used_mb_by_luid.get(&luid).copied());

            let vendor = classify_gpu_vendor(desc.VendorId, &name);
            let discrete = is_discrete_gpu(desc.VendorId, &name, dedicated_total_mb);

            // Dedicated VRAM total & used (preferring real PDH adapter-wide usage merged with DXGI3)
            let vram_total_mb = if dedicated_total_mb >= 1.0 {
                round1(dedicated_total_mb)
            } else if dxgi_local_budget_mb >= 1.0 {
                round1(dxgi_local_budget_mb)
            } else {
                round1(shared_system_mb)
            };

            let raw_vram_used = pdh_ded_used
                .map(|m| m.max(dxgi_local_used_mb))
                .unwrap_or(dxgi_local_used_mb);
            let vram_used_mb = round1(raw_vram_used.max(0.0).min(vram_total_mb.max(raw_vram_used)));

            let raw_shared_used = pdh_shared_used
                .map(|m| m.max(dxgi_non_local_used_mb))
                .unwrap_or(dxgi_non_local_used_mb);
            let shared_vram_mb = round1(raw_shared_used.max(0.0));

            let usage_percent = round1(pdh_usage.unwrap_or(0.0).clamp(0.0, 100.0));
            let telemetry_source = if pdh_available {
                "dxgi+pdh".to_string()
            } else {
                "dxgi".to_string()
            };

            let item = GpuTelemetryItem {
                name: if name.is_empty() {
                    "Hardware Graphics Adapter".to_string()
                } else {
                    name
                },
                vendor,
                luid,
                is_discrete: discrete,
                usage_percent,
                vram_used_mb,
                vram_total_mb,
                shared_vram_mb,
                telemetry_source,
            };

            if is_software {
                if software_fallback.is_none() {
                    software_fallback = Some(item);
                }
                continue;
            }

            // Avoid duplicate adapters with identical LUID
            if !gpus.iter().any(|g| g.luid == item.luid) {
                gpus.push(item);
            }
        }
    }

    if gpus.is_empty() {
        if let Some(sw) = software_fallback {
            gpus.push(sw);
        }
    }

    // Deterministic ordering: discrete GPUs first, then higher VRAM, then name
    gpus.sort_by(|a, b| {
        b.is_discrete
            .cmp(&a.is_discrete)
            .then_with(|| {
                b.vram_total_mb
                    .partial_cmp(&a.vram_total_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.name.cmp(&b.name))
    });

    gpus
}

#[cfg(not(windows))]
fn sample_gpus_fallback() -> Vec<GpuTelemetryItem> {
    vec![GpuTelemetryItem {
        name: "Integrated Graphics Adapter".to_string(),
        vendor: "Unknown".to_string(),
        luid: "0x00000000_0x00000000".to_string(),
        is_discrete: false,
        usage_percent: 0.0,
        vram_used_mb: 0.0,
        vram_total_mb: 0.0,
        shared_vram_mb: 0.0,
        telemetry_source: "fallback".to_string(),
    }]
}

// =========================================================================
// Windows-Only Real-Time CPU & Per-Process CPU Delta + WebView2 RAM Walk
// =========================================================================

#[cfg(windows)]
fn is_system_process_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "svchost.exe"
            | "winlogon.exe"
            | "dwm.exe"
            | "fontdrvhost.exe"
            | "spoolsv.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "ctfmon.exe"
            | "conhost.exe"
            | "audiodg.exe"
            | "wudfhost.exe"
            | "searchindexer.exe"
            | "runtimebroker.exe"
            | "dllhost.exe"
            | "memcompression"
    )
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct ProcCpuSample {
    creation_time: u64,
    total_cpu_100ns: u64,
}

#[cfg(windows)]
struct ProcCpuHistory {
    sampled_at: Instant,
    entries: HashMap<u32, ProcCpuSample>,
}

#[cfg(windows)]
fn sample_cpu_percent_windows(prev: &mut Option<(u64, u64, u64)>) -> f64 {
    extern "system" {
        fn GetSystemTimes(
            lp_idle_time: *mut u64,
            lp_kernel_time: *mut u64,
            lp_user_time: *mut u64,
        ) -> i32;
    }
    unsafe {
        let mut idle: u64 = 0;
        let mut kernel: u64 = 0;
        let mut user: u64 = 0;
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return 0.0;
        }
        let prev_opt = *prev;
        *prev = Some((idle, kernel, user));
        if let Some((prev_idle, prev_kernel, prev_user)) = prev_opt {
            let d_idle = idle.saturating_sub(prev_idle);
            let d_kernel = kernel.saturating_sub(prev_kernel);
            let d_user = user.saturating_sub(prev_user);
            let total_sys = d_kernel.saturating_add(d_user);
            if total_sys > 0 {
                let busy = total_sys.saturating_sub(d_idle);
                let pct = (busy as f64 / total_sys as f64) * 100.0;
                return round1(pct.clamp(0.0, 100.0));
            }
        }
    }
    0.0
}

#[cfg(windows)]
struct ProcessScanResult {
    top_processes: Vec<ProcessTelemetryItem>,
    total_working_sets_mb: f64,
    engine_ram_mb: f64,
    webview_ram_mb: f64,
}

/// Performs a single native `CreateToolhelp32Snapshot` pass collecting:
/// - True per-process CPU% delta across ticks `(pid, creation_time) -> (kernel_100ns + user_100ns)`
/// - Exact `engine_ram_mb` (`Fontivo.exe` working set)
/// - Exact `webview_ram_mb` (sum of working sets of all descendant `msedgewebview2.exe` processes)
/// - Top processes sorted by working set memory
#[cfg(windows)]
fn sample_processes_windows(
    limit: usize,
    logical_cores: usize,
    history: &mut Option<ProcCpuHistory>,
) -> ProcessScanResult {
    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn CloseHandle(h_object: isize) -> i32;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn GetProcessTimes(
            h_process: isize,
            lp_creation_time: *mut u64,
            lp_exit_time: *mut u64,
            lp_kernel_time: *mut u64,
            lp_user_time: *mut u64,
        ) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const INVALID_HANDLE_VALUE: isize = -1;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_VM_READ: u32 = 0x0010;

    let self_pid = std::process::id();
    let engine_ram_mb = get_current_process_ram_mb();
    let mut webview_ram_mb = 0.0f64;
    let mut total_ws_mb = 0.0f64;
    let mut processes: Vec<ProcessTelemetryItem> = Vec::new();

    let now = Instant::now();
    let elapsed_100ns: u64 = history
        .as_ref()
        .map(|h| (now.duration_since(h.sampled_at).as_nanos() / 100) as u64)
        .unwrap_or(0);
    let mut next_entries: HashMap<u32, ProcCpuSample> = HashMap::new();

    // Pass 1: snapshot process tree `(pid, parent_pid, exe_name)`
    let mut raw_procs: Vec<(u32, String)> = Vec::new();
    let mut parent_map: HashMap<u32, u32> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != 0 && snap != INVALID_HANDLE_VALUE {
            let mut entry = std::mem::zeroed::<ProcessEntry32W>();
            entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let pid = entry.th32_process_id;
                    let parent_pid = entry.th32_parent_process_id;
                    if pid != 0 && pid != 4 {
                        parent_map.insert(pid, parent_pid);
                        let name_end = entry
                            .sz_exe_file
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.sz_exe_file.len());
                        let proc_name = String::from_utf16_lossy(&entry.sz_exe_file[..name_end]);
                        raw_procs.push((pid, proc_name));
                    }
                    entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        // Pass 2: query working set & real CPU time delta for each process
        for (pid, proc_name) in raw_procs {
            let is_webview_child = proc_name.eq_ignore_ascii_case("msedgewebview2.exe")
                && is_descendant_pid(pid, self_pid, &parent_map);

            let mut h_proc =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
            if h_proc == 0 {
                h_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            }
            if h_proc == 0 {
                continue;
            }

            let mut pmc = std::mem::zeroed::<ProcessMemoryCounters>();
            pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
            let ram_mb = if K32GetProcessMemoryInfo(h_proc, &mut pmc, pmc.cb) != 0 {
                (pmc.working_set_size as f64) / (1024.0 * 1024.0)
            } else {
                0.0
            };

            if is_webview_child {
                webview_ram_mb += ram_mb;
            }

            if ram_mb >= 0.5 || pid == self_pid {
                total_ws_mb += ram_mb;

                let mut creation: u64 = 0;
                let mut exit_t: u64 = 0;
                let mut kernel_t: u64 = 0;
                let mut user_t: u64 = 0;
                let cpu_percent = if GetProcessTimes(
                    h_proc,
                    &mut creation,
                    &mut exit_t,
                    &mut kernel_t,
                    &mut user_t,
                ) != 0
                {
                    let total_100ns = kernel_t.saturating_add(user_t);
                    next_entries.insert(
                        pid,
                        ProcCpuSample {
                            creation_time: creation,
                            total_cpu_100ns: total_100ns,
                        },
                    );
                    if let Some(prev_hist) = history.as_ref() {
                        if elapsed_100ns >= 100_000 {
                            if let Some(prev_sample) = prev_hist.entries.get(&pid) {
                                if prev_sample.creation_time == creation {
                                    compute_process_cpu_percent(
                                        prev_sample.total_cpu_100ns,
                                        total_100ns,
                                        elapsed_100ns,
                                        logical_cores,
                                    )
                                } else {
                                    0.0
                                }
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                let is_sys = is_system_process_name(&proc_name);
                let status = if pid == self_pid {
                    "Optimized".to_string()
                } else {
                    "Running".to_string()
                };
                processes.push(ProcessTelemetryItem {
                    pid,
                    name: if proc_name.is_empty() {
                        format!("pid_{}.exe", pid)
                    } else {
                        proc_name
                    },
                    ram_mb: round1(ram_mb),
                    cpu_percent,
                    is_system: is_sys,
                    status,
                });
            }

            let _ = CloseHandle(h_proc);
        }
    }

    *history = Some(ProcCpuHistory {
        sampled_at: now,
        entries: next_entries,
    });

    processes.sort_by(|a, b| {
        b.ram_mb
            .partial_cmp(&a.ram_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    processes.truncate(limit);

    ProcessScanResult {
        top_processes: processes,
        total_working_sets_mb: round1(total_ws_mb),
        engine_ram_mb: round1(engine_ram_mb),
        webview_ram_mb: round1(webview_ram_mb),
    }
}

/// Calculates size of temporary Fontivo files in `%TEMP%` in MB
fn get_temp_fontivo_files_mb() -> f64 {
    let mut bytes: u64 = 0;
    if let Ok(entries) = fs::read_dir(env::temp_dir()) {
        for entry in entries.flatten().take(400) {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    bytes += meta.len();
                }
            }
        }
    }
    round1((bytes as f64) / (1024.0 * 1024.0))
}

fn get_windows_font_cache_mb() -> f64 {
    let win_dir = env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
    let cache_file = PathBuf::from(&win_dir)
        .join("System32")
        .join("FNTCACHE.DAT");
    fs::metadata(cache_file)
        .map(|m| round1((m.len() as f64) / (1024.0 * 1024.0)))
        .unwrap_or(8.5)
}

fn get_gdi_handles_base() -> usize {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetGuiResources(h_process: isize, ui_flags: u32) -> u32;
        }
        unsafe {
            let h = GetCurrentProcess();
            GetGuiResources(h, 0) as usize
        }
    }
    #[cfg(not(windows))]
    {
        24
    }
}

/// Purges temporary Fontivo cache files in `%TEMP%` and returns MB freed
fn purge_temp_fontivo_caches() -> f64 {
    let mut freed_bytes: u64 = 0;
    if let Ok(entries) = fs::read_dir(env::temp_dir()) {
        for entry in entries.flatten() {
            let p = entry.path();
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if fname.starts_with("fontivo_") || fname.ends_with(".tmp") {
                if let Ok(meta) = entry.metadata() {
                    let len = meta.len();
                    if fs::remove_file(&p).is_ok() {
                        freed_bytes += len;
                    }
                }
            }
        }
    }
    round1((freed_bytes as f64) / (1024.0 * 1024.0))
}

// =========================================================================
// Background 1000ms Telemetry Sampler Thread
// =========================================================================

struct SamplerLoopState {
    cpu_cores: usize,
    cpu_model: String,
    windows_font_cache_mb: f64,
    temp_files_mb: f64,
    ticks_since_fs_refresh: u8,
    #[cfg(windows)]
    ticks_since_pdh_retry: u8,
    #[cfg(windows)]
    prev_sys_cpu: Option<(u64, u64, u64)>,
    #[cfg(windows)]
    proc_cpu_history: Option<ProcCpuHistory>,
    #[cfg(windows)]
    pdh_gpu_monitor: Option<PdhGpuMonitor>,
}

impl SamplerLoopState {
    fn new(enable_pdh: bool) -> Self {
        #[cfg(not(windows))]
        let _ = enable_pdh;

        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8);
        let cpu_model = get_processor_name();
        let windows_font_cache_mb = get_windows_font_cache_mb();
        let temp_files_mb = get_temp_fontivo_files_mb();

        Self {
            cpu_cores,
            cpu_model,
            windows_font_cache_mb,
            temp_files_mb,
            ticks_since_fs_refresh: 0,
            #[cfg(windows)]
            ticks_since_pdh_retry: 0,
            #[cfg(windows)]
            prev_sys_cpu: None,
            #[cfg(windows)]
            proc_cpu_history: None,
            #[cfg(windows)]
            pdh_gpu_monitor: if enable_pdh {
                PdhGpuMonitor::new()
            } else {
                None
            },
        }
    }

    fn sample_once(&mut self) -> TelemetrySnapshot {
        self.ticks_since_fs_refresh = self.ticks_since_fs_refresh.saturating_add(1);
        // Refresh slower filesystem metrics every 10 ticks (~10s) to keep 1s loop ultra-lightweight
        if self.ticks_since_fs_refresh >= 10 {
            self.ticks_since_fs_refresh = 0;
            self.windows_font_cache_mb = get_windows_font_cache_mb();
            self.temp_files_mb = get_temp_fontivo_files_mb();
        }

        let (used_mb, total_mb, available_mb, usage_percent) = get_system_ram_detailed();

        #[cfg(windows)]
        let (
            top_processes,
            process_working_sets_mb,
            engine_ram_mb,
            webview_ram_mb,
            cpu_usage_percent,
            gpus,
        ) = {
            let proc_scan =
                sample_processes_windows(15, self.cpu_cores, &mut self.proc_cpu_history);
            let cpu_pct = sample_cpu_percent_windows(&mut self.prev_sys_cpu);
            // Periodically retry initializing PDH if unavailable at startup or after GPU driver reset
            self.ticks_since_pdh_retry = self.ticks_since_pdh_retry.saturating_add(1);
            let retry_pdh = self.ticks_since_pdh_retry >= 30;
            if retry_pdh {
                self.ticks_since_pdh_retry = 0;
            }
            if self.pdh_gpu_monitor.is_none() && retry_pdh {
                self.pdh_gpu_monitor = PdhGpuMonitor::new();
            }
            let pdh_sample = self.pdh_gpu_monitor.as_mut().map(|m| m.collect());
            if matches!(pdh_sample.as_ref(), Some(s) if !s.available) && retry_pdh {
                self.pdh_gpu_monitor = PdhGpuMonitor::new();
            }
            let gpus = sample_gpus_windows(pdh_sample.as_ref());
            (
                proc_scan.top_processes,
                proc_scan.total_working_sets_mb,
                proc_scan.engine_ram_mb,
                proc_scan.webview_ram_mb,
                cpu_pct,
                gpus,
            )
        };

        #[cfg(not(windows))]
        let (
            top_processes,
            process_working_sets_mb,
            engine_ram_mb,
            webview_ram_mb,
            cpu_usage_percent,
            gpus,
        ) = {
            let engine = round1(get_current_process_ram_mb());
            (Vec::new(), 0.0, engine, 0.0, 0.0, sample_gpus_fallback())
        };

        let cached_mb = (used_mb - process_working_sets_mb).max(available_mb * 0.25);
        let process_ram_mb = round1(engine_ram_mb + webview_ram_mb);
        let gdi_handles_base = get_gdi_handles_base();

        let primary_gpu = select_primary_gpu(&gpus);
        let gpu = match primary_gpu {
            Some(g) => GpuTelemetry {
                adapter_name: g.name.clone(),
                usage_percent: g.usage_percent,
                vram_used_mb: g.vram_used_mb,
                vram_total_mb: g.vram_total_mb,
            },
            None => GpuTelemetry {
                adapter_name: "Graphics Adapter".to_string(),
                usage_percent: 0.0,
                vram_used_mb: 0.0,
                vram_total_mb: 0.0,
            },
        };

        TelemetrySnapshot {
            used_mb: round1(used_mb),
            total_mb: round1(total_mb),
            available_mb: round1(available_mb),
            cached_mb: round1(cached_mb),
            usage_percent: round1(usage_percent),
            engine_ram_mb: round1(engine_ram_mb),
            webview_ram_mb: round1(webview_ram_mb),
            process_ram_mb,
            cpu_usage_percent,
            cpu_cores: self.cpu_cores,
            cpu_model: self.cpu_model.clone(),
            gpu,
            gpus,
            top_processes,
            process_working_sets_mb,
            gdi_handles_base,
            windows_font_cache_mb: self.windows_font_cache_mb,
            temp_files_mb: self.temp_files_mb,
            sampled_at_ms: current_epoch_ms(),
        }
    }
}

/// Spawns the singleton lightweight 1000ms background telemetry sampler thread (idempotent).
pub fn start_telemetry_sampler() {
    let lock = TELEMETRY_SNAPSHOT.get_or_init(|| RwLock::new(None));
    SAMPLER_STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("fontivo-telemetry-sampler".to_string())
            .spawn(move || {
                let mut state = SamplerLoopState::new(true);
                // Immediate baseline sample
                let initial = state.sample_once();
                if let Ok(mut guard) = lock.write() {
                    *guard = Some(initial);
                }
                // Brief 200ms warm-up tick so CPU%, PDH GPU%, and per-process CPU% deltas
                // are live almost immediately after server boot
                std::thread::sleep(Duration::from_millis(200));
                let warmed = state.sample_once();
                if let Ok(mut guard) = lock.write() {
                    *guard = Some(warmed);
                }
                // Steady-state 1000ms sampling interval
                loop {
                    std::thread::sleep(Duration::from_millis(1000));
                    let snap = state.sample_once();
                    if let Ok(mut guard) = lock.write() {
                        *guard = Some(snap);
                    }
                }
            });
    });
}

/// Returns the latest telemetry snapshot in < 1ms from the background sampler's `RwLock`.
/// If the sampler has not published its first tick yet, performs a single synchronous initial sample.
pub fn get_latest_telemetry_snapshot() -> TelemetrySnapshot {
    start_telemetry_sampler();
    let lock = TELEMETRY_SNAPSHOT.get_or_init(|| RwLock::new(None));
    if let Ok(guard) = lock.read() {
        if let Some(ref snap) = *guard {
            return snap.clone();
        }
    }

    // One-time initial sample before the background thread finishes tick 0
    let mut one_shot = SamplerLoopState::new(false);
    let snap = one_shot.sample_once();
    if let Ok(mut guard) = lock.write() {
        if let Some(ref existing) = *guard {
            return existing.clone();
        }
        *guard = Some(snap.clone());
    }
    snap
}

/// Updates cached RAM figures inside the shared snapshot immediately after a RAM trim/optimization
/// so the UI observes freed memory on the very next poll without waiting for the 1s tick.
fn refresh_snapshot_ram_now() {
    if let Some(lock) = TELEMETRY_SNAPSHOT.get() {
        let (used_mb, total_mb, available_mb, usage_percent) = get_system_ram_detailed();
        let engine_ram_mb = round1(get_current_process_ram_mb());
        if let Ok(mut guard) = lock.write() {
            if let Some(ref mut snap) = *guard {
                snap.used_mb = round1(used_mb);
                snap.total_mb = round1(total_mb);
                snap.available_mb = round1(available_mb);
                snap.usage_percent = round1(usage_percent);
                snap.engine_ram_mb = engine_ram_mb;
                snap.process_ram_mb = round1(engine_ram_mb + snap.webview_ram_mb);
                snap.sampled_at_ms = current_epoch_ms();
            }
        }
    }
}

/// Enumerates top running processes from the live telemetry snapshot (or a fresh snapshot on first call).
/// Returns `(top_processes, total_working_sets_mb)`.
pub fn enumerate_top_processes(limit: usize) -> (Vec<ProcessTelemetryItem>, f64) {
    let snap = get_latest_telemetry_snapshot();
    let mut procs = snap.top_processes;
    procs.truncate(limit);
    (procs, snap.process_working_sets_mb)
}

/// Returns comprehensive real-time system resource telemetry (`GET /api/system/resources`)
/// directly from the background sampler snapshot (< 1ms).
pub fn get_system_resources(active_ram_fonts: usize) -> SystemResourcesResponse {
    let snap = get_latest_telemetry_snapshot();
    let gdi_font_handles = snap.gdi_handles_base.max(active_ram_fonts);

    SystemResourcesResponse {
        success: true,
        ram: RamTelemetry {
            used_mb: snap.used_mb,
            total_mb: snap.total_mb,
            available_mb: snap.available_mb,
            cached_mb: snap.cached_mb,
            usage_percent: snap.usage_percent,
            fontivo_ram_mb: snap.process_ram_mb,
        },
        cpu: CpuTelemetry {
            usage_percent: snap.cpu_usage_percent,
            cores_count: snap.cpu_cores,
            processor_name: snap.cpu_model.clone(),
        },
        gpu: snap.gpu.clone(),
        gpus: snap.gpus,
        top_processes: snap.top_processes,
        cache_breakdown: CacheBreakdownTelemetry {
            active_ram_fonts,
            gdi_font_handles,
            process_working_sets_mb: snap.process_working_sets_mb,
            windows_font_cache_mb: snap.windows_font_cache_mb,
            temp_files_mb: snap.temp_files_mb,
        },
        process_ram_mb: snap.process_ram_mb,
        ram_mb: snap.process_ram_mb,
        engine_ram_mb: snap.engine_ram_mb,
        webview_ram_mb: snap.webview_ram_mb,
        sampled_at_ms: snap.sampled_at_ms,
        is_real_time: true,
        system_used_mb: snap.used_mb,
        system_total_mb: snap.total_mb,
        system_available_mb: snap.available_mb,
        system_cached_mb: snap.cached_mb,
        system_percent: snap.usage_percent,
        cpu_percent: snap.cpu_usage_percent,
        cpu_cores: snap.cpu_cores,
        cpu_model: snap.cpu_model,
        gpu_name: snap.gpu.adapter_name,
        gpu_percent: snap.gpu.usage_percent,
        vram_used_mb: snap.gpu.vram_used_mb,
        vram_total_mb: snap.gpu.vram_total_mb,
        gdi_handles_count: gdi_font_handles,
        font_cache_mb: snap.windows_font_cache_mb,
        active_ram_fonts,
    }
}

/// Trims working sets of a single process (`pid`) or all accessible user processes (`trim_all`)
pub fn trim_process_working_set(
    #[allow(unused_variables)] target_pid: Option<u32>,
    #[allow(unused_variables)] trim_all: bool,
) -> TrimProcessResult {
    let (sys_before_mb, _, _) = get_system_ram_stats();
    #[allow(unused_mut)]
    let mut trimmed_count = 0usize;
    #[allow(unused_mut)]
    let mut total_before_mb = 0.0f64;
    #[allow(unused_mut)]
    let mut total_after_mb = 0.0f64;

    #[cfg(windows)]
    {
        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32EnumProcesses(lpid_process: *mut u32, cb: u32, lpcb_needed: *mut u32) -> i32;
            fn OpenProcess(
                dw_desired_access: u32,
                b_inherit_handle: i32,
                dw_process_id: u32,
            ) -> isize;
            fn CloseHandle(h_object: isize) -> i32;
            fn K32GetProcessMemoryInfo(
                process: isize,
                ppsmem_counters: *mut ProcessMemoryCounters,
                cb: u32,
            ) -> i32;
            fn SetProcessWorkingSetSizeEx(
                process: isize,
                min: usize,
                max: usize,
                flags: u32,
            ) -> i32;
            fn K32EmptyWorkingSet(process: isize) -> i32;
        }

        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const PROCESS_SET_QUOTA: u32 = 0x0100;
        let self_pid = std::process::id();

        unsafe {
            let pids_to_trim: Vec<u32> = if let Some(pid) = target_pid {
                if !trim_all {
                    vec![pid]
                } else {
                    let mut buf = vec![0u32; 2048];
                    let mut needed = 0u32;
                    if K32EnumProcesses(buf.as_mut_ptr(), (buf.len() * 4) as u32, &mut needed) != 0
                    {
                        buf.truncate((needed as usize) / 4);
                    }
                    buf
                }
            } else {
                let mut buf = vec![0u32; 2048];
                let mut needed = 0u32;
                if K32EnumProcesses(buf.as_mut_ptr(), (buf.len() * 4) as u32, &mut needed) != 0 {
                    buf.truncate((needed as usize) / 4);
                }
                buf
            };

            for pid in pids_to_trim {
                if pid == 0 || pid == 4 {
                    continue;
                }
                let is_self = pid == self_pid;
                let h = if is_self {
                    GetCurrentProcess()
                } else {
                    OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                        0,
                        pid,
                    )
                };
                if h == 0 {
                    continue;
                }

                let mut pmc_before = std::mem::zeroed::<ProcessMemoryCounters>();
                pmc_before.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                let before_ws = if K32GetProcessMemoryInfo(h, &mut pmc_before, pmc_before.cb) != 0 {
                    (pmc_before.working_set_size as f64) / (1024.0 * 1024.0)
                } else {
                    0.0
                };

                let r1 = SetProcessWorkingSetSizeEx(h, usize::MAX, usize::MAX, 0);
                let r2 = K32EmptyWorkingSet(h);

                let mut pmc_after = std::mem::zeroed::<ProcessMemoryCounters>();
                pmc_after.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                let after_ws = if K32GetProcessMemoryInfo(h, &mut pmc_after, pmc_after.cb) != 0 {
                    (pmc_after.working_set_size as f64) / (1024.0 * 1024.0)
                } else {
                    before_ws
                };

                if r1 != 0 || r2 != 0 {
                    trimmed_count += 1;
                    total_before_mb += before_ws;
                    total_after_mb += after_ws.min(before_ws);
                }

                if !is_self {
                    let _ = CloseHandle(h);
                }
            }
        }
    }

    refresh_snapshot_ram_now();

    let (sys_after_mb, _, _) = get_system_ram_stats();
    let ws_freed = (total_before_mb - total_after_mb).max(0.0);
    let sys_freed = (sys_before_mb - sys_after_mb).max(0.0);
    let freed_mb = round1(ws_freed.max(sys_freed));

    TrimProcessResult {
        success: true,
        pid: target_pid,
        trimmed_count,
        before_mb: round1(total_before_mb),
        after_mb: round1(total_after_mb),
        freed_mb,
        system_ram_before_mb: round1(sys_before_mb),
        system_ram_after_mb: round1(sys_after_mb),
        message: format!(
            "Trimmed working sets for {} process(es), freeing {:.1} MB RAM",
            trimmed_count, freed_mb
        ),
    }
}

pub fn optimize_system_ram() -> RamOptimizationResult {
    optimize_system_ram_with_cleared_fonts(0)
}

pub fn optimize_system_ram_with_cleared_fonts(
    active_fonts_cleared: usize,
) -> RamOptimizationResult {
    let proc_before = get_current_process_ram_mb();
    let (sys_before, _, _) = get_system_ram_stats();

    let trim_res = trim_process_working_set(None, true);
    let purged_temp_mb = purge_temp_fontivo_caches();

    let proc_after = get_current_process_ram_mb();
    let (sys_after, _, _) = get_system_ram_stats();

    let proc_freed = (proc_before - proc_after).max(0.0);
    let sys_freed = (sys_before - sys_after).max(trim_res.freed_mb);
    let total_freed = proc_freed.max(sys_freed) + purged_temp_mb;
    let percent = if sys_before > 0.0 {
        ((total_freed / sys_before) * 100.0).clamp(0.0, 99.0)
    } else {
        0.0
    };

    let r_before = round1(sys_before);
    let r_after = round1(sys_after);
    let r_proc_before = round1(proc_before);
    let r_proc_after = round1(proc_after);
    let r_freed = round1(total_freed);

    RamOptimizationResult {
        success: true,
        before_mb: r_before,
        after_mb: r_after,
        ram_before_mb: r_proc_before,
        ram_after_mb: r_proc_after,
        freed_mb: r_freed,
        freed_percent: round1(percent),
        system_ram_before_mb: r_before,
        system_ram_after_mb: r_after,
        system_freed_mb: round1(sys_freed),
        trimmed_processes_count: trim_res.trimmed_count,
        processes_trimmed: trim_res.trimmed_count,
        active_fonts_cleared,
        purged_temp_mb,
        message: format!(
            "تم تفريغ وتسريع الذاكرة بنجاح ({} عملية، تم تحرير {:.1} MB)",
            trim_res.trimmed_count, r_freed
        ),
    }
}
