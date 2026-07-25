# Task 4 Package C Quality Hardening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the final SQLite semantic, version-lineage, and repeated-validation quality gaps in Task 4 without widening the public raw-database surface.

**Architecture:** Keep the 29-table migration and add explicit constraints/triggers rather than adopting STRICT tables mid-task. Natural parent identifiers define revision lineages where they are already unambiguous; redaction revisions belong to findings rather than segments, plans receive an explicit lineage ID, and protocol lineage/row identity are split. Ledger startup uses one validating connection path, while later subject-safe methods use a private ready-connection path that applies keying and per-connection PRAGMAs only.

**Tech Stack:** Rust 1.88, rusqlite 0.37 with vendored SQLCipher, SQLite JSON1, Windows DPAPI, Cargo integration tests.

---

### Task 1: SQLite integer and consent-scope semantics

**Files:**
- Modify: `crates/hippo-ledger/tests/ledger_transactions.rs`
- Modify: `crates/hippo-ledger/migrations/0001_core.sql`
- Modify: `crates/hippo-ledger/src/consent_repository.rs`

- [x] **Step 1: Write failing raw-SQL tests**

Add a table-driven test that inserts nonnumeric TEXT into every `version` column (`research_protocols`, `consent_versions`, `transcript_revisions`, `redaction_revisions`, `agent_plans`, `asset_reviews`, `personal_baselines`) and every `sequence_number` column (`recording_chunks`, `transcript_segments`, `dialogue_turns`). Add invalid consent inserts for `[]`, an unknown scopes-array element, and an invalid `consent_scope_events.scope`. Extend consent confirmation assertions so stored scope rows equal canonical unquoted values such as `audio_recording`.

- [x] **Step 2: Verify RED**

Run `cargo test -p hippo-ledger --test ledger_transactions semantic -- --nocapture` and the new scope test filters. Expected: all nonnumeric TEXT facts and invalid scope facts are accepted, and the stored event scope is `"audio_recording"` rather than `audio_recording`.

- [x] **Step 3: Add minimal constraints and canonical storage**

Change every numeric constraint to `CHECK(typeof(version) = 'integer' AND version > 0)` or `CHECK(typeof(sequence_number) = 'integer' AND sequence_number >= 0)`. Keep the array shape CHECK, add a stable BEFORE INSERT validation trigger using `json_each` to reject empty arrays and values outside the six serialized domain scopes, and add `CHECK(scope IN (...six scopes...))`. Serialize each `ConsentScope` to a JSON value, extract its string, and store that string in `consent_scope_events.scope`.

- [x] **Step 4: Verify GREEN**

Run `cargo test -p hippo-ledger --test ledger_transactions`. Expected: every invalid row returns a SQLite constraint error, canonical scope assertions pass, and all prior tests remain green.

### Task 2: Version lineage, uniqueness, and immutability

**Files:**
- Modify: `crates/hippo-ledger/tests/ledger_transactions.rs`
- Modify: `crates/hippo-ledger/migrations/0001_core.sql`

- [x] **Step 1: Write failing lineage and trigger tests**

Add duplicate-version attacks for protocol lineage, transcript source segment, redaction finding, plan lineage, asset claim, and subject baseline. Prove that two findings on the same segment can each start at version 1. Extend the immutable table contract with `research_protocols`, `agent_plans`, and `personal_baselines` and execute UPDATE/DELETE attacks against representative new members.

- [x] **Step 2: Verify RED**

Run the new lineage and immutable test filters. Expected: duplicate versions are accepted for all lineages except existing subject consent, and the three newly required fact tables lack stable trigger pairs.

- [x] **Step 3: Add lineage keys, uniqueness, and triggers**

Define `research_protocols(protocol_version_id PRIMARY KEY, protocol_id, version, ...)` with `UNIQUE(protocol_id, version)`. Add `UNIQUE(source_segment_id, version)` to transcript revisions. Give redaction revisions a `finding_id` with `UNIQUE(finding_id, version)` and a subject-bound composite foreign key to redaction findings. Add `plan_lineage_id TEXT NOT NULL` plus `UNIQUE(plan_lineage_id, version)` to plans, `UNIQUE(claim_id, version)` to reviews, and `UNIQUE(subject_id, version)` to baselines. Add stable UPDATE/DELETE trigger pairs only for `research_protocols`, `agent_plans`, and `personal_baselines`, preserving mutable jobs and session/status containers.

- [x] **Step 4: Update fixtures and verify GREEN**

Supply `protocol_version_id` and `plan_lineage_id` in raw fixtures, then run the complete transaction test target. Expected: duplicate lineage versions fail with `SQLITE_CONSTRAINT_UNIQUE`, all 19 immutable tables have both triggers, same-subject composite relationships and schema fingerprint tests remain green.

### Task 3: One-time validation and cheap ready connections

**Files:**
- Modify: `crates/hippo-ledger/tests/ledger_transactions.rs`
- Modify: `crates/hippo-ledger/tests/support/mod.rs`
- Modify: `crates/hippo-ledger/src/connection.rs`
- Modify: `crates/hippo-ledger/src/lib.rs`

- [x] **Step 1: Write failing lifecycle/concurrency tests**

After opening a `Ledger`, drop a required index and prove an ordinary already-validated operation should still execute while an explicit `Ledger::open` rejects the drift. Hold `BEGIN IMMEDIATE` on an independent connection and require a public read on the existing ledger to succeed promptly, proving it does not request the migration writer reservation.

- [x] **Step 2: Verify RED**

Run the two lifecycle test filters. Expected: the drifted ordinary operation returns `LedgerError::Migration`, and the read behind `BEGIN IMMEDIATE` waits for busy timeout then fails because every connection reruns migrations.

- [x] **Step 3: Split connection paths**

Rename startup behavior to `connection::open_and_validate`: key, SQLCipher capability, startup PRAGMAs, migration/fingerprint, and exactly one quick check (before migration for existing files, after migration for new files). Add `connection::connect_ready`: open existing read/write, apply the raw key, verify SQLCipher, apply connection-local PRAGMAs, read-check WAL mode, and never call quick check or migrations. Rename the private ledger helper to `connect_ready` and route every post-open method through it.

- [x] **Step 4: Verify GREEN**

Run the two lifecycle tests and full ledger suite. Expected: ordinary reads succeed during an unrelated writer reservation, already-open methods do not repeat schema validation, explicit reopen still rejects drift, and startup corruption/schema tests remain green.

### Task 4: Full verification and authorized amend

**Files:**
- Verify all Task 4 files and this plan.

- [x] **Step 1: Run gates**

Run locked secrets normal/all-features, focused/full ledger, `cargo fmt --all -- --check`, workspace clippy with all targets/features and `-D warnings`, provenance, `git diff --check`, normal Cargo feature-tree inspection, and local-target absence check.

- [x] **Step 2: Review security and scope**

Confirm raw `Connection` remains private, all seven version and three sequence columns have type/range checks, all versioned facts have stable lineage uniqueness, only 19 intended fact tables are immutable, and ready connections contain no migration/fingerprint/quick-check calls.

- [x] **Step 3: Amend Task 4**

Stage only the Package C plan/code/tests plus the existing Task 4 files changed by formatting or lock resolution, run `git diff --cached --check`, and execute `git commit --amend --no-edit`. Verify a clean worktree, no repository-local `target`, and report the replacement SHA.
