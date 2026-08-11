export type ElderRecordingStatus = "idle" | "recording" | "paused" | "stopped" | "uploading";

export type StopSyncStatus = "idle" | "pending" | "synced" | "failed";

export type ElderStopReason = "elder_requested" | "researcher_requested" | "safety_guardian";

export type StopIntent = {
  id: string;
  reason: ElderStopReason;
  requestedAt: string;
  sessionId: string;
  subjectId: string;
  synced: boolean;
};

export type LocalStopIntentRecord = StopIntent & {
  lastError?: string;
  syncedAt?: string;
  syncStatus: Extract<StopSyncStatus, "pending" | "synced" | "failed">;
};

export type ElderSessionViewState = {
  recordingStatus: ElderRecordingStatus;
  stopSyncStatus: StopSyncStatus;
  statusText: string;
};

export type ElderRecorder = {
  start?: () => void | Promise<void>;
  pause?: () => void | Promise<void>;
  resume?: () => void | Promise<void>;
  stop: () => void | Promise<void>;
};

export type ElderTtsController = {
  cancel: () => void;
};

export type StopIntentStore = {
  save: (intent: StopIntent) => void | Promise<void>;
  markSynced?: (intentId: string, syncedAt: string) => void | Promise<void>;
  markFailed?: (intentId: string, error: string) => void | Promise<void>;
};

export type StopIntentStorage = {
  getItem: (key: string) => string | null;
  removeItem: (key: string) => void;
  setItem: (key: string, value: string) => void;
};

export type LocalStopIntentStore = StopIntentStore & {
  listAll: () => LocalStopIntentRecord[];
  listUnsynced: () => LocalStopIntentRecord[];
};

export type ElderStopApi = {
  notifyStop: (intent: StopIntent) => Promise<void>;
};

export type StopElderCollectionInput = {
  api: ElderStopApi;
  now?: () => Date;
  recorder: ElderRecorder;
  sessionId: string;
  stopStore: StopIntentStore;
  subjectId: string;
  tts?: ElderTtsController;
};

export type StopSyncResult =
  | {
      ok: true;
      intentId: string;
      syncedAt: string;
    }
  | {
      ok: false;
      error: string;
      intentId: string;
    };

export type StopElderCollectionResult = {
  intent: StopIntent;
  state: ElderSessionViewState;
  sync: Promise<StopSyncResult>;
};

export async function stopElderCollection({
  api,
  now = () => new Date(),
  recorder,
  sessionId,
  stopStore,
  subjectId,
  tts,
}: StopElderCollectionInput): Promise<StopElderCollectionResult> {
  const requestedAt = now().toISOString();
  const intent: StopIntent = {
    id: `${sessionId}:stop:${requestedAt}`,
    reason: "elder_requested",
    requestedAt,
    sessionId,
    subjectId,
    synced: false,
  };

  await recorder.stop();
  tts?.cancel();
  await stopStore.save(intent);

  const sync = api
    .notifyStop(intent)
    .then(async () => {
      const syncedAt = now().toISOString();
      await stopStore.markSynced?.(intent.id, syncedAt);
      return { ok: true as const, intentId: intent.id, syncedAt };
    })
    .catch(async (error: unknown) => {
      const message = error instanceof Error ? error.message : "停止事件同步失败";
      await stopStore.markFailed?.(intent.id, message);
      return { ok: false as const, error: message, intentId: intent.id };
    });

  return {
    intent,
    state: {
      recordingStatus: "stopped",
      statusText: "访谈已停止",
      stopSyncStatus: "pending",
    },
    sync,
  };
}

export function createLocalStopIntentStore({
  key = "hippoark.elder.stop-intents",
  storage = resolveBrowserStorage(),
}: {
  key?: string;
  storage?: StopIntentStorage;
} = {}): LocalStopIntentStore {
  if (!storage) {
    throw new Error("本地停止事件存储不可用");
  }

  const resolvedStorage = storage;

  function readRecords(): LocalStopIntentRecord[] {
    const raw = resolvedStorage.getItem(key);
    if (!raw) {
      return [];
    }

    try {
      const value = JSON.parse(raw) as LocalStopIntentRecord[];
      return Array.isArray(value) ? value : [];
    } catch {
      resolvedStorage.removeItem(key);
      return [];
    }
  }

  function writeRecords(records: LocalStopIntentRecord[]) {
    resolvedStorage.setItem(key, JSON.stringify(records));
  }

  return {
    listAll() {
      return readRecords();
    },
    listUnsynced() {
      return readRecords().filter((intent) => !intent.synced);
    },
    async markFailed(intentId, error) {
      writeRecords(
        readRecords().map((intent) =>
          intent.id === intentId
            ? {
                ...intent,
                lastError: error,
                syncStatus: "failed",
                synced: false,
              }
            : intent,
        ),
      );
    },
    async markSynced(intentId, syncedAt) {
      writeRecords(
        readRecords().map((intent) =>
          intent.id === intentId
            ? {
                ...intent,
                lastError: undefined,
                synced: true,
                syncedAt,
                syncStatus: "synced",
              }
            : intent,
        ),
      );
    },
    async save(intent) {
      const records = readRecords();
      const record: LocalStopIntentRecord = {
        ...intent,
        syncStatus: "pending",
        synced: false,
      };
      const existingIndex = records.findIndex((item) => item.id === intent.id);

      if (existingIndex >= 0) {
        records[existingIndex] = record;
      } else {
        records.push(record);
      }

      writeRecords(records);
    },
  };
}

function resolveBrowserStorage(): StopIntentStorage | undefined {
  if (typeof window === "undefined") {
    return undefined;
  }

  return window.localStorage;
}
