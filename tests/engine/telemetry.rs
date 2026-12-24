use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use Fontivo::engine::health::{
    aggregate_pdh_gpu_engine_samples, classify_gpu_vendor, compute_process_cpu_percent,
    is_descendant_pid, is_discrete_gpu, parse_pdh_gpu_adapter_luid, parse_pdh_gpu_engine_instance,
    select_primary_gpu, GpuTelemetryItem, SystemHealthChecker,
};
use Fontivo::server::routes::system::{compute_storage_breakdown, invalidate_storage_cache};

#[test]
fn test_pdh_gpu_engine_instance_parsing_and_aggregation() {
    let inst_3d_a = "pid_1234_luid_0x00000000_0x00010a2b_phys_0_eng_0_engtype_3D";
    let inst_3d_b = "pid_5678_luid_0x00000000_0x00010A2B_phys_0_eng_0_engtype_3D";
    let inst_copy = "pid_5678_luid_0x00000000_0x00010A2B_phys_0_eng_1_engtype_Copy";
    let inst_igpu_vid = "pid_9999_luid_0x00000000_0x0000F123_phys_0_eng_2_engtype_VideoDecode";

    let parsed = parse_pdh_gpu_engine_instance(inst_3d_a).expect("must parse valid PDH instance");
    assert_eq!(parsed.0, "0x00000000_0x00010A2B");
    assert_eq!(parsed.1, "phys_0_eng_0_engtype_3d");

    assert_eq!(
        parse_pdh_gpu_adapter_luid("luid_0x00000000_0x00010a2b_phys_0").as_deref(),
        Some("0x00000000_0x00010A2B")
    );
    assert!(parse_pdh_gpu_engine_instance("invalid_instance_without_luid").is_none());

    let aggregated = aggregate_pdh_gpu_engine_samples(&[
        (inst_3d_a, 18.4),
        (inst_3d_b, 24.6), // Same LUID + 3D engine -> sums to 43.0
        (inst_copy, 12.0), // Different engine on same LUID -> max(43.0, 12.0) = 43.0
        (inst_igpu_vid, 61.5),
        (inst_igpu_vid, 55.0), // Capped at 100.0
        ("malformed", 99.0),
        (inst_copy, f64::NAN),
        (inst_copy, -5.0),
    ]);

    assert_eq!(aggregated.get("0x00000000_0x00010A2B"), Some(&43.0));
    assert_eq!(aggregated.get("0x00000000_0x0000F123"), Some(&100.0));
}

#[test]
fn test_process_cpu_delta_calculation() {
    // 1 second elapsed (10_000_000 * 100ns), 8 logical cores, 2 cores fully busy (20_000_000) -> 25.0%
    assert_eq!(
        compute_process_cpu_percent(100_000_000, 120_000_000, 10_000_000, 8),
        25.0
    );
    // Single-threaded 100% on 4 cores -> 25.0%
    assert_eq!(
        compute_process_cpu_percent(0, 10_000_000, 10_000_000, 4),
        25.0
    );
    // Clamped at 100.0%
    assert_eq!(
        compute_process_cpu_percent(0, 999_000_000, 10_000_000, 4),
        100.0
    );
    // Zero elapsed / zero cores / backwards counter -> 0.0%
    assert_eq!(compute_process_cpu_percent(500, 600, 0, 8), 0.0);
    assert_eq!(compute_process_cpu_percent(500, 600, 10_000_000, 0), 0.0);
    assert_eq!(compute_process_cpu_percent(600, 500, 10_000_000, 8), 0.0);
}

