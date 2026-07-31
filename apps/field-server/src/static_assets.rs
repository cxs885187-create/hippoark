use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use axum::{
    body::Body,
    extract::OriginalUri,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

pub const FIELD_WEB_MOUNT: &str = "/";
pub const FIELD_WEB_STATIC_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../field-web/out");

pub async fn serve_field_web_asset(OriginalUri(uri): OriginalUri) -> Response {
    let path = uri.path();
    if is_api_namespace(path) {
        return StatusCode::NOT_FOUND.into_response();
    }

    let Some(relative_path) = asset_path_for_request(path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    let full_path = Path::new(FIELD_WEB_STATIC_DIR).join(relative_path);
    if !full_path.is_file() {
        return StatusCode::NOT_FOUND.into_response();
    }

    match std::fs::read(&full_path) {
        Ok(bytes) => {
            let content_type = content_type_for(&full_path);
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

fn is_api_namespace(request_path: &str) -> bool {
    let decoded = percent_decode_path(request_path).unwrap_or_else(|| request_path.to_owned());
    let normalized = decoded.replace('\\', "/");

    normalized == "/api" || normalized.starts_with("/api/")
}

fn asset_path_for_request(request_path: &str) -> Option<PathBuf> {
    let path_without_query = request_path
        .split_once('?')
        .map_or(request_path, |(path, _)| path);
    let decoded = percent_decode_path(path_without_query)?;
    let normalized = decoded.trim_start_matches('/').replace('\\', "/");

    if normalized.is_empty() {
        return Some(PathBuf::from("index.html"));
    }

    let segments = normalized.split('/').filter(|segment| !segment.is_empty());
    let mut relative = PathBuf::new();
    let mut last_segment = String::new();

    for segment in segments {
        if segment == "." || segment == ".." || segment.contains(':') || segment.contains('\0') {
            return None;
        }

        last_segment = segment.to_owned();
        relative.push(segment);
    }

    if last_segment.is_empty() {
        return Some(PathBuf::from("index.html"));
    }

    if !last_segment.contains('.') {
        relative.push("index.html");
    }

    Some(relative)
}

fn percent_decode_path(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes.get(index + 1).copied().and_then(hex_value)?;
            let low = bytes.get(index + 2).copied().and_then(hex_value)?;
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8(decoded).ok()
}

fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(OsStr::to_str) {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("html") => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use axum::{extract::OriginalUri, http::StatusCode};

    use super::{asset_path_for_request, is_api_namespace, serve_field_web_asset};

    #[test]
    fn detects_api_namespace_before_static_fallback() {
        assert!(is_api_namespace("/api"));
        assert!(is_api_namespace("/api/v1/subjects"));
        assert!(is_api_namespace("/%61pi/v1/subjects"));
        assert!(!is_api_namespace("/apiary"));
    }

    #[tokio::test]
    async fn api_namespace_never_falls_back_to_static_assets() {
        let api_root = serve_field_web_asset(OriginalUri("/api".parse().unwrap())).await;
        let api_route =
            serve_field_web_asset(OriginalUri("/api/v1/subjects".parse().unwrap())).await;

        assert_eq!(api_root.status(), StatusCode::NOT_FOUND);
        assert_eq!(api_route.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn maps_app_routes_to_static_export_files() {
        assert_eq!(asset_path_for_request("/"), Some("index.html".into()));
        assert_eq!(
            asset_path_for_request("/subjects/memory"),
            Some("subjects/memory/index.html".into())
        );
        assert_eq!(
            asset_path_for_request("/_next/static/chunk.js"),
            Some("_next/static/chunk.js".into())
        );
    }

    #[test]
    fn rejects_path_traversal() {
        assert_eq!(asset_path_for_request("/../product.toml"), None);
        assert_eq!(asset_path_for_request("/%2e%2e/product.toml"), None);
    }
}
