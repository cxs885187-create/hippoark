use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

use crate::MigrationError;
use crate::legacy_schema::{
    LegacyAssetSnapshot, LegacyInteraction, LegacyManualOverride, LegacyMemoryEntry,
    LegacyRiskEvent, LegacySubject, load_dataset,
};
use crate::report::{AudioReport, CountPair, MigrationReport, QuarantineItem};

#[derive(Default, Debug)]
pub struct InMemoryTarget {
    subjects: BTreeMap<String, String>,
    dialogue_turns: BTreeMap<String, String>,
    transcript_sources: BTreeMap<String, String>,
    recording_sources: BTreeMap<String, String>,
    transcript_revisions: BTreeMap<String, String>,
    safety_signals: BTreeMap<String, String>,
    asset_drafts: BTreeMap<String, String>,
    evidence_records: BTreeMap<String, String>,
    rebuilt_memory_items: BTreeMap<String, String>,
}

impl InMemoryTarget {
    pub fn subject_count(&self) -> usize {
        self.subjects.len()
    }

    pub fn dialogue_turn_count(&self) -> usize {
        self.dialogue_turns.len()
    }
}

#[derive(Default)]
struct InsertStats {
    duplicates_skipped: usize,
}

pub fn migrate_fixture(path: impl AsRef<Path>) -> Result<MigrationReport, MigrationError> {
    let mut target = InMemoryTarget::default();
    migrate_legacy_poc(path, &mut target)
}

