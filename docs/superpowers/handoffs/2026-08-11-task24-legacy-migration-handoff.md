# Task 24 Handoff — 旧 POC 数据迁移和核对报告

Date: 2026-08-11
Worktree: `C:/Users/Cxs07/.config/superpowers/worktrees/hippo_ark_poc/field-station-v1`
Branch: `codex/field-station-v1`

## Commits

- Base before Task 24: `498ea66 docs: add task 23 handoff summary`
- Task 24 feature commit: `757fcba1555268256805a657d48856264e9212ff feat: add reconciled POC migration`

## Implemented scope

Task 24 adds a minimal but auditable legacy POC migration tool:

- Workspace
  - Adds `tools/*` to the Rust workspace so `cargo test -p legacy-migrator` works from repo root.
  - Adds precise `.gitignore` exceptions only for the synthetic Task 24 fixture:
    - `fixtures/synthetic/legacy-poc.db`
    - `fixtures/synthetic/audio/legacy-turn-1.wav`
- `tools/legacy-migrator`
  - Opens legacy SQLite through a read-only URI.
  - Maps old `Subject` to anonymous subject records with stable migration keys.
  - Maps old `Interaction` to dialogue turn plus transcript/recording source records.
  - Verifies audio size and SHA-256 before adding an evidence-side record.
  - Maps manual overrides to transcript revisions.
  - Maps risk events to safety signals.
  - Maps asset snapshots to low-confidence asset drafts.
  - Rebuilds traceable memory entries from source interactions.
  - Sends untraceable memory entries to a quarantine report instead of treating Memory as authoritative fact.
  - Re-running the migration against the same target skips duplicates through stable keys.
  - Generates both JSON and Markdown reconciliation reports.
  - CLI exits non-zero when blocking issues exist.
- Synthetic fixture
  - Adds `fixtures/synthetic/legacy-poc.db`, containing only synthetic rows.
  - Adds `fixtures/synthetic/audio/legacy-turn-1.wav`, containing only synthetic bytes for hash/size verification.
- Mapping documentation
  - Adds `docs/migration/legacy-field-mapping.md`.

## TDD record

- Initial red:
  - `cargo test -p legacy-migrator`
  - Failed as expected: package `legacy-migrator` did not exist.
- After adding the package, first implementation test run hit an environment issue:
  - `rusqlite.workspace` pulled the workspace SQLCipher/OpenSSL feature set.
  - OpenSSL source build required `perl`, which is not installed in this Windows environment.
  - Resolution: `legacy-migrator` uses plain `rusqlite = { version = "0.37.0", features = ["bundled"] }` because it only needs to read the old unencrypted POC SQLite fixture. Encrypted evidence storage remains an output-side abstraction here; Task 25 handles encrypted backup/recovery.
- Second red:
  - Tests compiled and failed because `fixtures/synthetic/legacy-poc.db` did not exist.
- Green:
  - Added the synthetic old DB and synthetic audio fixture.
  - `cargo test -p legacy-migrator` passed.

## Verification gates

Fresh gates run for Task 24:

- `C:/Users/Cxs07/.rustup/toolchains/1.88.0-x86_64-pc-windows-msvc/bin/rustfmt.exe --check tools/legacy-migrator/src/lib.rs tools/legacy-migrator/src/main.rs tools/legacy-migrator/src/legacy_schema.rs tools/legacy-migrator/src/mapping.rs tools/legacy-migrator/src/report.rs tools/legacy-migrator/tests/migration_reconciliation.rs tools/legacy-migrator/tests/support/mod.rs`
  - Passed.
- `C:/Users/Cxs07/.rustup/toolchains/1.88.0-x86_64-pc-windows-msvc/bin/cargo.exe test -p legacy-migrator`
  - Passed: 4/4 integration tests.
- `C:/Users/Cxs07/.rustup/toolchains/1.88.0-x86_64-pc-windows-msvc/bin/cargo.exe test -p legacy-migrator -p hippo-assets -p hippo-analytics`
  - Passed.
  - `legacy-migrator`: 4 integration tests.
  - `hippo-assets`: 5 integration tests.
  - `hippo-analytics`: 4 integration tests.
  - Doctests passed.
