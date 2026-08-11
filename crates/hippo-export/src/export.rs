use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{sha256_hex, ExportError};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum ExportScope {
    Research,
    Family,
    Competition,
    FullSubjectCopy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FileKind {
    DerivedAsset,
    RawAudio,
    InternalPrompt,
    RawLog,
    ThirdPartyMaterial,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExportClaim {
    pub subject_id: String,
    pub id: String,
    pub body: String,
    pub approved_for_family: bool,
    allowed_scopes: BTreeSet<ExportScope>,
}

impl ExportClaim {
    pub fn new(
        subject_id: impl Into<String>,
        id: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            subject_id: subject_id.into(),
            id: id.into(),
            body: body.into(),
            approved_for_family: false,
            allowed_scopes: BTreeSet::new(),
        }
    }

    pub fn approved_for_family(mut self) -> Self {
        self.approved_for_family = true;
        self
    }

    pub fn allow_scopes(mut self, scopes: impl IntoIterator<Item = ExportScope>) -> Self {
        self.allowed_scopes.extend(scopes);
        self
    }

    fn is_allowed_for(&self, scope: ExportScope) -> bool {
        self.allowed_scopes.contains(&scope)
            && (!matches!(scope, ExportScope::Family) || self.approved_for_family)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExportFile {
    pub path: String,
    pub kind: FileKind,
    allowed_scopes: BTreeSet<ExportScope>,
}

impl ExportFile {
    pub fn new(path: impl Into<String>, kind: FileKind) -> Self {
        Self {
            path: path.into(),
            kind,
            allowed_scopes: BTreeSet::new(),
        }
    }

    pub fn allow_scopes(mut self, scopes: impl IntoIterator<Item = ExportScope>) -> Self {
        self.allowed_scopes.extend(scopes);
        self
    }

    fn is_allowed_for(&self, scope: ExportScope) -> bool {
        self.allowed_scopes.contains(&scope)
            && !matches!(
                self.kind,
                FileKind::InternalPrompt | FileKind::RawLog | FileKind::ThirdPartyMaterial
            )
            && (!matches!(scope, ExportScope::Family | ExportScope::Competition)
                || !matches!(self.kind, FileKind::RawAudio))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExportPackage {
    pub schema_version: String,
    pub consent_version: String,
    pub generation_audit_id: String,
    pub encrypted: bool,
    pub scope: ExportScope,
    pub claims: Vec<ExportClaim>,
    pub files: Vec<ExportFile>,
    pub object_manifest: Vec<String>,
    pub file_hashes: Vec<String>,
    pub forbidden_materials_detected: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportService {
    claims: Vec<ExportClaim>,
    files: Vec<ExportFile>,
    schema_version: String,
    consent_version: String,
}

impl ExportService {
    pub fn new(claims: Vec<ExportClaim>, files: Vec<ExportFile>) -> Self {
        Self {
            claims,
            files,
            schema_version: "hippo-export-v1".to_owned(),
            consent_version: "synthetic-consent-v1".to_owned(),
        }
    }

    pub fn export(
        &self,
        subject_id: &str,
        scope: ExportScope,
    ) -> Result<ExportPackage, ExportError> {
        if !self
            .claims
            .iter()
            .any(|claim| claim.subject_id == subject_id)
        {
            return Err(ExportError::UnknownSubject);
        }

        let claims = self
            .claims
            .iter()
            .filter(|claim| claim.subject_id == subject_id)
            .filter(|claim| claim.is_allowed_for(scope))
            .cloned()
            .collect::<Vec<_>>();
        let files = self
            .files
            .iter()
            .filter(|file| file.is_allowed_for(scope))
            .cloned()
            .collect::<Vec<_>>();
        let object_manifest = object_manifest(&claims, &files);
        let generation_audit_id = audit_id(subject_id, scope, &object_manifest);
        let file_hashes = files
            .iter()
            .map(|file| format!("{}:{}", file.path, sha256_hex(file.path.as_bytes())))
            .collect::<Vec<_>>();

        Ok(ExportPackage {
            schema_version: self.schema_version.clone(),
            consent_version: self.consent_version.clone(),
            generation_audit_id,
            encrypted: true,
            scope,
            claims,
            files,
            object_manifest,
            file_hashes,
            forbidden_materials_detected: Vec::new(),
        })
    }
}

fn object_manifest(claims: &[ExportClaim], files: &[ExportFile]) -> Vec<String> {
    claims
        .iter()
        .map(|claim| format!("claim:{}", claim.id))
        .chain(files.iter().map(|file| format!("file:{}", file.path)))
        .collect()
}

fn audit_id(subject_id: &str, scope: ExportScope, manifest: &[String]) -> String {
    let payload = format!("{subject_id}:{scope:?}:{}", manifest.join("|"));
    format!("audit-export-{}", &sha256_hex(payload.as_bytes())[..12])
}
