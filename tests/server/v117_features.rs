use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use Fontivo::server::api_server::ApiServer;
use Fontivo::server::state::AppState;

fn allocate_free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn resp_json(resp: ureq::Response) -> serde_json::Value {
    let text = resp.into_string().expect("failed to read response body");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid JSON '{}': {}", text, e))
}

fn make_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{}_{}_{}", prefix, std::process::id(), nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_isolated_server(temp_data: &Path) -> (String, Arc<RwLock<AppState>>) {
    let mut state = AppState::new();
    state.data_dir = temp_data.to_path_buf();
    state.fonts.clear();
    state.active_font_ids.clear();
    state.collections.clear();
    state.ensure_directory_layout();

    let port = allocate_free_port();
    let state_arc = Arc::new(RwLock::new(state));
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
        std::thread::sleep(Duration::from_millis(50));
    }
    (format!("http://127.0.0.1:{}", port), state_arc)
}

#[test]
fn test_open_url_rejects_invalid_schemes_and_shell_injection() {
    let temp_data = make_temp_dir("fontivo_v117_open_url_reject");
    let (base, _state) = start_isolated_server(&temp_data);

    let invalid_urls = [
        "javascript:alert(1)",
        "file:///C:/Windows/System32/calc.exe",
        "cmd:/c calc.exe",
        "https://example.com & calc.exe",
        "https://example.com|calc.exe",
        "https://example.com<script>",
        "https://example.com>out.txt",
        "https://example.com^calc",
        "https://example.com\"foo",
        "https://example.com'foo",
        "https://example.com foo",
        "https://example.com\nfoo",
        "https://",
        "",
    ];

    for bad_url in invalid_urls {
        let res = ureq::post(&format!("{}/api/system/open-url", base))
            .set("Content-Type", "application/json")
            .send_string(&serde_json::json!({ "url": bad_url }).to_string());
        match res {
            Err(ureq::Error::Status(400, resp)) => {
                let body = resp_json(resp);
                assert_eq!(body["success"], false, "expected failure for {}", bad_url);
            }
            other => panic!("expected 400 for '{}', got {:?}", bad_url, other),
        }
    }

    let _ = fs::remove_dir_all(&temp_data);
}

#[test]
fn test_open_url_allows_valid_https_url() {
    let temp_data = make_temp_dir("fontivo_v117_open_url_allow");
    let (base, _state) = start_isolated_server(&temp_data);

    let target = "https://ahmed-fahmy.engineer/";
    let resp = ureq::post(&format!("{}/api/system/open-url", base))
        .set("Content-Type", "application/json")
        .send_string(&serde_json::json!({ "url": target }).to_string())
        .expect("POST /api/system/open-url should succeed for valid https URL");

    assert_eq!(resp.status(), 200);
    let body = resp_json(resp);
    assert_eq!(body["success"], true);
    assert_eq!(body["url"], target);

    let _ = fs::remove_dir_all(&temp_data);
}