#[test]
fn test_gpu_vendor_discrete_classification_and_selection() {
    assert_eq!(classify_gpu_vendor(0x10DE, "GeForce RTX 4070"), "NVIDIA");
    assert_eq!(
        classify_gpu_vendor(0x8086, "Intel(R) Iris(R) Xe Graphics"),
        "Intel"
    );
    assert_eq!(classify_gpu_vendor(0x1002, "AMD Radeon RX 7800 XT"), "AMD");
    assert_eq!(classify_gpu_vendor(0x0000, "Apple M3 Max"), "Apple");

    assert!(is_discrete_gpu(
        0x10DE,
        "NVIDIA GeForce RTX 4060 Laptop GPU",
        8192.0
    ));
    assert!(!is_discrete_gpu(0x8086, "Intel(R) UHD Graphics", 128.0));
    assert!(is_discrete_gpu(
        0x8086,
        "Intel(R) Arc(TM) A770 Graphics",
        16384.0
    ));
    assert!(!is_discrete_gpu(0x1002, "AMD Radeon(TM) Graphics", 512.0));
    assert!(is_discrete_gpu(0x1002, "AMD Radeon RX 7900 XTX", 24576.0));

    let igpu = GpuTelemetryItem {
        name: "Intel(R) UHD Graphics".to_string(),
        vendor: "Intel".to_string(),
        luid: "0x00000000_0x0000A100".to_string(),
        is_discrete: false,
        usage_percent: 18.0,
        vram_used_mb: 96.0,
        vram_total_mb: 128.0,
        shared_vram_mb: 420.0,
        telemetry_source: "dxgi+pdh".to_string(),
    };
    let dgpu = GpuTelemetryItem {
        name: "NVIDIA GeForce RTX 4060".to_string(),
        vendor: "NVIDIA".to_string(),
        luid: "0x00000000_0x0000B200".to_string(),
        is_discrete: true,
        usage_percent: 4.5,
        vram_used_mb: 1400.0,
        vram_total_mb: 8192.0,
        shared_vram_mb: 120.0,
        telemetry_source: "dxgi+pdh".to_string(),
    };

    let both = [igpu.clone(), dgpu.clone()];
    let selected = select_primary_gpu(&both).expect("must select a GPU");
    assert_eq!(selected.name, dgpu.name);

    let single = [igpu.clone()];
    let only_igpu = select_primary_gpu(&single).expect("must select integrated GPU");
    assert_eq!(only_igpu.name, igpu.name);
    assert!(select_primary_gpu(&[]).is_none());
}

#[test]
fn test_webview2_descendant_pid_tree_and_cycle_safety() {
    let mut parents: HashMap<u32, u32> = HashMap::new();
    // Fontivo (1000) -> root WebView2 (2000) -> renderer (2001) & gpu (2002) -> helper (2003)
    parents.insert(2000, 1000);
    parents.insert(2001, 2000);
    parents.insert(2002, 2000);
    parents.insert(2003, 2001);
    // Unrelated app (5000) -> its own WebView2 (5001)
    parents.insert(5001, 5000);
    // Artificial cycle (9001 <-> 9002)
    parents.insert(9001, 9002);
    parents.insert(9002, 9001);

    assert!(is_descendant_pid(2000, 1000, &parents));
    assert!(is_descendant_pid(2001, 1000, &parents));
    assert!(is_descendant_pid(2002, 1000, &parents));
    assert!(is_descendant_pid(2003, 1000, &parents));

    assert!(!is_descendant_pid(1000, 1000, &parents));
    assert!(!is_descendant_pid(5001, 1000, &parents));
    assert!(!is_descendant_pid(9001, 1000, &parents));
    assert!(!is_descendant_pid(0, 1000, &parents));
}

