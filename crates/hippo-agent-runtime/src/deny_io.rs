use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("permission denied: {capability} is disabled for HippoArk interview runtime")]
pub struct CapabilityError {
    capability: &'static str,
}

impl CapabilityError {
    pub fn permission_denied(capability: &'static str) -> Self {
        Self { capability }
    }

    pub fn capability(&self) -> &'static str {
        self.capability
    }

    pub fn kind(&self) -> std::io::ErrorKind {
        std::io::ErrorKind::PermissionDenied
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DenyAllFileSystem;

impl DenyAllFileSystem {
    pub async fn read_file(&self, _path: &Path) -> Result<Vec<u8>, CapabilityError> {
        Err(CapabilityError::permission_denied("file read"))
    }

    pub async fn write_file(&self, _path: &Path, _data: &[u8]) -> Result<(), CapabilityError> {
        Err(CapabilityError::permission_denied("file write"))
    }

    pub async fn delete_file(&self, _path: &Path) -> Result<(), CapabilityError> {
        Err(CapabilityError::permission_denied("file delete"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRunRequest {
    pub command: String,
    pub working_directory: PathBuf,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRunResult {
    pub combined_output: String,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundHandle {
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSnapshot {
    pub task_id: String,
    pub command: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillOutcome {
    Killed,
    AlreadyExited,
    NotFound,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DenyAllTerminalBackend;

impl DenyAllTerminalBackend {
    pub async fn run(
        &self,
        _request: TerminalRunRequest,
    ) -> Result<TerminalRunResult, CapabilityError> {
        Err(CapabilityError::permission_denied("terminal run"))
    }

    pub async fn run_background(
        &self,
        _request: TerminalRunRequest,
    ) -> Result<BackgroundHandle, CapabilityError> {
        Err(CapabilityError::permission_denied(
            "terminal background run",
        ))
    }

    pub async fn get_task(&self, _task_id: &str) -> Result<Option<TaskSnapshot>, CapabilityError> {
        Err(CapabilityError::permission_denied("terminal task lookup"))
    }

    pub async fn kill_task(&self, _task_id: &str) -> Result<KillOutcome, CapabilityError> {
        Err(CapabilityError::permission_denied("terminal task kill"))
    }

    pub async fn wait_for_completion(
        &self,
        _task_id: &str,
        _timeout: Option<Duration>,
    ) -> Result<Option<TaskSnapshot>, CapabilityError> {
        Err(CapabilityError::permission_denied("terminal task wait"))
    }

    pub async fn list_tasks(&self) -> Result<Vec<TaskSnapshot>, CapabilityError> {
        Err(CapabilityError::permission_denied("terminal task list"))
    }

    pub async fn warm_shell(&self, _cwd: &Path) -> Result<(), CapabilityError> {
        Err(CapabilityError::permission_denied("terminal shell warmup"))
    }
}
