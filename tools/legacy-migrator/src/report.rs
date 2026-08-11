use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::MigrationError;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MigrationReport {
    pub source_open_mode: String,
    pub subjects: CountPair,
    pub interactions: CountPair,
    pub transcript_revisions: CountPair,
    pub safety_signals: CountPair,
    pub asset_drafts: CountPair,
    pub audio: AudioReport,
    pub orphan_source_links: usize,
    pub duplicates_skipped: usize,
    pub rebuilt_memory_items: usize,
    pub quarantined_items: Vec<QuarantineItem>,
}

impl MigrationReport {
    pub fn blocking_issue_count(&self) -> usize {
        self.audio.missing_files
            + self.audio.size_mismatches
            + self.audio.hash_mismatches
            + self.orphan_source_links
            + self.count_mismatch_count()
    }

    pub fn total_target_records(&self) -> usize {
        self.subjects.target_count
            + self.interactions.target_count
            + self.transcript_revisions.target_count
            + self.safety_signals.target_count
            + self.asset_drafts.target_count
            + self.audio.encrypted_evidence_records
            + self.rebuilt_memory_items
    }

    fn count_mismatch_count(&self) -> usize {
        [
            self.subjects.has_mismatch(),
            self.interactions.has_mismatch(),
            self.transcript_revisions.has_mismatch(),
            self.safety_signals.has_mismatch(),
            self.asset_drafts.has_mismatch(),
        ]
        .into_iter()
        .filter(|has_mismatch| *has_mismatch)
        .count()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CountPair {
    pub source_count: usize,
    pub target_count: usize,
}

impl CountPair {
    pub fn source(source_count: usize) -> Self {
        Self {
            source_count,
            target_count: 0,
        }
    }

    fn has_mismatch(&self) -> bool {
        self.source_count != self.target_count
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AudioReport {
    pub verified_files: usize,
    pub missing_files: usize,
    pub size_mismatches: usize,
    pub hash_mismatches: usize,
    pub encrypted_evidence_records: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct QuarantineItem {
    pub source_table: String,
    pub source_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReportFiles {
    pub json_path: PathBuf,
    pub markdown_path: PathBuf,
}

pub fn write_reports(
    report: &MigrationReport,
    output_dir: impl AsRef<Path>,
) -> Result<ReportFiles, MigrationError> {
    let output_dir = output_dir.as_ref();
    fs::create_dir_all(output_dir)?;
    let json_path = output_dir.join("migration-report.json");
    let markdown_path = output_dir.join("migration-report.md");

    fs::write(&json_path, serde_json::to_string_pretty(report)?)?;
    fs::write(&markdown_path, render_markdown(report))?;

    Ok(ReportFiles {
        json_path,
        markdown_path,
    })
}

fn render_markdown(report: &MigrationReport) -> String {
    format!(
        "\
# 迁移核对报告

- source open mode: {source_open_mode}
- subjects: {source_subjects} -> {target_subjects}
- interactions: {source_interactions} -> {target_interactions}
- transcript revisions: {source_revisions} -> {target_revisions}
- safety signals: {source_signals} -> {target_signals}
- low-confidence asset drafts: {source_assets} -> {target_assets}
- verified audio: {verified_audio}
- missing audio: {missing_audio}
- audio size mismatches: {size_mismatches}
- audio hash mismatches: {hash_mismatches}
- orphan source links: {orphan_links}
- duplicates skipped: {duplicates_skipped}
- rebuilt memory items: {rebuilt_memory}
- quarantined items: {quarantined}
- blocking issues: {blocking_issues}
",
        source_open_mode = report.source_open_mode,
        source_subjects = report.subjects.source_count,
        target_subjects = report.subjects.target_count,
        source_interactions = report.interactions.source_count,
        target_interactions = report.interactions.target_count,
        source_revisions = report.transcript_revisions.source_count,
        target_revisions = report.transcript_revisions.target_count,
        source_signals = report.safety_signals.source_count,
        target_signals = report.safety_signals.target_count,
        source_assets = report.asset_drafts.source_count,
        target_assets = report.asset_drafts.target_count,
        verified_audio = report.audio.verified_files,
        missing_audio = report.audio.missing_files,
        size_mismatches = report.audio.size_mismatches,
        hash_mismatches = report.audio.hash_mismatches,
        orphan_links = report.orphan_source_links,
        duplicates_skipped = report.duplicates_skipped,
        rebuilt_memory = report.rebuilt_memory_items,
        quarantined = report.quarantined_items.len(),
        blocking_issues = report.blocking_issue_count(),
    )
}
