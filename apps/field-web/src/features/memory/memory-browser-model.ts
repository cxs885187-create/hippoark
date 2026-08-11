export type MemoryLayer = "L0" | "L1" | "L2" | "L3";
export type SensitivityLevel = "low" | "medium" | "high";
export type ReviewStatus = "pending" | "reviewed" | "blocked";

export type TranscriptRange = {
  startSeconds: number;
  endSeconds: number;
};

export type MemoryEvidence = {
  id: string;
  transcriptId: string;
  segmentId: string;
  excerpt: string;
  timeRange: TranscriptRange;
  sensitivity: SensitivityLevel;
  reviewStatus: ReviewStatus;
};

export type MemoryAtom = {
  id: string;
  title: string;
  evidenceIds: string[];
  confidence: number;
  sensitivity: SensitivityLevel;
  reviewStatus: ReviewStatus;
};

export type MemoryScene = {
  id: string;
  title: string;
  atomIds: string[];
  confidence: number;
  sensitivity: SensitivityLevel;
  reviewStatus: ReviewStatus;
};

export type PersonaClaim = {
  id: string;
  text: string;
  sceneId: string;
  atomId: string;
  evidenceIds: string[];
  confidence: number;
  sensitivity: SensitivityLevel;
  reviewStatus: ReviewStatus;
  conflicts: string[];
  recallReason: string;
};

export type MemorySubject = {
  id: string;
  displayCode: string;
  authorizedUses: string[];
  evidence: MemoryEvidence[];
  atoms: MemoryAtom[];
  scenes: MemoryScene[];
  personaClaims: PersonaClaim[];
};

export type EvidenceDrawerState = {
  claimId: string;
  evidenceId: string | null;
  sceneLabel: string;
  atomLabel: string;
  evidenceLabel: string;
  timeRangeLabel: string;
  sensitivity: SensitivityLevel;
  reviewStatus: ReviewStatus;
  excerpt: string;
  auditRequired: boolean;
};

export type MemoryExportGate = {
  canExport: boolean;
  blockers: string[];
};

export type RetractionScope = "segment" | "interview" | "use_authorization" | "persona_claim" | "subject_all";
export type RetractionArtifactKind = "facts" | "audio" | "fts" | "vector" | "scene" | "persona" | "asset" | "export";
export type RetractionArtifactStatus = "pending" | "rebuilt" | "tombstoned";

export type RetractionArtifact = {
  kind: RetractionArtifactKind;
  status: RetractionArtifactStatus;
};

export type RetractionTombstone = {
  targetId: string;
  scope: RetractionScope;
  createdAt: string;
  reason: string;
};

export type RetractionWorkflow = {
  id: string;
  query: string;
  scope: RetractionScope;
  targetId: string;
  status: "draft" | "rebuilding" | "completed";
  requestedBy?: string;
  requestedAt?: string;
  affectedArtifacts: RetractionArtifact[];
  integrityScanRemaining: number;
  tombstone?: RetractionTombstone;
};

export type RetractionSearchResult = {
  subjectId: string;
  claimId: string;
  label: string;
  evidenceIds: string[];
};

export type MemoryBrowserState = {
  subjects: MemorySubject[];
  selectedSubjectId: string;
  selectedClaimId: string | null;
  revealedEvidenceIds: string[];
  activeRetraction: RetractionWorkflow | null;
  retractedClaimIds: string[];
  auditEvents: string[];
};

export type CreateMemoryBrowserStateInput = {
  subjects: MemorySubject[];
  subjectId: string;
};

