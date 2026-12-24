use std::sync::{Arc, RwLock};
use tiny_http::{Header, Request};

use super::adobe::build_design_inspection_with_meta;
use super::common::{respond_json, respond_json_str};
use crate::scanner::AdobeScanner;
use crate::server::security::validate_design_file;
use crate::server::state::AppState;

pub fn handle_pick_folder(
    mut req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let body = super::common::read_body(&mut req);
    #[derive(serde::Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct PickFolderReq {
        #[serde(default)]
        custom_folder_name: Option<String>,
    }
    let parsed = serde_json::from_str::<PickFolderReq>(&body).unwrap_or_default();

    let folder_opt = rfd::FileDialog::new()
        .set_title("Select Font Folder to Import")
        .pick_folder();

    if let Some(folder_path) = folder_opt {
        match super::fonts_lifecycle::ingest_font_folder_into_library_with_name(
            &folder_path,
            state,
            parsed.custom_folder_name.as_deref(),
        ) {
            Ok(summary) => {
                respond_json_str(
                    req,
                    200,
                    serde_json::to_string(&summary).unwrap_or_default(),
                    cors_origin,
                    json_header,
                );
            }
            Err(err) => {
                respond_json(
                    req,
                    400,
                    serde_json::json!({ "success": false, "error": err }),
                    cors_origin,
                    json_header,
                );
            }
        }
    } else {
        respond_json(
            req,
            200,
            serde_json::json!({ "success": false, "cancelled": true }),
            cors_origin,
            json_header,
        );
    }
}

pub fn handle_pick_folder_preview(
    req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let folder_opt = rfd::FileDialog::new()
        .set_title("Select Font Folder to Import")
        .pick_folder();

    if let Some(folder_path) = folder_opt {
        match super::fonts_lifecycle::preview_font_folder(&folder_path, state) {
            Ok(preview) => {
                respond_json(req, 200, preview, cors_origin, json_header);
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
    } else {
        respond_json(
            req,
            200,
            serde_json::json!({ "success": false, "cancelled": true }),
            cors_origin,
            json_header,
        );
    }
}

pub fn handle_pick_design_file(
    req: Request,
    state: &Arc<RwLock<AppState>>,
    cors_origin: Header,
    json_header: Header,
) {
    let file_opt = rfd::FileDialog::new()
        .set_title("Select Design File to Inspect")
        .add_filter(
            "Design Files",
            &["psd", "psb", "ai", "indd", "pdf", "eps", "svg"],
        )
        .pick_file();

    if let Some(file_path) = file_opt {
        if let Err(sec_err) = validate_design_file(&file_path) {
            respond_json(
                req,
                400,
                serde_json::json!({ "success": false, "error": sec_err.to_string() }),
                cors_origin,
                json_header,
            );
            return;
        }

        // Perform disk I/O & smart PSD/PSB binary seeking OUTSIDE AppState lock
        match AdobeScanner::extract_font_names_with_meta(&file_path) {
            Ok(scan_meta) => {
                let file_name = file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                let res_obj = {
                    let st = state.read().unwrap();
                    build_design_inspection_with_meta(
                        scan_meta,
                        file_path.to_string_lossy().to_string(),
                        file_name,
                        &st,
                    )
                };
                respond_json_str(
                    req,
                    200,
                    serde_json::to_string(&res_obj).unwrap_or_default(),
                    cors_origin,
                    json_header,
                );
            }
            Err(e) => {
                respond_json(
                    req,
                    400,
                    serde_json::json!({ "success": false, "error": e }),
                    cors_origin,
                    json_header,
                );
            }
        }
    } else {
        respond_json(
            req,
            200,
            serde_json::json!({ "success": false, "cancelled": true }),
            cors_origin,
            json_header,
        );
    }
}

pub fn handle_pick_directory(req: Request, cors_origin: Header, json_header: Header) {
    let folder_opt = rfd::FileDialog::new()
        .set_title("Select Downloads Folder")
        .pick_folder();

    if let Some(folder_path) = folder_opt {
        let path_str = folder_path.to_string_lossy().to_string();
        respond_json(
            req,
            200,
            serde_json::json!({
                "success": true,
                "path": path_str,
                "folderName": folder_path.file_name().and_then(|n| n.to_str()).unwrap_or("")
            }),
            cors_origin,
            json_header,
        );
    } else {
        respond_json(
            req,
            200,
            serde_json::json!({ "success": false, "cancelled": true }),
            cors_origin,
            json_header,
        );
    }
}

pub fn handle_pick_zip(req: Request, cors_origin: Header, json_header: Header) {
    let file_opt = rfd::FileDialog::new()
        .set_title("Select Local Font Pack (.ZIP)")
        .add_filter("ZIP Archives", &["zip"])
        .pick_file();

    if let Some(file_path) = file_opt {
        let path_str = file_path.to_string_lossy().to_string();
        let file_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        respond_json(
            req,
            200,
            serde_json::json!({
                "success": true,
                "path": path_str,
                "fileName": file_name
            }),
            cors_origin,
            json_header,
        );
    } else {
        respond_json(
            req,
            200,
            serde_json::json!({ "success": false, "cancelled": true }),
            cors_origin,
            json_header,
        );
    }
}