- CLI smoke test, good fixture:
  - `cargo run -p legacy-migrator -- fixtures/synthetic/legacy-poc.db target/legacy-migrator-final-ok`
  - Exit 0; reports written; blocking issues 0.
- CLI smoke test, missing-audio copy:
  - Copied the DB into a unique `target/legacy-migrator-final-missing-audio-*` directory without its audio folder.
  - `cargo run -p legacy-migrator -- <copied-db> <reports-dir>`
  - Underlying binary exited 1 with blocking issues 1, as expected.
- `git diff --check`
  - Passed. Windows LF/CRLF warnings only.
- `git diff --cached --check`
  - Passed before commit.
- Data safety:
  - New Task 24 text files scanned clean for local paths, phone/ID/address-like patterns, diagnostic phrases, and real elder data markers.
  - Synthetic DB dump contains only `legacy-subject-a`, `interaction-1`, and English `Synthetic ...` fixture text.
  - Synthetic audio SHA-256: `3632c6103f50fded3d84cfd11a1020c6884644c653a4d28cc2ef92a3baa4fa55`.

## Unresolved issues

No blocking Task 24 issues.

Minor note for future work:

- The migration target is currently an in-memory reconciliation target with an evidence-side record abstraction. That is intentional for Task 24. Real encrypted backup, restore, and active data pointer switching belong to Task 25.

## Important constraints to preserve

- Continue in linked worktree:
  - `C:/Users/Cxs07/.config/superpowers/worktrees/hippo_ark_poc/field-station-v1`
- Do not touch the dirty root repo:
  - `C:/Users/Cxs07/Desktop/hippo_ark_poc`
- Do not put real POC `.db`, `.wav`, audio, transcripts, names, addresses, phone numbers, IDs, screenshots, or logs into Git.
- Keep the `.gitignore` exceptions precise. Do not broaden them beyond the synthetic fixture files.
- Legacy Memory entries are not source facts. Rebuild only from traceable source interactions; quarantine everything untraceable.

## Next task: Task 25 exact plan segment

Task 25 in `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` is:

`Task 25: 实现授权导出、整站撤回、备份与恢复`

Planned files:

- Create `crates/hippo-export/Cargo.toml`
- Create `crates/hippo-export/src/lib.rs`
- Create `crates/hippo-export/src/export.rs`
- Create `crates/hippo-export/src/withdrawal.rs`
- Create `crates/hippo-export/src/backup.rs`
- Create `crates/hippo-export/src/restore.rs`
- Create `apps/field-web/src/app/data/page.tsx`
- Create `apps/field-web/src/features/data/export-panel.tsx`
- Create `apps/field-web/src/features/data/backup-panel.tsx`
- Test `crates/hippo-export/tests/support/mod.rs`
- Test `crates/hippo-export/tests/authorized_export.rs`
- Test `crates/hippo-export/tests/backup_restore.rs`

Required Task 25 steps:

1. Write authorized export and restore tests.
   - Family export must contain only family-approved claims.
   - Family export must not include raw audio.
   - Encrypted backup restore must restore ledger integrity and rebuild Memory.
2. Run `cargo test -p hippo-export`.
   - Expected first result: fail, because export and backup crate does not exist.
3. Implement purpose-authorized export.
   - Research, family, competition, and full subject copy use different allowlists.
   - Export package includes schema version, consent version, object manifest, file hashes, and generation audit ID.
   - Default export is encrypted.
   - API keys, internal prompts, raw logs, and unauthorized third-party information must not enter the package.
4. Implement whole-site withdrawal orchestration.
   - Order: freeze external access, retract fact objects, remove evidence files, clear Memory/indexes, rebuild Scene/Persona, revoke export packages, scan cache/logs, write completion record without body text.
   - Any substep failure keeps the subject invisible and moves to manual remediation.
5. Implement backup and restore.
   - Backup uses encrypted archive.
   - Backup includes `hippo.db` consistent snapshot, evidence files, manifest, version, and hashes.
   - `memory.db` may be omitted and rebuilt after restore.
   - Restore writes to a new directory and verifies it before switching the active data pointer.
6. Run `cargo test -p hippo-export`.
   - Expected final result: pass.
7. Commit.
   - `git add crates/hippo-export apps/field-web/src/app/data apps/field-web/src/features/data`
   - `git commit -m "feat: add authorized export and recovery"`