#[test]
fn test_background_telemetry_sampler_multi_gpu_and_json_contract() {
    SystemHealthChecker::start_telemetry_sampler();

    // First call ensures snapshot is ready; wait briefly for warm-up tick so deltas populate
    let first = SystemHealthChecker::get_system_resources(3);
    assert!(first.success);
    assert!(first.is_real_time);
    assert!(first.sampled_at_ms > 0);
    assert!(first.engine_ram_mb > 0.0);
    assert!(first.webview_ram_mb >= 0.0);
    assert!(
        (first.process_ram_mb - (first.engine_ram_mb + first.webview_ram_mb)).abs() <= 0.2,
        "processRamMb ({}) must equal engineRamMb ({}) + webviewRamMb ({})",
        first.process_ram_mb,
        first.engine_ram_mb,
        first.webview_ram_mb
    );
    assert_eq!(first.ram_mb, first.process_ram_mb);
    assert_eq!(first.ram.fontivo_ram_mb, first.process_ram_mb);
    assert!(!first.gpus.is_empty(), "gpus list must be populated");

    for g in &first.gpus {
        println!(
            "Detected GPU: {} [vendor={}, discrete={}, usage={:.1}%, vram={:.1}/{:.1} MB, shared={:.1} MB, src={}, luid={}]",
            g.name, g.vendor, g.is_discrete, g.usage_percent, g.vram_used_mb, g.vram_total_mb, g.shared_vram_mb, g.telemetry_source, g.luid
        );
        assert!(!g.name.is_empty());
        assert!(!g.vendor.is_empty());
        assert!(!g.luid.is_empty());
        assert!((0.0..=100.0).contains(&g.usage_percent));
        assert!(g.vram_used_mb >= 0.0);
        assert!(g.vram_total_mb >= 0.0);
        assert!(matches!(
            g.telemetry_source.as_str(),
            "dxgi+pdh" | "dxgi" | "fallback"
        ));
    }

    // Verify exact camelCase JSON contract expected by React UI
    let json = serde_json::to_value(&first).expect("serialize SystemResourcesResponse");
    assert_eq!(json["isRealTime"], true);
    assert!(json["sampledAtMs"].as_u64().unwrap_or(0) > 0);
    assert!(json["engineRamMb"].as_f64().is_some());
    assert!(json["webviewRamMb"].as_f64().is_some());
    let g0 = &json["gpus"][0];
    assert!(g0["name"].is_string());
    assert!(g0["vendor"].is_string());
    assert!(g0["luid"].is_string());
    assert!(g0["isDiscrete"].is_boolean());
    assert!(g0["usagePercent"].is_number());
    assert!(g0["vramUsedMb"].is_number());
    assert!(g0["vramTotalMb"].is_number());
    assert!(g0["sharedVramMb"].is_number());
    assert!(g0["telemetrySource"].is_string());

    // Verify fast non-blocking reads (< 5ms for 10 consecutive calls from RwLock snapshot)
    let start = Instant::now();
    for _ in 0..10 {
        let r = SystemHealthChecker::get_system_resources(5);
        assert_eq!(r.active_ram_fonts, 5);
    }
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(50),
        "10 snapshot reads should complete nearly instantaneously, took {:?}",
        elapsed
    );

    // Wait briefly for the warm-up tick and confirm timestamp advances + PDH telemetry populates
    std::thread::sleep(Duration::from_millis(450));
    let warmed = SystemHealthChecker::get_system_resources(3);
    assert!(warmed.sampled_at_ms >= first.sampled_at_ms);
    for g in &warmed.gpus {
        println!(
            "Warmed GPU: {} [vendor={}, discrete={}, usage={:.1}%, vram={:.1}/{:.1} MB, shared={:.1} MB, src={}, luid={}]",
            g.name, g.vendor, g.is_discrete, g.usage_percent, g.vram_used_mb, g.vram_total_mb, g.shared_vram_mb, g.telemetry_source, g.luid
        );
    }
    println!(
        "Warmed CPU: {:.1}% ({} cores, {}), Fontivo RAM: total={:.1} MB (engine={:.1} MB + webview={:.1} MB)",
        warmed.cpu_percent, warmed.cpu_cores, warmed.cpu_model, warmed.process_ram_mb, warmed.engine_ram_mb, warmed.webview_ram_mb
    );
    for p in warmed.top_processes.iter().take(5) {
        println!(
            "Top proc: {} (pid={}) ram={:.1} MB cpu={:.1}%",
            p.name, p.pid, p.ram_mb, p.cpu_percent
        );
    }
}

#[test]
fn test_health_report_30s_cache_and_invalidation() {
    let fresh = SystemHealthChecker::get_report_with_force(111, true);
    assert_eq!(fresh.library_total, 111);

    let t0 = Instant::now();
    let cached = SystemHealthChecker::get_report(222);
    let cached_ms = t0.elapsed();
    assert_eq!(cached.library_total, 222);
    assert_eq!(cached.registered_fonts_count, fresh.registered_fonts_count);
    assert!(
        cached_ms < Duration::from_millis(50),
        "Cached health report should return almost immediately, took {:?}",
        cached_ms
    );

    SystemHealthChecker::invalidate_health_report_cache();
    let reloaded = SystemHealthChecker::get_report(333);
    assert_eq!(reloaded.library_total, 333);
}

