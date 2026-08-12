#[test]
fn committed_openapi_matches_runtime_schema() {
    let generated = hippo_field_server::openapi::document_json();
    let committed =
        std::fs::read_to_string("../../docs/api/field-v1.openapi.json").expect("committed OpenAPI");

    assert_eq!(normalize_json(&generated), normalize_json(&committed));
}

#[test]
fn openapi_documents_researcher_and_elder_security_boundaries() {
    let document: serde_json::Value =
        serde_json::from_str(&hippo_field_server::openapi::document_json()).expect("OpenAPI JSON");
    let paths = document
        .get("paths")
        .and_then(serde_json::Value::as_object)
        .expect("paths object");

    assert!(paths.contains_key("/api/v1/auth/login"));
    assert!(paths.contains_key("/api/v1/sessions/{session_id}/pairing-codes"));
    assert!(paths.contains_key("/api/v1/elder/pairings/exchange"));
    assert!(paths.contains_key("/api/v1/elder/sessions/{session_id}/status"));
    assert!(paths.contains_key("/api/v1/sessions/{session_id}/events"));

    let security_schemes = document
        .pointer("/components/securitySchemes")
        .and_then(serde_json::Value::as_object)
        .expect("security schemes");
    assert!(security_schemes.contains_key("ResearcherCookie"));
    assert!(security_schemes.contains_key("ElderPairingCookie"));
}

#[test]
fn openapi_documents_local_real_pilot_collection_paths() {
    let document: serde_json::Value =
        serde_json::from_str(&hippo_field_server::openapi::document_json()).expect("OpenAPI JSON");
    let paths = document
        .get("paths")
        .and_then(serde_json::Value::as_object)
        .expect("paths object");

    for path in [
        "/api/v1/elder/sessions/{session_id}/chunks",
        "/api/v1/elder/sessions/{session_id}/stop",
        "/api/v1/sessions/{session_id}/summary",
    ] {
        assert!(paths.contains_key(path), "missing path {path}");
    }

    for schema in [
        "CreatePairingCodeRequest",
        "ChunkManifestRequest",
        "CommitAudioChunkAck",
        "StopCollectionRequest",
        "CollectionSessionSummary",
    ] {
        assert!(
            document
                .pointer(&format!("/components/schemas/{schema}"))
                .is_some(),
            "missing schema {schema}"
        );
    }
}

#[test]
fn health_schema_matches_runtime_response_fields() {
    let document: serde_json::Value =
        serde_json::from_str(&hippo_field_server::openapi::document_json()).expect("OpenAPI JSON");
    let health_schema = document
        .pointer("/components/schemas/HealthResponse")
        .expect("HealthResponse schema");

    for field in ["status", "version", "bind_scope"] {
        assert!(
            health_schema
                .pointer(&format!("/properties/{field}"))
                .is_some(),
            "missing property {field}"
        );
        assert!(
            health_schema
                .get("required")
                .and_then(serde_json::Value::as_array)
                .expect("required array")
                .iter()
                .any(|value| value.as_str() == Some(field)),
            "missing required field {field}"
        );
    }
}

#[test]
fn auth_creation_responses_document_set_cookie_headers() {
    let document: serde_json::Value =
        serde_json::from_str(&hippo_field_server::openapi::document_json()).expect("OpenAPI JSON");
    let paths = document
        .get("paths")
        .and_then(serde_json::Value::as_object)
        .expect("paths object");

    for (path, method) in [
        ("/api/v1/auth/login", "post"),
        ("/api/v1/elder/pairings/exchange", "post"),
    ] {
        assert!(
            paths[path][method]["responses"]["200"]["headers"]
                .get("Set-Cookie")
                .is_some(),
            "missing Set-Cookie response header for {path}"
        );
    }
}

fn normalize_json(input: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(input).expect("valid JSON");
    serde_json::to_string_pretty(&value).expect("normalized JSON")
}
