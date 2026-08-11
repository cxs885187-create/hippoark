use rusqlite::Connection;

use crate::MigrationError;

#[derive(Clone, Debug)]
pub(crate) struct LegacyDataset {
    pub subjects: Vec<LegacySubject>,
    pub interactions: Vec<LegacyInteraction>,
    pub manual_overrides: Vec<LegacyManualOverride>,
    pub risk_events: Vec<LegacyRiskEvent>,
    pub asset_snapshots: Vec<LegacyAssetSnapshot>,
    pub memory_entries: Vec<LegacyMemoryEntry>,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacySubject {
    pub id: String,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacyInteraction {
    pub id: String,
    pub subject_id: String,
    pub transcript: String,
    pub audio_path: Option<String>,
    pub audio_size: Option<u64>,
    pub audio_sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacyManualOverride {
    pub id: String,
    pub interaction_id: String,
    pub revised_text: String,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacyRiskEvent {
    pub id: String,
    pub interaction_id: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacyAssetSnapshot {
    pub id: String,
    pub interaction_id: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug)]
pub(crate) struct LegacyMemoryEntry {
    pub id: String,
    pub body: String,
    pub interaction_id: Option<String>,
}

pub(crate) fn load_dataset(connection: &Connection) -> Result<LegacyDataset, MigrationError> {
    Ok(LegacyDataset {
        subjects: load_subjects(connection)?,
        interactions: load_interactions(connection)?,
        manual_overrides: load_manual_overrides(connection)?,
        risk_events: load_risk_events(connection)?,
        asset_snapshots: load_asset_snapshots(connection)?,
        memory_entries: load_memory_entries(connection)?,
    })
}

fn load_subjects(connection: &Connection) -> Result<Vec<LegacySubject>, MigrationError> {
    let mut statement = connection.prepare("SELECT id FROM subjects ORDER BY id")?;
    let rows = statement.query_map([], |row| Ok(LegacySubject { id: row.get(0)? }))?;
    collect_rows(rows)
}

fn load_interactions(connection: &Connection) -> Result<Vec<LegacyInteraction>, MigrationError> {
    let mut statement = connection.prepare(
        "SELECT id, subject_id, transcript, audio_path, audio_size, audio_sha256
         FROM interactions
         ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyInteraction {
            id: row.get(0)?,
            subject_id: row.get(1)?,
            transcript: row.get(2)?,
            audio_path: row.get(3)?,
            audio_size: row.get::<_, Option<i64>>(4)?.map(|value| value as u64),
            audio_sha256: row.get(5)?,
        })
    })?;
    collect_rows(rows)
}

fn load_manual_overrides(
    connection: &Connection,
) -> Result<Vec<LegacyManualOverride>, MigrationError> {
    let mut statement = connection.prepare(
        "SELECT id, interaction_id, revised_text
         FROM manual_overrides
         ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyManualOverride {
            id: row.get(0)?,
            interaction_id: row.get(1)?,
            revised_text: row.get(2)?,
        })
    })?;
    collect_rows(rows)
}

fn load_risk_events(connection: &Connection) -> Result<Vec<LegacyRiskEvent>, MigrationError> {
    let mut statement =
        connection.prepare("SELECT id, interaction_id, label FROM risk_events ORDER BY id")?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyRiskEvent {
            id: row.get(0)?,
            interaction_id: row.get(1)?,
            label: row.get(2)?,
        })
    })?;
    collect_rows(rows)
}

fn load_asset_snapshots(
    connection: &Connection,
) -> Result<Vec<LegacyAssetSnapshot>, MigrationError> {
    let mut statement = connection.prepare(
        "SELECT id, interaction_id, title, body
         FROM asset_snapshots
         ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyAssetSnapshot {
            id: row.get(0)?,
            interaction_id: row.get(1)?,
            title: row.get(2)?,
            body: row.get(3)?,
        })
    })?;
    collect_rows(rows)
}

fn load_memory_entries(connection: &Connection) -> Result<Vec<LegacyMemoryEntry>, MigrationError> {
    let mut statement = connection.prepare(
        "SELECT id, body, interaction_id
         FROM memory_entries
         ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyMemoryEntry {
            id: row.get(0)?,
            body: row.get(1)?,
            interaction_id: row.get(2)?,
        })
    })?;
    collect_rows(rows)
}

fn collect_rows<T>(
    rows: impl Iterator<Item = Result<T, rusqlite::Error>>,
) -> Result<Vec<T>, MigrationError> {
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(MigrationError::from)
}
