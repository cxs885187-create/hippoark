import assert from "node:assert/strict";
import test from "node:test";

import {
  addManualPiiFinding,
  adjustPiiFindingRange,
  approveTranscriptForMemory,
  confirmPiiFinding,
  createTranscriptReviewState,
  createTranscriptRevision,
  evaluateTranscriptApproval,
  markPiiFindingFalsePositive,
  markTranscriptSegmentReviewed,
  selectTranscriptSegment,
} from "./audio-transcript-review-model.ts";
import {
  advanceRetractionRebuild,
  confirmRetraction,
  createDemoMemoryChain,
  createMemoryBrowserState,
  createRetractionDraft,
  evaluateMemoryExportGate,
  formatTranscriptRange,
  openClaimEvidenceDrawer,
  openPersonaClaim,
  searchRetractionTargets,
} from "../memory/memory-browser-model.ts";

const transcriptSegments = [
  {
    id: "seg-001",
    speaker: "elder" as const,
    startSeconds: 78,
    endSeconds: 94,
    machineText: "Synthetic transcript: participant describes weaving slowly.",
    confidence: 0.82,
  },
  {
    id: "seg-002",
    speaker: "researcher" as const,
    startSeconds: 95,
    endSeconds: 108,
    machineText: "Synthetic researcher follow-up question.",
    confidence: 0.94,
  },
];

test("selecting a transcript segment positions audio at the segment start time", () => {
  const state = createTranscriptReviewState({
    segments: transcriptSegments,
    piiFindings: [],
  });

  const selected = selectTranscriptSegment(state, "seg-001");

  assert.equal(selected.selectedSegmentId, "seg-001");
  assert.equal(selected.audioPositionSeconds, 78);
});

test("manual revision creates a separate revision without overwriting machine transcript", () => {
  const state = createTranscriptReviewState({
    segments: transcriptSegments,
    piiFindings: [],
  });

  const revised = createTranscriptRevision(state, {
    revisionId: "rev-001",
    segmentId: "seg-001",
    editedText: "Synthetic revised transcript: participant prefers a slower conversational pace.",
    authorRole: "researcher",
    reason: "人工复核后修订语义",
    createdAt: "2026-08-11T10:00:00.000Z",
  });

  assert.equal(revised.segments[0]?.machineText, transcriptSegments[0]?.machineText);
  assert.equal(revised.revisions.length, 1);
  assert.deepEqual(revised.revisions[0], {
    id: "rev-001",
    segmentId: "seg-001",
    editedText: "Synthetic revised transcript: participant prefers a slower conversational pace.",
    authorRole: "researcher",
    reason: "人工复核后修订语义",
    createdAt: "2026-08-11T10:00:00.000Z",
  });
});

test("PII findings can be confirmed, adjusted, dismissed as false positive, and added manually", () => {
  const state = createTranscriptReviewState({
    segments: transcriptSegments,
    piiFindings: [
      {
        id: "pii-001",
        segmentId: "seg-001",
        kind: "person_name",
        startOffset: 10,
        endOffset: 14,
        text: "Demo",
        source: "machine",
        status: "pending",
      },
      {
        id: "pii-002",
        segmentId: "seg-001",
        kind: "address",
        startOffset: 20,
        endOffset: 26,
        text: "Sample",
        source: "machine",
        status: "pending",
      },
    ],
  });

  const confirmed = confirmPiiFinding(state, "pii-001", "PERSON_1");
  const adjusted = adjustPiiFindingRange(confirmed, "pii-002", { startOffset: 18, endOffset: 28, text: "Sample range" });
  const dismissed = markPiiFindingFalsePositive(adjusted, "pii-002", "合成样例，不含真实身份信息");
  const added = addManualPiiFinding(dismissed, {
    id: "pii-003",
    segmentId: "seg-001",
    kind: "custom",
    startOffset: 30,
    endOffset: 34,
    text: "demo",
    replacement: "CUSTOM_1",
  });

  assert.equal(added.piiFindings.find((finding) => finding.id === "pii-001")?.status, "confirmed");
  assert.equal(added.piiFindings.find((finding) => finding.id === "pii-002")?.status, "false_positive");
  assert.deepEqual(added.piiFindings.find((finding) => finding.id === "pii-003"), {
    id: "pii-003",
    segmentId: "seg-001",
    kind: "custom",
    startOffset: 30,
    endOffset: 34,
    text: "demo",
    replacement: "CUSTOM_1",
    source: "manual",
    status: "confirmed",
  });
});

