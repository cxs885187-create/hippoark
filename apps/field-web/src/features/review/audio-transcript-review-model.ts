export type TranscriptSpeaker = "elder" | "researcher" | "agent";

export type TranscriptSegment = {
  id: string;
  speaker: TranscriptSpeaker;
  startSeconds: number;
  endSeconds: number;
  machineText: string;
  confidence: number;
};

export type TranscriptRevision = {
  id: string;
  segmentId: string;
  editedText: string;
  authorRole: "researcher";
  reason: string;
  createdAt: string;
};

export type PiiKind = "person_name" | "address" | "phone" | "custom";
export type PiiFindingStatus = "pending" | "confirmed" | "false_positive";

export type PiiFinding = {
  id: string;
  segmentId: string;
  kind: PiiKind;
  startOffset: number;
  endOffset: number;
  text: string;
  source: "machine" | "manual";
  status: PiiFindingStatus;
  replacement?: string;
  reviewerNote?: string;
};

export type TranscriptReviewState = {
  segments: TranscriptSegment[];
  selectedSegmentId: string | null;
  audioPositionSeconds: number;
  revisions: TranscriptRevision[];
  piiFindings: PiiFinding[];
  reviewedSegmentIds: string[];
  approvalStatus: "draft" | "blocked" | "approved_for_memory";
  approvedBy?: string;
  approvedAt?: string;
  auditEvents: string[];
};

export type CreateTranscriptReviewStateInput = {
  segments: TranscriptSegment[];
  piiFindings: PiiFinding[];
};

export type TranscriptRevisionInput = Omit<TranscriptRevision, "id"> & {
  revisionId: string;
};

export type TranscriptApprovalGate = {
  canApprove: boolean;
  blockers: string[];
};

export function createTranscriptReviewState(input: CreateTranscriptReviewStateInput): TranscriptReviewState {
  return {
    segments: input.segments.map((segment) => ({ ...segment })),
    selectedSegmentId: input.segments[0]?.id ?? null,
    audioPositionSeconds: input.segments[0]?.startSeconds ?? 0,
    revisions: [],
    piiFindings: input.piiFindings.map((finding) => ({ ...finding })),
    reviewedSegmentIds: [],
    approvalStatus: "draft",
    auditEvents: ["review.workspace.created"],
  };
}