export function createDemoMemoryChain(): MemorySubject[] {
  return [
    {
      id: "subject-a",
      displayCode: "受试者 A-合成样例",
      authorizedUses: ["oral_history_research", "family_asset_draft"],
      evidence: [
        {
          id: "evidence-slow-pace",
          transcriptId: "transcript-demo-a",
          segmentId: "seg-001",
          excerpt: "Synthetic evidence: participant explains they prefer slower turn-taking while describing weaving.",
          timeRange: { startSeconds: 78, endSeconds: 94 },
          sensitivity: "medium",
          reviewStatus: "reviewed",
        },
      ],
      atoms: [
        {
          id: "atom-slow-pace",
          title: "交流节奏偏慢",
          evidenceIds: ["evidence-slow-pace"],
          confidence: 0.88,
          sensitivity: "medium",
          reviewStatus: "reviewed",
        },
      ],
      scenes: [
        {
          id: "scene-weaving",
          title: "织网经历",
          atomIds: ["atom-slow-pace"],
          confidence: 0.84,
          sensitivity: "medium",
          reviewStatus: "reviewed",
        },
      ],
      personaClaims: [
        {
          id: "claim-slow-pace",
          text: "偏好慢节奏交流",
          sceneId: "scene-weaving",
          atomId: "atom-slow-pace",
          evidenceIds: ["evidence-slow-pace"],
          confidence: 0.87,
          sensitivity: "medium",
          reviewStatus: "reviewed",
          conflicts: [],
          recallReason: "访谈复核后形成的稳定沟通偏好",
        },
      ],
    },
    {
      id: "subject-missing-evidence",
      displayCode: "受试者 B-合成样例",
      authorizedUses: ["oral_history_research"],
      evidence: [],
      atoms: [
        {
          id: "atom-vague",
          title: "表达偏好不明",
          evidenceIds: [],
          confidence: 0.31,
          sensitivity: "high",
          reviewStatus: "blocked",
        },
      ],
      scenes: [
        {
          id: "scene-vague",
          title: "证据不足片段",
          atomIds: ["atom-vague"],
          confidence: 0.29,
          sensitivity: "high",
          reviewStatus: "blocked",
        },
      ],
      personaClaims: [
        {
          id: "claim-vague",
          text: "偏好含糊叙述",
          sceneId: "scene-vague",
          atomId: "atom-vague",
          evidenceIds: [],
          confidence: 0.24,
          sensitivity: "high",
          reviewStatus: "blocked",
          conflicts: ["缺少 transcript time range"],
          recallReason: "无可审计来源，必须阻断发布",
        },
      ],
    },
  ];
}

export function createMemoryBrowserState(input: CreateMemoryBrowserStateInput): MemoryBrowserState {
  const subject = input.subjects.find((entry) => entry.id === input.subjectId);

  if (!subject) {
    throw new Error(`Unknown memory subject: ${input.subjectId}`);
  }

  return {
    subjects: input.subjects.map(cloneSubject),
    selectedSubjectId: input.subjectId,
    selectedClaimId: null,
    revealedEvidenceIds: [],
    activeRetraction: null,
    retractedClaimIds: [],
    auditEvents: ["memory.browser.created"],
  };
}

export function selectMemorySubject(state: MemoryBrowserState, subjectId: string): MemoryBrowserState {
  const subject = getSubject(state, subjectId);

  return {
    ...state,
    selectedSubjectId: subject.id,
    selectedClaimId: null,
    auditEvents: [...state.auditEvents, `memory.subject.selected:${subject.id}`],
  };
}

export function openPersonaClaim(state: MemoryBrowserState, claimId: string): MemoryBrowserState {
  getPersonaClaim(getSelectedSubject(state), claimId);

  return {
    ...state,
    selectedClaimId: claimId,
    auditEvents: [...state.auditEvents, `memory.claim.selected:${claimId}`],
  };
}