test("approval for Memory is blocked until all segments are reviewed and all PII findings are resolved", () => {
  const state = createTranscriptReviewState({
    segments: transcriptSegments,
    piiFindings: [
      {
        id: "pii-001",
        segmentId: "seg-001",
        kind: "person_name",
        startOffset: 10,
        endOffset: 14,
        text: "Demo",
        source: "machine",
        status: "pending",
      },
    ],
  });

  assert.deepEqual(evaluateTranscriptApproval(state), {
    canApprove: false,
    blockers: ["仍有 2 个转录片段未复核", "仍有 1 个 PII Finding 未处理"],
  });

  const reviewed = markTranscriptSegmentReviewed(markTranscriptSegmentReviewed(state, "seg-001"), "seg-002");
  const redacted = confirmPiiFinding(reviewed, "pii-001", "PERSON_1");
  const approved = approveTranscriptForMemory(redacted, "researcher-a", "2026-08-11T10:05:00.000Z");

  assert.equal(approved.approvalStatus, "approved_for_memory");
  assert.equal(approved.approvedBy, "researcher-a");
});

test("opens persona source chain down to transcript time range", () => {
  const state = createMemoryBrowserState({
    subjects: createDemoMemoryChain(),
    subjectId: "subject-a",
  });

  const selected = openPersonaClaim(state, "claim-slow-pace");
  const drawer = openClaimEvidenceDrawer(selected);

  assert.equal(drawer?.sceneLabel, "Scene：织网经历");
  assert.equal(drawer?.atomLabel, "Atom：交流节奏偏慢");
  assert.equal(drawer?.timeRangeLabel, "00:01:18 - 00:01:34");
  assert.equal(formatTranscriptRange({ startSeconds: 78, endSeconds: 94 }), "00:01:18 - 00:01:34");
});

test("memory export is blocked when a persona claim has missing evidence", () => {
  const subjects = createDemoMemoryChain();
  const subject = subjects.find((entry) => entry.id === "subject-missing-evidence");
  assert.ok(subject);

  const gate = evaluateMemoryExportGate(subject);

  assert.equal(gate.canExport, false);
  assert.deepEqual(gate.blockers, ["偏好含糊叙述 缺少可下钻证据，不可发布"]);
});

test("retraction workflow lists affected artifacts, rebuilds indexes, and leaves a tombstone", () => {
  const initial = createMemoryBrowserState({
    subjects: createDemoMemoryChain(),
    subjectId: "subject-a",
  });

  const results = searchRetractionTargets(initial, "偏好慢节奏交流");
  assert.equal(results[0]?.claimId, "claim-slow-pace");

  const drafted = createRetractionDraft(initial, {
    query: "偏好慢节奏交流",
    scope: "persona_claim",
    targetId: "claim-slow-pace",
  });
  const rebuilding = confirmRetraction(drafted, "researcher-a", "2026-08-11T10:10:00.000Z");

  assert.deepEqual(
    rebuilding.activeRetraction?.affectedArtifacts.map((artifact) => artifact.kind),
    ["facts", "audio", "fts", "vector", "scene", "persona", "asset", "export"],
  );

  const completed = advanceRetractionRebuild(rebuilding);

  assert.equal(completed.activeRetraction?.status, "completed");
  assert.equal(completed.activeRetraction?.integrityScanRemaining, 0);
  assert.equal(completed.activeRetraction?.tombstone?.targetId, "claim-slow-pace");
  assert.equal(searchRetractionTargets(completed, "偏好慢节奏交流").length, 0);
});
