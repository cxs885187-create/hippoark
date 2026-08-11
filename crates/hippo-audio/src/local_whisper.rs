use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::provider::{AsrError, AsrProvider, AsrRequest, AsrResult, DataBoundary, sha256_hex};

pub const WHISPER_CLI_FILENAME: &str = "whisper-cli.exe";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalWhisperConfig {
    pub binary_dir: PathBuf,
    pub model_path: PathBuf,
    pub expected_sha256: String,
    pub language_tag: Option<String>,
}

impl LocalWhisperConfig {
    pub fn new(
        binary_dir: impl Into<PathBuf>,
        model_path: impl Into<PathBuf>,
        expected_sha256: impl Into<String>,
        language_tag: Option<String>,
    ) -> Self {
        Self {
            binary_dir: binary_dir.into(),
            model_path: model_path.into(),
            expected_sha256: expected_sha256.into(),
            language_tag,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhisperInvocation {
    pub executable: PathBuf,
    pub args: Vec<OsString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalWhisperProvider {
    config: LocalWhisperConfig,
}

impl LocalWhisperProvider {
    pub fn new(config: LocalWhisperConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &LocalWhisperConfig {
        &self.config
    }

    pub fn binary_path(&self) -> PathBuf {
        self.config.binary_dir.join(WHISPER_CLI_FILENAME)
    }

    pub fn validate_binary(&self) -> Result<PathBuf, AsrError> {
        let path = self.binary_path();
        let binary =
            fs::read(&path).map_err(|_| AsrError::LocalBinaryUnavailable { path: path.clone() })?;
        let actual = sha256_hex(&Sha256::digest(&binary));
        let expected = normalize_hex(&self.config.expected_sha256);
        if actual != expected {
            return Err(AsrError::LocalBinaryInvalid { path });
        }
        Ok(path)
    }

    pub fn build_invocation(&self, request: &AsrRequest) -> Result<WhisperInvocation, AsrError> {
        let executable = self.validate_binary()?;
        let mut args = Vec::new();
        args.push(OsString::from("--model"));
        args.push(self.config.model_path.clone().into_os_string());
        args.push(OsString::from("--input-mode"));
        args.push(OsString::from("stdin"));
        args.push(OsString::from("--request-id"));
        args.push(OsString::from(&request.recording_id));
        args.push(OsString::from("--subject-id"));
        args.push(OsString::from(&request.subject_id));
        if let Some(language_tag) = &self.config.language_tag {
            args.push(OsString::from("--language"));
            args.push(OsString::from(language_tag));
        }
        Ok(WhisperInvocation { executable, args })
    }
}

#[async_trait]
impl AsrProvider for LocalWhisperProvider {
    fn provider_id(&self) -> &'static str {
        "local-whisper"
    }

    fn data_boundary(&self) -> DataBoundary {
        DataBoundary::LocalProcess
    }

    async fn transcribe(&self, request: AsrRequest) -> Result<AsrResult, AsrError> {
        if request.audio_bytes.is_empty() {
            return Err(AsrError::InvalidRequest(
                "audio_bytes must not be empty".to_owned(),
            ));
        }

        let _invocation = self.build_invocation(&request)?;
        Err(AsrError::TransportUnavailable)
    }
}

fn normalize_hex(input: &str) -> String {
    input
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}