pub fn migrate_legacy_poc(
    path: impl AsRef<Path>,
    target: &mut InMemoryTarget,
) -> Result<MigrationReport, MigrationError> {
    let path = path.as_ref();
    let uri = readonly_uri(path)?;
    let connection = Connection::open_with_flags(
        &uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let dataset = load_dataset(&connection)?;
    let mut report = MigrationReport {
        source_open_mode: "read_only".to_owned(),
        subjects: CountPair::source(dataset.subjects.len()),
        interactions: CountPair::source(dataset.interactions.len()),
        transcript_revisions: CountPair::source(dataset.manual_overrides.len()),
        safety_signals: CountPair::source(dataset.risk_events.len()),
        asset_drafts: CountPair::source(dataset.asset_snapshots.len()),
        ..MigrationReport::default()
    };
    let mut stats = InsertStats::default();
    let database_dir = path.parent().unwrap_or_else(|| Path::new("."));

    let subject_keys = migrate_subjects(&dataset.subjects, target, &mut stats);
    let interaction_keys = migrate_interactions(
        database_dir,
        &dataset.interactions,
        &subject_keys,
        target,
        &mut report.audio,
        &mut stats,
    )?;
    report.orphan_source_links += migrate_manual_overrides(
        &dataset.manual_overrides,
        &interaction_keys,
        target,
        &mut stats,
    );
    report.orphan_source_links +=
        migrate_risk_events(&dataset.risk_events, &interaction_keys, target, &mut stats);
    report.orphan_source_links += migrate_asset_snapshots(
        &dataset.asset_snapshots,
        &interaction_keys,
        target,
        &mut stats,
    );
    migrate_memory_entries(
        &dataset.memory_entries,
        &interaction_keys,
        target,
        &mut report,
        &mut stats,
    );

    report.subjects.target_count = target.subjects.len();
    report.interactions.target_count = target.dialogue_turns.len();
    report.transcript_revisions.target_count = target.transcript_revisions.len();
    report.safety_signals.target_count = target.safety_signals.len();
    report.asset_drafts.target_count = target.asset_drafts.len();
    report.audio.encrypted_evidence_records = target.evidence_records.len();
    report.duplicates_skipped = stats.duplicates_skipped;

    Ok(report)
}

fn migrate_subjects(
    subjects: &[LegacySubject],
    target: &mut InMemoryTarget,
    stats: &mut InsertStats,
) -> BTreeMap<String, String> {
    let mut keys = BTreeMap::new();
    for subject in subjects {
        let key = stable_key("subject", &subject.id);
        insert_once(
            &mut target.subjects,
            &key,
            target_payload_hash(&subject.id, &format!("anonymous-subject:{}", subject.id)),
            stats,
        );
        keys.insert(subject.id.clone(), key);
    }
    keys
}

fn migrate_interactions(
    database_dir: &Path,
    interactions: &[LegacyInteraction],
    subject_keys: &BTreeMap<String, String>,
    target: &mut InMemoryTarget,
    audio: &mut AudioReport,
    stats: &mut InsertStats,
) -> Result<BTreeMap<String, String>, MigrationError> {
    let mut keys = BTreeMap::new();
    for interaction in interactions {
        if !subject_keys.contains_key(&interaction.subject_id) {
            continue;
        }

        let key = stable_key("interaction", &interaction.id);
        insert_once(
            &mut target.dialogue_turns,
            &key,
            target_payload_hash(&interaction.id, &interaction.transcript),
            stats,
        );
        insert_once(
            &mut target.transcript_sources,
            &stable_key("transcript-source", &interaction.id),
            target_payload_hash(&interaction.id, &interaction.transcript),
            stats,
        );
        verify_and_store_audio(database_dir, interaction, target, audio, stats)?;
        keys.insert(interaction.id.clone(), key);
    }
    Ok(keys)
}

fn verify_and_store_audio(
    database_dir: &Path,
    interaction: &LegacyInteraction,
    target: &mut InMemoryTarget,
    audio: &mut AudioReport,
    stats: &mut InsertStats,
) -> Result<(), MigrationError> {
    let Some(audio_path) = interaction.audio_path.as_deref() else {
        return Ok(());
    };
    if audio_path.trim().is_empty() {
        return Ok(());
    }

    let resolved = database_dir.join(audio_path);
    let Ok(bytes) = fs::read(&resolved) else {
        audio.missing_files += 1;
        return Ok(());
    };
    let actual_size = bytes.len() as u64;
    if interaction
        .audio_size
        .is_some_and(|expected| expected != actual_size)
    {
        audio.size_mismatches += 1;
        return Ok(());
    }

    let actual_hash = sha256_hex(&bytes);
    if interaction
        .audio_sha256
        .as_deref()
        .is_some_and(|expected| expected != actual_hash)
    {
        audio.hash_mismatches += 1;
        return Ok(());
    }

    audio.verified_files += 1;
    insert_once(
        &mut target.recording_sources,
        &stable_key("recording-source", &interaction.id),
        target_payload_hash(&interaction.id, &actual_hash),
        stats,
    );
    insert_once(
        &mut target.evidence_records,
        &stable_key("encrypted-evidence", &interaction.id),
        target_payload_hash(&interaction.id, &actual_hash),
        stats,
    );
    Ok(())
}

fn migrate_manual_overrides(
    manual_overrides: &[LegacyManualOverride],
    interaction_keys: &BTreeMap<String, String>,
    target: &mut InMemoryTarget,
    stats: &mut InsertStats,
) -> usize {
    let mut orphan_source_links = 0;
    for revision in manual_overrides {
        if !interaction_keys.contains_key(&revision.interaction_id) {
            orphan_source_links += 1;
            continue;
        }
        insert_once(
            &mut target.transcript_revisions,
            &stable_key("transcript-revision", &revision.id),
            target_payload_hash(&revision.id, &revision.revised_text),
            stats,
        );
    }
    orphan_source_links
}

fn migrate_risk_events(
    risk_events: &[LegacyRiskEvent],
    interaction_keys: &BTreeMap<String, String>,
    target: &mut InMemoryTarget,
    stats: &mut InsertStats,
) -> usize {
    let mut orphan_source_links = 0;
    for risk in risk_events {
        if !interaction_keys.contains_key(&risk.interaction_id) {
            orphan_source_links += 1;
            continue;
        }
        insert_once(
            &mut target.safety_signals,
            &stable_key("safety-signal", &risk.id),
            target_payload_hash(&risk.id, &risk.label),
            stats,
        );
    }
    orphan_source_links
}

fn migrate_asset_snapshots(
    asset_snapshots: &[LegacyAssetSnapshot],
    interaction_keys: &BTreeMap<String, String>,
    target: &mut InMemoryTarget,
    stats: &mut InsertStats,
) -> usize {
    let mut orphan_source_links = 0;
    for asset in asset_snapshots {
        if !interaction_keys.contains_key(&asset.interaction_id) {
            orphan_source_links += 1;
            continue;
        }
        insert_once(
            &mut target.asset_drafts,
            &stable_key("asset-draft", &asset.id),
            target_payload_hash(&asset.id, &format!("{}:{}", asset.title, asset.body)),
            stats,
        );
    }
    orphan_source_links
}

fn migrate_memory_entries(
    memory_entries: &[LegacyMemoryEntry],
    interaction_keys: &BTreeMap<String, String>,
    target: &mut InMemoryTarget,
    report: &mut MigrationReport,
    stats: &mut InsertStats,
) {
    for memory in memory_entries {
        if memory
            .interaction_id
            .as_ref()
            .is_some_and(|interaction_id| interaction_keys.contains_key(interaction_id))
        {
            let key = stable_key("rebuilt-memory", &memory.id);
            insert_once(
                &mut target.rebuilt_memory_items,
                &key,
                target_payload_hash(&memory.id, &memory.body),
                stats,
            );
            continue;
        }

        report.quarantined_items.push(QuarantineItem {
            source_table: "memory_entries".to_owned(),
            source_id: memory.id.clone(),
            reason: "memory entry has no traceable source interaction".to_owned(),
        });
    }

    report.rebuilt_memory_items = target.rebuilt_memory_items.len();
}

fn insert_once(
    records: &mut BTreeMap<String, String>,
    key: &str,
    record: String,
    stats: &mut InsertStats,
) {
    if records.contains_key(key) {
        stats.duplicates_skipped += 1;
    } else {
        records.insert(key.to_owned(), record);
    }
}

fn stable_key(kind: &str, source_id: &str) -> String {
    format!(
        "mig:{}:{}",
        kind,
        &sha256_hex(format!("{kind}:{source_id}").as_bytes())[..16]
    )
}

fn readonly_uri(path: &Path) -> Result<String, MigrationError> {
    let mut normalized = path.canonicalize()?.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = normalized.strip_prefix("//?/") {
        normalized = stripped.to_owned();
    }
    let prefix = if normalized.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    Ok(format!("{prefix}{normalized}?mode=ro"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn target_payload_hash(source_id: &str, payload: &str) -> String {
    sha256_hex(format!("{source_id}:{payload}").as_bytes())
}
