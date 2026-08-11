use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub fn legacy_fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/legacy-poc.db")
        .clean()
}

pub fn sha256_file(path: &Path) -> String {
    let bytes = fs::read(path).expect("fixture file should be readable");
    format!("{:x}", Sha256::digest(bytes))
}

trait CleanPath {
    fn clean(self) -> PathBuf;
}

impl CleanPath for PathBuf {
    fn clean(self) -> PathBuf {
        let mut cleaned = PathBuf::new();
        for component in self.components() {
            match component {
                std::path::Component::ParentDir => {
                    cleaned.pop();
                }
                other => cleaned.push(other.as_os_str()),
            }
        }
        cleaned
    }
}