export function openClaimEvidenceDrawer(state: MemoryBrowserState): EvidenceDrawerState | null {
  const subject = getSelectedSubject(state);

  if (!state.selectedClaimId) {
    return null;
  }

  const claim = getPersonaClaim(subject, state.selectedClaimId);
  const scene = subject.scenes.find((entry) => entry.id === claim.sceneId);
  const atom = subject.atoms.find((entry) => entry.id === claim.atomId);
  const evidence = subject.evidence.find((entry) => claim.evidenceIds.includes(entry.id));

  if (!scene || !atom || !evidence) {
    return {
      claimId: claim.id,
      evidenceId: null,
      sceneLabel: scene ? `Scene：${scene.title}` : "Scene：缺失",
      atomLabel: atom ? `Atom：${atom.title}` : "Atom：缺失",
      evidenceLabel: "Evidence：缺失",
      timeRangeLabel: "缺少 transcript time range",
      sensitivity: claim.sensitivity,
      reviewStatus: "blocked",
      excerpt: "证据缺失，不可发布",
      auditRequired: true,
    };
  }

  return {
    claimId: claim.id,
    evidenceId: evidence.id,
    sceneLabel: `Scene：${scene.title}`,
    atomLabel: `Atom：${atom.title}`,
    evidenceLabel: `Evidence：${evidence.id}`,
    timeRangeLabel: formatTranscriptRange(evidence.timeRange),
    sensitivity: maxSensitivity([claim.sensitivity, scene.sensitivity, atom.sensitivity, evidence.sensitivity]),
    reviewStatus: evidence.reviewStatus,
    excerpt: evidence.excerpt,
    auditRequired: evidence.sensitivity === "high" || claim.sensitivity === "high",
  };
}

export function revealEvidenceExcerpt(state: MemoryBrowserState, evidenceId: string): MemoryBrowserState {
  if (state.revealedEvidenceIds.includes(evidenceId)) {
    return state;
  }

  return {
    ...state,
    revealedEvidenceIds: [...state.revealedEvidenceIds, evidenceId],
    auditEvents: [...state.auditEvents, `memory.evidence.revealed:${evidenceId}`],
  };
}

export function evaluateMemoryExportGate(subject: MemorySubject): MemoryExportGate {
  const evidenceIds = new Set(subject.evidence.map((entry) => entry.id));
  const blockers = subject.personaClaims.flatMap((claim) => {
    if (claim.evidenceIds.length === 0 || claim.evidenceIds.some((evidenceId) => !evidenceIds.has(evidenceId))) {
      return [`${claim.text} 缺少可下钻证据，不可发布`];
    }

    if (claim.reviewStatus === "blocked") {
      return [`${claim.text} 尚未通过复核，不可发布`];
    }

    return [];
  });

  return {
    canExport: blockers.length === 0,
    blockers,
  };
}

export function searchRetractionTargets(state: MemoryBrowserState, query: string): RetractionSearchResult[] {
  const normalizedQuery = query.trim().toLowerCase();

  if (!normalizedQuery) {
    return [];
  }

  return state.subjects.flatMap((subject) =>
    subject.personaClaims.flatMap((claim) => {
      if (state.retractedClaimIds.includes(claim.id)) {
        return [];
      }

      const evidenceText = subject.evidence
        .filter((entry) => claim.evidenceIds.includes(entry.id))
        .map((entry) => `${entry.id} ${entry.transcriptId} ${entry.segmentId} ${entry.excerpt}`)
        .join(" ");
      const haystack = `${subject.id} ${subject.displayCode} ${subject.authorizedUses.join(" ")} ${claim.id} ${claim.text} ${evidenceText}`.toLowerCase();

      if (!haystack.includes(normalizedQuery)) {
        return [];
      }

      return [
        {
          subjectId: subject.id,
          claimId: claim.id,
          label: claim.text,
          evidenceIds: claim.evidenceIds,
        },
      ];
    }),
  );
}

export function createRetractionDraft(
  state: MemoryBrowserState,
  input: Pick<RetractionWorkflow, "query" | "scope" | "targetId">,
): MemoryBrowserState {
  return {
    ...state,
    activeRetraction: {
      id: `retraction-${input.targetId}`,
      query: input.query,
      scope: input.scope,
      targetId: input.targetId,
      status: "draft",
      affectedArtifacts: [],
      integrityScanRemaining: 8,
    },
    auditEvents: [...state.auditEvents, `memory.retraction.drafted:${input.scope}:${input.targetId}`],
  };
}

