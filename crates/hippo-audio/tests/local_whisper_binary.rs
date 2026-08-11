use std::fs;

use hippo_audio::{LocalWhisperConfig, LocalWhisperProvider};
use sha2::{Digest, Sha256};

#[test]
fn local_whisper_uses_fixed_binary_name_and_validates_sha256() {
    let tempdir = tempfile::tempdir().unwrap();
    let binary_path = tempdir.path().join("whisper-cli.exe");
    fs::write(&binary_path, b"hippo-whisper-binary").unwrap();

    let expected = format!("{:x}", Sha256::digest(b"hippo-whisper-binary"));
    let provider = LocalWhisperProvider::new(LocalWhisperConfig::new(
        tempdir.path(),
        tempdir.path().join("model.bin"),
        expected,
        Some("zh".to_owned()),
    ));

    assert_eq!(provider.binary_path(), binary_path);
    assert_eq!(provider.validate_binary().unwrap(), binary_path);
}
