export type ConsentConfirmation = {
  subjectId: string;
  scopes: string[];
  consentVersion: string;
  disclosureVersion: string;
  confirmedAt: string;
};

export function fakeConsentApi() {
  const confirmations: ConsentConfirmation[] = [];

  return {
    confirmations,
    async confirm(confirmation: ConsentConfirmation) {
      confirmations.push(confirmation);
      return confirmation;
    },
  };
}

export type ResearchConditionRecord = {
  subjectId: string;
  protocolId: string;
  operatorMode: string;
  feedbackPolicy: string;
  separatesFeedbackFromActualProgress: boolean;
  conditionVersion: string;
};

export function fakePreparationApi() {
  const conditions: ResearchConditionRecord[] = [];

  return {
    conditions,
    async setCondition(condition: ResearchConditionRecord) {
      conditions.push(condition);
      return condition;
    },
  };
}

export type FakeRecordingChunk = {
  index: number;
  sha256: string;
  committed: boolean;
};

export function fakeRecorder({
  chunks = [],
  recordingEnabled = false,
}: {
  chunks?: FakeRecordingChunk[];
  recordingEnabled?: boolean;
} = {}) {
  let state: "idle" | "recording" | "stopped" = "idle";
  let stopCount = 0;

  return {
    chunks,
    get state() {
      return state;
    },
    get stopCount() {
      return stopCount;
    },
    async start() {
      if (!recordingEnabled) {
        throw new Error("Recorder fake is not configured for recording");
      }

      state = "recording";
    },
    async stop() {
      stopCount += 1;
      state = "stopped";
      return chunks;
    },
  };
}

export type FakeLiveEvent = {
  type: string;
  payload?: unknown;
};

export function fakeLiveApi({ streamingEnabled = false }: { streamingEnabled?: boolean } = {}) {
  const events: FakeLiveEvent[] = [];

  return {
    events,
    async publish(event: FakeLiveEvent) {
      if (!streamingEnabled) {
        throw new Error("Live API fake is not configured for streaming");
      }

      events.push(event);
      return { ok: true };
    },
  };
}

export type FakeMemorySearchResult = {
  factId: string;
  summary: string;
  evidenceId: string;
};

export function fakeMemoryChainApi({
  memoryEnabled = false,
  results = [],
}: {
  memoryEnabled?: boolean;
  results?: FakeMemorySearchResult[];
} = {}) {
  return {
    async search(_subjectId: string, _query: string) {
      void _subjectId;
      void _query;

      if (!memoryEnabled) {
        throw new Error("Memory Chain fake is not configured for memory access");
      }

      return results;
    },
  };
}