#[test]
fn test_parallel_storage_breakdown_cache_and_buckets() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!(
        "fontivo_parallel_storage_test_{}_{}",
        std::process::id(),
        nanos
    ));
    let _ = fs::remove_dir_all(&temp_dir);

    let write_file = |rel: &str, bytes: &[u8]| {
        let p = temp_dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    };

    write_file("Fonts/Imported/a.ttf", &[1u8; 100]);
    write_file("Fonts/Custom/b.ttf", &[2u8; 200]);
    write_file("Fonts/Google/c.ttf", &[3u8; 300]);
    write_file("Fonts/Packs/d.ttf", &[4u8; 400]);
    write_file("Cache/PackArchives/arc.zip", &[5u8; 500]);
    write_file("Workspaces/ws/meta.json", &[6u8; 60]);
    write_file("Backups/b1.reg", &[7u8; 70]);
    write_file("Updates/Fontivo-Setup.exe", &[8u8; 800]);
    write_file("Downloads/exported.zip", &[9u8; 900]);

    // 1. Initial parallel scan
    let first = compute_storage_breakdown(&temp_dir, false);
    assert_eq!(first["success"], true);
    assert_eq!(first["cached"], false);
    assert!(first["scanMs"].as_u64().is_some());
    assert_eq!(first["appVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(first["updates"]["bytes"], 800);
    assert_eq!(first["updates"]["fileCount"], 1);
    assert_eq!(first["downloads"]["bytes"], 900);
    assert_eq!(first["downloads"]["fileCount"], 1);
    assert_eq!(
        first["totalBytes"],
        100 + 200 + 300 + 400 + 500 + 60 + 70 + 800 + 900
    );
    assert_eq!(first["totalFiles"], 9);

    // 2. Second call hits 30s cache
    let second = compute_storage_breakdown(&temp_dir, false);
    assert_eq!(second["cached"], true);
    assert_eq!(second["totalBytes"], first["totalBytes"]);

    // 3. Add a file and bypass cache with force=true
    write_file("Updates/patch.bin", &[0xAAu8; 250]);
    let forced = compute_storage_breakdown(&temp_dir, true);
    assert_eq!(forced["cached"], false);
    assert_eq!(forced["updates"]["bytes"], 1050);
    assert_eq!(forced["updates"]["fileCount"], 2);
    assert_eq!(forced["totalFiles"], 10);

    // 4. Explicit invalidation forces rescan on next non-force call
    invalidate_storage_cache();
    let after_invalidate = compute_storage_breakdown(&temp_dir, false);
    assert_eq!(after_invalidate["cached"], false);
    assert_eq!(after_invalidate["updates"]["bytes"], 1050);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_http_endpoints_telemetry_ram_status_health_and_storage() {
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::{Arc, RwLock};
    use Fontivo::server::api_server::ApiServer;
    use Fontivo::server::state::AppState;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!(
        "fontivo_http_telemetry_test_{}_{}",
        std::process::id(),
        nanos
    ));
    fs::create_dir_all(temp_dir.join("Updates")).unwrap();
    fs::create_dir_all(temp_dir.join("Downloads")).unwrap();
    fs::write(temp_dir.join("Updates").join("v121.exe"), [0xABu8; 321]).unwrap();
    fs::write(temp_dir.join("Downloads").join("pack.zip"), [0xCDu8; 432]).unwrap();

    let mut state = AppState::new();
    state.data_dir = temp_dir.clone();
    state.fonts.clear();
    let state_arc = Arc::new(RwLock::new(state));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    ApiServer::start(
        Arc::clone(&state_arc),
        port,
        PathBuf::from("nonexistent_dist"),
        None,
    );
    let addr = format!("127.0.0.1:{}", port);
    for _ in 0..40 {
        if std::net::TcpStream::connect(&addr).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let base = format!("http://{}", addr);

    // 1. GET /api/system/ram-status returns engineRamMb, webviewRamMb, sampledAtMs, isRealTime
    let ram_status: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/ram-status", base))
            .call()
            .expect("GET /api/system/ram-status failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ram_status["success"], true);
    assert_eq!(ram_status["isRealTime"], true);
    assert!(ram_status["sampledAtMs"].as_u64().unwrap_or(0) > 0);
    assert!(ram_status["engineRamMb"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(ram_status["webviewRamMb"].as_f64().is_some());
    assert_eq!(ram_status["ramMb"], ram_status["processRamMb"]);

    // 2. GET /api/system/resources returns Multi-GPU array + engine/webview RAM
    let resources: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/resources", base))
            .call()
            .expect("GET /api/system/resources failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(resources["success"], true);
    assert_eq!(resources["isRealTime"], true);
    assert!(resources["gpus"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert!(resources["engineRamMb"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(resources["webviewRamMb"].as_f64().is_some());

    // 3. GET /api/system/health and ?force=true
    let health1: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/health", base))
            .call()
            .expect("GET /api/system/health failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert!(health1["registeredFontsCount"].as_u64().is_some());
    let health2: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/health?force=true", base))
            .call()
            .expect("GET /api/system/health?force=true failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert!(health2["registeredFontsCount"].as_u64().is_some());

    // 4. GET /api/system/storage (miss -> cached -> force bypass)
    let st1: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/storage", base))
            .call()
            .expect("GET /api/system/storage failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(st1["success"], true);
    assert_eq!(st1["cached"], false);
    assert_eq!(st1["appVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(st1["updates"]["bytes"], 321);
    assert_eq!(st1["downloads"]["bytes"], 432);

    let st2: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/storage", base))
            .call()
            .expect("GET /api/system/storage (cached) failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(st2["cached"], true);

    let st3: serde_json::Value = serde_json::from_str(
        &ureq::get(&format!("{}/api/system/storage?force=true", base))
            .call()
            .expect("GET /api/system/storage?force=true failed")
            .into_string()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(st3["cached"], false);

    let _ = fs::remove_dir_all(&temp_dir);
}
