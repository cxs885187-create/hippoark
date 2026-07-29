use serde_json::{Value, json};

pub fn document_json() -> String {
    serde_json::to_string_pretty(&document()).expect("OpenAPI document serializes")
}

pub fn document() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "HippoArk Field API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Local-first Field Station API for supervised elder-language collection."
        },
        "servers": [
            {
                "url": "http://127.0.0.1:3210",
                "description": "Default loopback Field Server"
            }
        ],
        "paths": {
            "/api/v1/health": {
                "get": {
                    "operationId": "getHealth",
                    "summary": "Check local Field Server health",
                    "responses": {
                        "200": json_response_ref("HealthResponse")
                    }
                }
            },
            "/api/v1/auth/login": {
                "post": {
                    "operationId": "loginResearcher",
                    "summary": "Create a researcher session cookie",
                    "requestBody": json_request_ref("LoginRequest"),
                    "responses": {
                        "200": json_response_ref_with_set_cookie("LoginResponse", "Sets hippo_researcher_session"),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/subjects": {
                "get": {
                    "operationId": "listSubjects",
                    "summary": "List authorized subject summaries",
                    "security": [{ "ResearcherCookie": [] }],
                    "responses": {
                        "200": json_response_ref("SubjectsResponse"),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/sessions/{session_id}/pairing-codes": {
                "post": {
                    "operationId": "createElderPairingCode",
                    "summary": "Create a single-use elder pairing code for one session",
                    "security": [{ "ResearcherCookie": [] }],
                    "parameters": [session_id_parameter()],
                    "responses": {
                        "200": json_response_ref("PairingCodeResponse"),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/elder/pairings/exchange": {
                "post": {
                    "operationId": "exchangeElderPairingCode",
                    "summary": "Exchange a single-use pairing code for an elder session cookie",
                    "requestBody": json_request_ref("ExchangePairingRequest"),
                    "responses": {
                        "200": json_response_ref_with_set_cookie("ExchangePairingResponse", "Sets hippo_elder_pairing"),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/elder/sessions/{session_id}/status": {
                "get": {
                    "operationId": "getElderSessionStatus",
                    "summary": "Read status for the elder session bound to this cookie",
                    "security": [{ "ElderPairingCookie": [] }],
                    "parameters": [session_id_parameter()],
                    "responses": {
                        "200": json_response_ref("ElderSessionStatusResponse"),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/sessions/{session_id}/events": {
                "get": {
                    "operationId": "streamSessionEvents",
                    "summary": "Replay missed session events then stream live updates",
                    "security": [{ "ResearcherCookie": [] }],
                    "parameters": [
                        session_id_parameter(),
                        {
                            "name": "Last-Event-ID",
                            "in": "header",
                            "required": false,
                            "schema": { "type": "integer", "format": "uint64", "minimum": 0 },
                            "description": "Last delivered event_seq; server replays events after this id."
                        }
                    ],
                    "responses": {
                        "200": {
                            "description": "Server-sent event stream",
                            "content": {
                                "text/event-stream": {
                                    "schema": { "type": "string" }
                                }
                            }
                        },
                        "400": error_response(),
                        "401": error_response()
                    }
                }
            },
            "/api/v1/memory": researcher_only_placeholder("getMemoryIndex", "Check researcher access to memory views"),
            "/api/v1/exports": researcher_only_placeholder("getExportsIndex", "Check researcher access to export tools"),
            "/api/v1/recordings/raw-audio": researcher_only_placeholder("getRawAudioIndex", "Check researcher access to raw audio")
        },
        "components": {
            "securitySchemes": {
                "ResearcherCookie": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": "hippo_researcher_session"
                },
                "ElderPairingCookie": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": "hippo_elder_pairing"
                }
            },
            "schemas": schemas()
        }
    })
}

fn researcher_only_placeholder(operation_id: &str, summary: &str) -> Value {
    json!({
        "get": {
            "operationId": operation_id,
            "summary": summary,
            "security": [{ "ResearcherCookie": [] }],
            "responses": {
                "200": json_response_ref("OkResponse"),
                "401": error_response()
            }
        }
    })
}

fn session_id_parameter() -> Value {
    json!({
        "name": "session_id",
        "in": "path",
        "required": true,
        "schema": {
            "type": "string",
            "minLength": 1
        }
    })
}

fn json_request_ref(schema_name: &str) -> Value {
    json!({
        "required": true,
        "content": {
            "application/json": {
                "schema": schema_ref(schema_name)
            }
        }
    })
}

fn json_response_ref(schema_name: &str) -> Value {
    json!({
        "description": "OK",
        "content": {
            "application/json": {
                "schema": schema_ref(schema_name)
            }
        }
    })
}

fn json_response_ref_with_set_cookie(schema_name: &str, description: &str) -> Value {
    let mut response = json_response_ref(schema_name);
    response["headers"] = json!({
        "Set-Cookie": {
            "description": description,
            "schema": {
                "type": "string"
            }
        }
    });
    response
}

fn error_response() -> Value {
    json!({
        "description": "Request failed",
        "content": {
            "application/json": {
                "schema": schema_ref("ErrorBody")
            }
        }
    })
}

fn schema_ref(schema_name: &str) -> Value {
    json!({ "$ref": format!("#/components/schemas/{schema_name}") })
}

fn schemas() -> Value {
    json!({
        "HealthResponse": object_schema(
            [
                ("status", json!({ "type": "string", "enum": ["ok"] })),
                ("version", string_schema()),
                ("bind_scope", json!({ "type": "string", "enum": ["local"] }))
            ],
            ["status", "version", "bind_scope"]
        ),
        "LoginRequest": object_schema(
            [
                ("researcher_id", string_schema()),
                ("password", string_schema())
            ],
            ["researcher_id", "password"]
        ),
        "LoginResponse": object_schema(
            [
                ("ok", boolean_schema()),
                ("researcher_id", string_schema())
            ],
            ["ok", "researcher_id"]
        ),
        "SubjectSummary": object_schema(
            [
                ("subject_id", string_schema()),
                ("display_code", string_schema())
            ],
            ["subject_id", "display_code"]
        ),
        "SubjectsResponse": object_schema(
            [("subjects", json!({
                "type": "array",
                "items": schema_ref("SubjectSummary")
            }))],
            ["subjects"]
        ),
        "PairingCodeResponse": object_schema(
            [("pairing_code", string_schema())],
            ["pairing_code"]
        ),
        "ExchangePairingRequest": object_schema(
            [("pairing_code", string_schema())],
            ["pairing_code"]
        ),
        "ExchangePairingResponse": object_schema(
            [("ok", boolean_schema())],
            ["ok"]
        ),
        "ElderSessionStatusResponse": object_schema(
            [
                ("session_id", string_schema()),
                ("paired", boolean_schema())
            ],
            ["session_id", "paired"]
        ),
        "OkResponse": object_schema(
            [("ok", boolean_schema())],
            ["ok"]
        ),
        "ErrorBody": object_schema(
            [
                ("code", string_schema()),
                ("message_zh", string_schema()),
                ("request_id", string_schema()),
                ("retryable", boolean_schema()),
                ("field_errors", json!({
                    "type": "array",
                    "items": string_schema()
                }))
            ],
            ["code", "message_zh", "request_id", "retryable", "field_errors"]
        )
    })
}

fn object_schema<const PROPERTY_COUNT: usize, const REQUIRED_COUNT: usize>(
    properties: [(&str, Value); PROPERTY_COUNT],
    required: [&str; REQUIRED_COUNT],
) -> Value {
    let properties = properties
        .into_iter()
        .map(|(name, schema)| (name.to_string(), schema))
        .collect::<serde_json::Map<_, _>>();
    let required = required.into_iter().map(str::to_string).collect::<Vec<_>>();
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
        "required": required
    })
}

fn string_schema() -> Value {
    json!({ "type": "string" })
}

fn boolean_schema() -> Value {
    json!({ "type": "boolean" })
}