#[test]
fn test_catalog_batch_activate_install_uninstall_endpoints() {
    use Fontivo::server::state::FontRecord;

    let temp_data = make_temp_dir("fontivo_v119_catalog_batch");
    let (base, state) = start_isolated_server(&temp_data);

    // Seed a protected Windows system font — catalog batch endpoints must strictly ignore it.
    {
        let mut st = state.write().unwrap();
        st.fonts.push(FontRecord {
            id: 1,
            name: "Arial".to_string(),
            path: r"C:\Windows\Fonts\arial.ttf".to_string(),
            category: "Sans-Serif".to_string(),
            sub_category: None,
            family: Some("Arial".to_string()),
            format: "TTF".to_string(),
            size: 1024,
            is_arabic: false,
            is_latin: true,
            is_bilingual: false,
            is_variable: false,
            weight: 400,
            source: "system".to_string(),
            is_active: true,
            is_favorite: false,
            display_name: Some("Arial".to_string()),
            style: Some("Regular".to_string()),
            post_script_name: Some("ArialMT".to_string()),
            glyph_count: Some(500),
            has_tashkeel: false,
            has_extended_arabic: false,
            has_arabic_numerals: false,
            has_western_numerals: true,
            is_local: true,
        });
    }

    for endpoint in [
        "/api/catalog/activate-all",
        "/api/catalog/install-all",
        "/api/catalog/uninstall-all",
    ] {
        let resp = ureq::post(&format!("{}{}", base, endpoint))
            .call()
            .unwrap_or_else(|e| panic!("POST {} failed: {:?}", endpoint, e));
        assert_eq!(resp.status(), 200);
        let body = resp_json(resp);
        assert_eq!(body["success"], true);
        assert_eq!(
            body["totalPackFonts"], 0,
            "{} must ignore system fonts",
            endpoint
        );
    }

    // Seed a non-existent Cloud Pack font record; uninstall-all should safely classify it
    // as notInstalled (never failing or touching system fonts) and clear active state.
    {
        let mut st = state.write().unwrap();
        st.fonts.push(FontRecord {
            id: 2,
            name: "FontivoTestPackFont-Regular".to_string(),
            path: temp_data
                .join("Fonts")
                .join("Packs")
                .join("pack-001")
                .join("FontivoTestPackFont-Regular.ttf")
                .to_string_lossy()
                .to_string(),
            category: "Arabic".to_string(),
            sub_category: Some("pack-001".to_string()),
            family: Some("Fontivo Test Pack Font".to_string()),
            format: "TTF".to_string(),
            size: 2048,
            is_arabic: true,
            is_latin: true,
            is_bilingual: true,
            is_variable: false,
            weight: 400,
            source: "cloud".to_string(),
            is_active: true,
            is_favorite: false,
            display_name: Some("Fontivo Test Pack Font".to_string()),
            style: Some("Regular".to_string()),
            post_script_name: Some("FontivoTestPackFont-Regular".to_string()),
            glyph_count: Some(420),
            has_tashkeel: true,
            has_extended_arabic: false,
            has_arabic_numerals: true,
            has_western_numerals: true,
            is_local: true,
        });
        st.active_font_ids.insert(2);
    }

    let uninst = resp_json(
        ureq::post(&format!("{}/api/catalog/uninstall-all", base))
            .call()
            .expect("POST /api/catalog/uninstall-all should succeed"),
    );
    assert_eq!(uninst["success"], true);
    assert_eq!(uninst["totalPackFonts"], 1);
    assert_eq!(uninst["uninstalledCount"], 0);
    assert_eq!(uninst["notInstalledCount"], 1);
    assert_eq!(uninst["failedCount"], 0);

    {
        let st = state.read().unwrap();
        assert!(!st.active_font_ids.contains(&2));
        assert!(!st.fonts.iter().find(|f| f.id == 2).unwrap().is_active);
        // System font remains completely untouched
        assert!(st.fonts.iter().find(|f| f.id == 1).unwrap().is_active);
    }

    let _ = fs::remove_dir_all(&temp_data);
}

