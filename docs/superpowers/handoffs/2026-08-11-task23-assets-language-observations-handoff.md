# Task 23 Handoff — 一源双流资产和非诊断性语言观察

Date: 2026-08-11
Worktree: `C:/Users/Cxs07/.config/superpowers/worktrees/hippo_ark_poc/field-station-v1`
Branch: `codex/field-station-v1`

## Commits

- Base before Task 23: `c39de61 docs: add task 22 handoff summary`
- Task 23 feature commit: `e6c5117bc299006f9a4c96b9ab443960b5a0067a feat: add evidence assets and language observations`

## Implemented scope

Task 23 implements the first concrete “one accepted turn, two independent downstream streams” slice:

- `hippo-assets`
  - Adds source-bound asset claims.
  - Facts require at least one valid reviewed source span.
  - Model attributions are marked as model interpretation and require human review.
  - Wisdom quotes preserve the original quote and audio time range.
  - L3 Persona claims cannot be promoted into unsourced facts.
  - Asset and language-analysis jobs consume the same accepted turn but keep independent job IDs and retry state.
- `hippo-analytics`
  - Adds non-diagnostic research observations.
  - Rejects diagnostic phrasing such as `患有`、`诊断为`、`确诊`、`阿尔茨海默`.
  - Computes deterministic observation metrics only from approved subject-language segments.
  - Excludes feedback events, unapproved transcript segments, and agent prompts from metrics.
  - Keeps low-quality samples out of the personal baseline.
  - Exposes only personal-baseline comparison wording, not population or medical thresholds.
- `field-web`
  - Adds researcher analysis page at `/subjects/analysis`.
  - Adds family preview page at `/subjects/family-preview`.
  - Adds asset review, personal trend, and family preview UI modules.
  - Family preview only exposes family-approved, reviewed-source-backed, non-internal, non-model-interpretation assets.
  - Demo data is synthetic and does not include real elder dialogue, names, audio paths, phone numbers, addresses, or IDs.

## Review result

Code review agent `/root/task23_code_review` result:

- Critical: none
- Important: none
- Minor 1: `AssetJobStatus` and `AssetStreamStatus` duplicated status shape.
  - Resolved by removing the unused `AssetJobStatus` export and keeping one `AssetStreamStatus` type.
- Minor 2: family preview did not explicitly test whether approved `model_interpretation` assets could leak to family view.
  - Resolved by adding a regression test and filtering model interpretations out of family preview.

Unresolved Task 23 issues: none.

## Verification gates

Fresh final gates run after the review fixes:

- `C:/Users/Cxs07/.rustup/toolchains/1.88.0-x86_64-pc-windows-msvc/bin/rustfmt.exe --check crates/hippo-assets/src/lib.rs crates/hippo-assets/src/claims.rs crates/hippo-assets/src/review.rs crates/hippo-assets/tests/evidence_rules.rs crates/hippo-analytics/src/lib.rs crates/hippo-analytics/src/features.rs crates/hippo-analytics/src/baseline.rs crates/hippo-analytics/tests/non_diagnostic.rs crates/hippo-analytics/tests/experimental_condition_integrity.rs`
  - Passed.
- `C:/Users/Cxs07/.rustup/toolchains/1.88.0-x86_64-pc-windows-msvc/bin/cargo.exe test -p hippo-assets -p hippo-analytics`
  - Passed.
  - `hippo-assets`: 5 integration tests passed.
  - `hippo-analytics`: 4 integration tests passed.
  - Doctests passed.
- `npm --prefix apps/field-web test`
  - Passed: 38/38 tests.
- `npm --prefix apps/field-web run lint`
  - Passed.
- `npm --prefix apps/field-web run build`
  - Passed.
  - Next build generated 14 static app routes, including `/subjects/analysis` and `/subjects/family-preview`.
- `git diff --check`
  - Passed. Windows LF/CRLF warnings only.
- `git diff --cached --check`
  - Passed before commit.
- Targeted data safety scan over Task 23 paths:
  - Only matched diagnostic terms in the explicit forbidden-term list and the negative test sentence.
  - No real elder language, local user paths, phone numbers, addresses, names, audio paths, or ID numbers were found in the new Task 23 slice.

## Important constraints to preserve

- Continue working only in the linked worktree:
  - `C:/Users/Cxs07/.config/superpowers/worktrees/hippo_ark_poc/field-station-v1`
- Do not touch the dirty root repo:
  - `C:/Users/Cxs07/Desktop/hippo_ark_poc`
- Keep all tests, fixtures, screenshots, logs, and soft著 materials free of real elder data.
- Treat Memory/Persona as derived and reconstructible, never as the authority for source facts.
- Keep family delivery separate from raw transcripts, research-only tags, Memory Persona, and model interpretation unless a future product decision explicitly changes the rule and updates copy/tests.

## Next task: Task 24 exact plan segment

Task 24 in `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` is:

`Task 24: 实现旧 POC 数据迁移和核对报告`

Planned files:

- Create `tools/legacy-migrator/Cargo.toml`
- Create `tools/legacy-migrator/src/main.rs`
- Create `tools/legacy-migrator/src/legacy_schema.rs`
- Create `tools/legacy-migrator/src/mapping.rs`
- Create `tools/legacy-migrator/src/report.rs`
- Create `fixtures/synthetic/legacy-poc.db`
- Create `docs/migration/legacy-field-mapping.md`
- Test `tools/legacy-migrator/tests/support/mod.rs`
- Test `tools/legacy-migrator/tests/migration_reconciliation.rs`

Required Task 24 steps:

1. Write migration reconciliation tests.
   - Test should prove migration preserves subject/interactions counts, audio references, hashes, and source links.
2. Run `cargo test -p legacy-migrator`.
   - Expected first result: fail, because the migrator and synthetic old database do not exist yet.
3. Solidify mapping rules.
   - Old `Subject` becomes new anonymous subject.
   - Old `Interaction` becomes dialogue turn plus recording/transcript source.
   - Manual override becomes transcript revision.
   - `RiskEvent` becomes safety signal.
   - `AssetSnapshot` becomes low-confidence asset draft.
   - Working/Episodic/Semantic Memory must not be migrated as authoritative facts.
   - Memory entries with traceable original interactions are rebuilt from source; untraceable entries go to a quarantine report.
4. Implement read-only, repeatable migration.
   - Open old SQLite using a read-only URI.
   - Never write the old database.
   - Generate stable migration keys for source objects.
   - Re-running migration must not create duplicates.
   - Verify audio file size and hash before writing to the encrypted evidence store.
5. Output machine and human reports.
   - Generate JSON and Markdown reports.
   - Include source/target counts, hashes, missing files, duplicates, quarantined items, rebuilt items, and errors.
   - Any missing audio, orphan reference, or count mismatch must make the process exit non-zero.
6. Commit.
   - `git add tools/legacy-migrator fixtures/synthetic/legacy-poc.db docs/migration/legacy-field-mapping.md`
   - `git commit -m "feat: add reconciled POC migration"`

Task 24 safety note:

- Use only a synthetic legacy fixture in Git.
- If real POC data is ever migrated, open it read-only and keep it outside Git/test fixtures/screenshots/logs.