export function confirmRetraction(
  state: MemoryBrowserState,
  requestedBy: string,
  requestedAt: string,
): MemoryBrowserState {
  if (!state.activeRetraction) {
    throw new Error("No active retraction draft");
  }

  const affectedArtifacts: RetractionArtifact[] = [
    "facts",
    "audio",
    "fts",
    "vector",
    "scene",
    "persona",
    "asset",
    "export",
  ].map((kind) => ({
    kind: kind as RetractionArtifactKind,
    status: "pending",
  }));

  return {
    ...state,
    activeRetraction: {
      ...state.activeRetraction,
      requestedBy,
      requestedAt,
      status: "rebuilding",
      affectedArtifacts,
      integrityScanRemaining: affectedArtifacts.length,
    },
    auditEvents: [...state.auditEvents, `memory.retraction.confirmed:${state.activeRetraction.targetId}`],
  };
}

export function advanceRetractionRebuild(state: MemoryBrowserState): MemoryBrowserState {
  if (!state.activeRetraction) {
    throw new Error("No active retraction workflow");
  }

  const requestedAt = state.activeRetraction.requestedAt ?? new Date(0).toISOString();
  const targetId = state.activeRetraction.targetId;
  const tombstone: RetractionTombstone = {
    targetId,
    scope: state.activeRetraction.scope,
    createdAt: requestedAt,
    reason: "Researcher-confirmed retraction; tombstone intentionally omits sensitive text.",
  };

  return {
    ...state,
    activeRetraction: {
      ...state.activeRetraction,
      status: "completed",
      affectedArtifacts: state.activeRetraction.affectedArtifacts.map((artifact) => ({
        ...artifact,
        status: artifact.kind === "audio" ? "tombstoned" : "rebuilt",
      })),
      integrityScanRemaining: 0,
      tombstone,
    },
    retractedClaimIds: state.retractedClaimIds.includes(targetId) ? state.retractedClaimIds : [...state.retractedClaimIds, targetId],
    selectedClaimId: state.selectedClaimId === targetId ? null : state.selectedClaimId,
    auditEvents: [...state.auditEvents, `memory.retraction.completed:${targetId}:no-sensitive-body`],
  };
}

export function formatTranscriptRange(range: TranscriptRange) {
  return `${formatClock(range.startSeconds)} - ${formatClock(range.endSeconds)}`;
}

export function getSelectedSubject(state: MemoryBrowserState): MemorySubject {
  return getSubject(state, state.selectedSubjectId);
}

function getSubject(state: MemoryBrowserState, subjectId: string) {
  const subject = state.subjects.find((entry) => entry.id === subjectId);

  if (!subject) {
    throw new Error(`Unknown memory subject: ${subjectId}`);
  }

  return subject;
}

function getPersonaClaim(subject: MemorySubject, claimId: string) {
  const claim = subject.personaClaims.find((entry) => entry.id === claimId);

  if (!claim) {
    throw new Error(`Unknown persona claim: ${claimId}`);
  }

  return claim;
}

function formatClock(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;

  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
}

function maxSensitivity(levels: SensitivityLevel[]): SensitivityLevel {
  if (levels.includes("high")) {
    return "high";
  }

  if (levels.includes("medium")) {
    return "medium";
  }

  return "low";
}

function cloneSubject(subject: MemorySubject): MemorySubject {
  return {
    ...subject,
    authorizedUses: [...subject.authorizedUses],
    evidence: subject.evidence.map((entry) => ({ ...entry, timeRange: { ...entry.timeRange } })),
    atoms: subject.atoms.map((entry) => ({ ...entry, evidenceIds: [...entry.evidenceIds] })),
    scenes: subject.scenes.map((entry) => ({ ...entry, atomIds: [...entry.atomIds] })),
    personaClaims: subject.personaClaims.map((entry) => ({
      ...entry,
      conflicts: [...entry.conflicts],
      evidenceIds: [...entry.evidenceIds],
    })),
  };
}
