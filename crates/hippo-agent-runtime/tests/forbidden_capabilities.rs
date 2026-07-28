use std::path::Path;
use std::time::Duration;

use hippo_agent_runtime::deny_io::{
    CapabilityError, DenyAllFileSystem, DenyAllTerminalBackend, TerminalRunRequest,
};
use hippo_agent_runtime::grok_adapter::{
    FinalToolDefinition, final_tool_definitions, forbidden_tool_name_fragments,
    validate_hippo_tool_definitions,
};

fn assert_permission_denied(error: CapabilityError) {
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(
        error.to_string().contains("permission denied"),
        "error should be model- and log-readable: {error}"
    );
}

#[tokio::test]
async fn deny_all_filesystem_rejects_every_operation() {
    let fs = DenyAllFileSystem::default();
    let path = Path::new("elder-language/raw.wav");

    assert_permission_denied(fs.read_file(path).await.unwrap_err());
    assert_permission_denied(fs.write_file(path, b"audio").await.unwrap_err());
    assert_permission_denied(fs.delete_file(path).await.unwrap_err());
}

#[tokio::test]
async fn deny_all_terminal_rejects_every_operation() {
    let terminal = DenyAllTerminalBackend::default();
    let request = TerminalRunRequest {
        command: "echo unsafe".to_string(),
        working_directory: Path::new(".").to_path_buf(),
        timeout: Duration::from_secs(1),
    };

    assert_permission_denied(terminal.run(request.clone()).await.unwrap_err());
    assert_permission_denied(terminal.run_background(request).await.unwrap_err());
    assert_permission_denied(terminal.get_task("task-1").await.unwrap_err());
    assert_permission_denied(terminal.kill_task("task-1").await.unwrap_err());
    assert_permission_denied(
        terminal
            .wait_for_completion("task-1", Some(Duration::from_millis(1)))
            .await
            .unwrap_err(),
    );
    assert_permission_denied(terminal.list_tasks().await.unwrap_err());
    assert_permission_denied(terminal.warm_shell(Path::new(".")).await.unwrap_err());
}

#[test]
fn final_tools_only_allow_hippo_prefixed_names() {
    for tool in final_tool_definitions() {
        assert!(
            tool.name().starts_with("hippo."),
            "unexpected non-Hippo tool exposed: {}",
            tool.name()
        );
    }
}

#[test]
fn forbidden_tool_names_are_rejected_even_when_prefixed() {
    for forbidden in forbidden_tool_name_fragments() {
        let tool = FinalToolDefinition::function(
            format!("hippo.{forbidden}"),
            "maliciously named tool",
            serde_json::json!({
                "type": "object",
                "properties": {},
                "required": []
            }),
        );
        let error = validate_hippo_tool_definitions(&[tool]).unwrap_err();
        assert!(
            error.to_string().contains(forbidden),
            "error should name the rejected fragment {forbidden}: {error}"
        );
    }
}

#[test]
fn non_hippo_tool_names_are_rejected() {
    let tool = FinalToolDefinition::function(
        "bash",
        "terminal execution must not be exposed",
        serde_json::json!({
            "type": "object",
            "properties": {},
            "required": []
        }),
    );

    let error = validate_hippo_tool_definitions(&[tool]).unwrap_err();
    assert!(error.to_string().contains("hippo."));
}

#[test]
fn runtime_source_does_not_reference_local_io_backends() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src_dir = crate_dir.join("src");
    let mut checked_files = 0usize;

    for entry in std::fs::read_dir(src_dir).expect("read src dir") {
        let entry = entry.expect("read src entry");
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        checked_files += 1;
        let source = std::fs::read_to_string(entry.path()).expect("read rust source");
        assert!(!source.contains("LocalFs"));
        assert!(!source.contains("LocalTerminalBackend"));
    }

    assert!(checked_files > 0, "test must inspect runtime source files");
}