export function createDemoTranscriptReviewState() {
  return createTranscriptReviewState({
    segments: [
      {
        id: "seg-001",
        speaker: "elder",
        startSeconds: 78,
        endSeconds: 94,
        machineText: "Synthetic transcript: participant describes weaving slowly.",
        confidence: 0.82,
      },
      {
        id: "seg-002",
        speaker: "researcher",
        startSeconds: 95,
        endSeconds: 108,
        machineText: "Synthetic researcher follow-up question.",
        confidence: 0.94,
      },
    ],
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
}

export function selectTranscriptSegment(state: TranscriptReviewState, segmentId: string): TranscriptReviewState {
  const segment = findSegment(state, segmentId);
  return {
    ...state,
    selectedSegmentId: segment.id,
    audioPositionSeconds: segment.startSeconds,
    auditEvents: [...state.auditEvents, `review.segment.selected:${segment.id}`],
  };
}

export function createTranscriptRevision(
  state: TranscriptReviewState,
  input: TranscriptRevisionInput,
): TranscriptReviewState {
  findSegment(state, input.segmentId);

  const revision: TranscriptRevision = {
    id: input.revisionId,
    segmentId: input.segmentId,
    editedText: input.editedText,
    authorRole: input.authorRole,
    reason: input.reason,
    createdAt: input.createdAt,
  };

  return {
    ...state,
    revisions: [...state.revisions, revision],
    auditEvents: [...state.auditEvents, `review.revision.created:${revision.id}`],
  };
}

export function markTranscriptSegmentReviewed(state: TranscriptReviewState, segmentId: string): TranscriptReviewState {
  findSegment(state, segmentId);

  if (state.reviewedSegmentIds.includes(segmentId)) {
    return state;
  }

  return {
    ...state,
    reviewedSegmentIds: [...state.reviewedSegmentIds, segmentId],
    auditEvents: [...state.auditEvents, `review.segment.completed:${segmentId}`],
  };
}

export function confirmPiiFinding(
  state: TranscriptReviewState,
  findingId: string,
  replacement: string,
): TranscriptReviewState {
  return updatePiiFinding(state, findingId, (finding) => ({
    ...finding,
    replacement,
    status: "confirmed",
  }));
}

export function adjustPiiFindingRange(
  state: TranscriptReviewState,
  findingId: string,
  range: Pick<PiiFinding, "startOffset" | "endOffset" | "text">,
): TranscriptReviewState {
  return updatePiiFinding(state, findingId, (finding) => ({
    ...finding,
    ...range,
  }));
}

export function markPiiFindingFalsePositive(
  state: TranscriptReviewState,
  findingId: string,
  reviewerNote: string,
): TranscriptReviewState {
  return updatePiiFinding(state, findingId, (finding) => ({
    ...finding,
    reviewerNote,
    status: "false_positive",
  }));
}

export function addManualPiiFinding(
  state: TranscriptReviewState,
  input: Omit<PiiFinding, "source" | "status"> & { replacement: string },
): TranscriptReviewState {
  findSegment(state, input.segmentId);

  const finding: PiiFinding = {
    ...input,
    source: "manual",
    status: "confirmed",
  };

  return {
    ...state,
    piiFindings: [...state.piiFindings, finding],
    auditEvents: [...state.auditEvents, `review.pii.manual_added:${finding.id}`],
  };
}

export function evaluateTranscriptApproval(state: TranscriptReviewState): TranscriptApprovalGate {
  const unreviewedCount = state.segments.filter((segment) => !state.reviewedSegmentIds.includes(segment.id)).length;
  const pendingPiiCount = state.piiFindings.filter((finding) => finding.status === "pending").length;
  const blockers: string[] = [];

  if (unreviewedCount > 0) {
    blockers.push(`仍有 ${unreviewedCount} 个转录片段未复核`);
  }

  if (pendingPiiCount > 0) {
    blockers.push(`仍有 ${pendingPiiCount} 个 PII Finding 未处理`);
  }

  return {
    canApprove: blockers.length === 0,
    blockers,
  };
}

export function approveTranscriptForMemory(
  state: TranscriptReviewState,
  approvedBy: string,
  approvedAt: string,
): TranscriptReviewState {
  const gate = evaluateTranscriptApproval(state);

  if (!gate.canApprove) {
    return {
      ...state,
      approvalStatus: "blocked",
      auditEvents: [...state.auditEvents, `review.memory_approval.blocked:${gate.blockers.join("|")}`],
    };
  }

  return {
    ...state,
    approvalStatus: "approved_for_memory",
    approvedBy,
    approvedAt,
    auditEvents: [...state.auditEvents, `review.memory_approval.approved:${approvedBy}`],
  };
}

function findSegment(state: TranscriptReviewState, segmentId: string) {
  const segment = state.segments.find((entry) => entry.id === segmentId);

  if (!segment) {
    throw new Error(`Unknown transcript segment: ${segmentId}`);
  }

  return segment;
}

function updatePiiFinding(
  state: TranscriptReviewState,
  findingId: string,
  updater: (finding: PiiFinding) => PiiFinding,
): TranscriptReviewState {
  let found = false;
  const piiFindings = state.piiFindings.map((finding) => {
    if (finding.id !== findingId) {
      return finding;
    }

    found = true;
    return updater(finding);
  });

  if (!found) {
    throw new Error(`Unknown PII finding: ${findingId}`);
  }

  return {
    ...state,
    piiFindings,
    auditEvents: [...state.auditEvents, `review.pii.updated:${findingId}`],
  };
}