#[test]
fn test_async_batch_jobs_lifecycle_and_multithreaded_api_concurrency() {
    let temp_data = make_temp_dir("fontivo_v120_batch_jobs");
    let (base, _state) = start_isolated_server(&temp_data);

    // 1. Unknown batch job returns 404
    let missing = ureq::get(&format!("{}/api/batch-jobs/does-not-exist", base)).call();
    match missing {
        Err(ureq::Error::Status(404, _)) => {}
        other => panic!("expected 404 for unknown batch job, got {:?}", other),
    }

    // 2. Async catalog install with empty library immediately returns a completed job
    let resp = resp_json(
        ureq::post(&format!("{}/api/catalog/install-all", base))
            .set("Content-Type", "application/json")
            .send_string(&serde_json::json!({ "async": true, "scope": "system" }).to_string())
            .expect("POST /api/catalog/install-all async should succeed"),
    );
    assert_eq!(resp["success"], true);
    assert_eq!(resp["async"], true);
    let job_id = resp["jobId"]
        .as_str()
        .expect("async response must include jobId")
        .to_string();
    assert!(job_id.starts_with("batch-install_all_system-"));

    let status_resp = resp_json(
        ureq::get(&format!("{}/api/batch-jobs/{}", base, job_id))
            .call()
            .expect("GET /api/batch-jobs/<id> should succeed"),
    );
    assert_eq!(status_resp["success"], true);
    assert_eq!(status_resp["job"]["jobId"], job_id);
    assert_eq!(status_resp["job"]["status"], "completed");
    assert_eq!(status_resp["job"]["percent"], 100);

    // 3. Batch jobs appear in both /api/batch-jobs and unified /api/system/operations
    let list_resp = resp_json(
        ureq::get(&format!("{}/api/batch-jobs", base))
            .call()
            .expect("GET /api/batch-jobs should succeed"),
    );
    assert_eq!(list_resp["success"], true);
    assert!(list_resp["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|j| j["jobId"] == job_id));

    let ops_resp = resp_json(
        ureq::get(&format!("{}/api/system/operations", base))
            .call()
            .expect("GET /api/system/operations should succeed"),
    );
    assert!(ops_resp["operations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["id"] == job_id));

    // 4. Multi-threaded API pool handles parallel requests cleanly without blocking
    let mut handles = Vec::new();
    for _ in 0..8 {
        let base_c = base.clone();
        handles.push(std::thread::spawn(move || {
            let r = ureq::get(&format!("{}/api/batch-jobs", base_c))
                .call()
                .expect("concurrent GET /api/batch-jobs must succeed");
            assert_eq!(r.status(), 200);
        }));
    }
    for h in handles {
        h.join().expect("worker thread panicked");
    }

    // 5. Async catalog uninstall & activate endpoints return valid batch jobs
    for ep in ["/api/catalog/uninstall-all", "/api/catalog/activate-all"] {
        let r = resp_json(
            ureq::post(&format!("{}{}", base, ep))
                .set("Content-Type", "application/json")
                .send_string(&serde_json::json!({ "async": true }).to_string())
                .unwrap_or_else(|e| panic!("POST {} async failed: {:?}", ep, e)),
        );
        assert_eq!(r["success"], true);
        assert_eq!(r["async"], true);
        assert!(r["jobId"].as_str().is_some());
    }

    let _ = fs::remove_dir_all(&temp_data);
}

#[test]
fn test_v122_essential_designer_windows_fonts_and_adobe_in_ram_http_contracts() {
    use Fontivo::server::state::FontRecord;

    let temp_data = make_temp_dir("fontivo_v122_http_contracts");
    let (base, state) = start_isolated_server(&temp_data);

    // 1. GET /api/system/windows-fonts includes `isEssentialCreative`
    let win_fonts = resp_json(
        ureq::get(&format!("{}/api/system/windows-fonts", base))
            .call()
            .expect("GET /api/system/windows-fonts should succeed"),
    );
    let win_arr = win_fonts.as_array().expect("windows-fonts array");
    assert!(!win_arr.is_empty());
    assert!(
        win_arr[0].get("isEssentialCreative").is_some(),
        "GET /api/system/windows-fonts items must include isEssentialCreative"
    );

    // 2. GET /api/system/essential-designer includes pre-install source breakdown counts
    let ed = resp_json(
        ureq::get(&format!("{}/api/system/essential-designer", base))
            .call()
            .expect("GET /api/system/essential-designer should succeed"),
    );
    assert_eq!(ed["success"], true);
    let total_fams = ed["totalCatalogFamilies"].as_u64().unwrap();
    let inst_fams = ed["installedFamiliesCount"].as_u64().unwrap();
    let local_only = ed["localOnlyFamiliesCount"].as_u64().unwrap();
    let google_dl = ed["googleDownloadFamiliesCount"].as_u64().unwrap();
    assert_eq!(total_fams, 139);
    assert_eq!(inst_fams + local_only + google_dl, total_fams);

    for cat in ed["categories"].as_array().unwrap() {
        let cf = cat["familyCount"].as_u64().unwrap();
        let ci = cat["installedFamiliesCount"].as_u64().unwrap();
        let cl = cat["localOnlyFamiliesCount"].as_u64().unwrap();
        let cg = cat["googleDownloadFamiliesCount"].as_u64().unwrap();
        assert_eq!(ci + cl + cg, cf);
    }

    // 3. Adobe pending-activations & resolve_fonts_four_tier keep system fonts inRam=false
    {
        let mut st = state.write().unwrap();
        st.fonts.push(FontRecord {
            id: 101,
            name: "Gabriola".to_string(),
            path: r"C:\Windows\Fonts\Gabriola.ttf".to_string(),
            category: "02 - English Fonts".to_string(),
            sub_category: Some("Windows System Fonts".to_string()),
            family: Some("Gabriola".to_string()),
            format: "TTF".to_string(),
            size: 1024,
            is_arabic: false,
            is_latin: true,
            is_bilingual: false,
            is_variable: false,
            weight: 400,
            source: "system".to_string(),
            is_active: false,
            is_favorite: false,
            display_name: Some("Gabriola".to_string()),
            style: Some("Regular".to_string()),
            post_script_name: Some("Gabriola".to_string()),
            glyph_count: Some(500),
            has_tashkeel: false,
            has_extended_arabic: false,
            has_arabic_numerals: false,
            has_western_numerals: true,
            is_local: true,
        });
        st.fonts.push(FontRecord {
            id: 102,
            name: "StudioActive-Regular.ttf".to_string(),
            path: temp_data.join("StudioActive-Regular.ttf").to_string_lossy().to_string(),
            category: "02 - English Fonts".to_string(),
            sub_category: None,
            family: Some("Studio Active".to_string()),
            format: "TTF".to_string(),
            size: 1024,
            is_arabic: false,
            is_latin: true,
            is_bilingual: false,
            is_variable: false,
            weight: 400,
            source: "local".to_string(),
            is_active: true,
            is_favorite: false,
            display_name: Some("Studio Active Regular".to_string()),
            style: Some("Regular".to_string()),
            post_script_name: Some("StudioActive-Regular".to_string()),
            glyph_count: Some(500),
            has_tashkeel: false,
            has_extended_arabic: false,
            has_arabic_numerals: false,
            has_western_numerals: true,
            is_local: true,
        });
        st.active_font_ids.insert(102);

        let gmap = std::collections::HashMap::new();
        let (resolved, counts) = Fontivo::server::routes::adobe::resolve_fonts_four_tier(
            &[
                "Gabriola".to_string(),
                "StudioActive-Regular".to_string(),
            ],
            &st,
            &gmap,
        );
        assert_eq!(counts.system, 1);
        assert_eq!(counts.local, 1);
        assert_eq!(counts.in_ram, 1);
        assert_eq!(resolved[0].status, "system");
        assert!(!resolved[0].in_ram);
        assert_eq!(resolved[1].status, "local");
        assert!(resolved[1].in_ram);
    }

    // 4. Optional live verification on real user PSD if present locally
    let real_psd = Path::new(r"C:\Users\ahmed\Downloads\Members certificate 2.psd");
    if real_psd.is_file() {
        let meta = Fontivo::scanner::adobe_scanner::AdobeScanner::extract_font_names_with_meta(
            real_psd,
        )
        .expect("real PSD should scan cleanly");
        assert!(!meta.fonts.is_empty());
        let st = state.read().unwrap();
        let gmap = std::collections::HashMap::new();
        let (resolved, counts) =
            Fontivo::server::routes::adobe::resolve_fonts_four_tier(&meta.fonts, &st, &gmap);
        if let Some(gab) = resolved
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case("Gabriola"))
        {
            assert_eq!(gab.status, "system");
            assert!(
                !gab.in_ram,
                "Gabriola Windows system font in real PSD must never report inRam = true"
            );
            assert_eq!(counts.in_ram, 0);
        }
    }

    let _ = fs::remove_dir_all(&temp_data);
}
