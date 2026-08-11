import assert from "node:assert/strict";
import test from "node:test";

import { createLocalStopIntentStore, stopElderCollection } from "./recording-controller.ts";

test("stops local recording before waiting for the server", async () => {
  const calls: string[] = [];
  let resolveServerStop!: () => void;
  const serverStop = new Promise<void>((resolve) => {
    resolveServerStop = resolve;
  });

  const recorder = {
    stopCount: 0,
    stop() {
      calls.push("recorder.stop");
      this.stopCount += 1;
    },
  };

  const tts = {
    cancelCount: 0,
    cancel() {
      calls.push("tts.cancel");
      this.cancelCount += 1;
    },
  };

  const stopStore = {
    savedCount: 0,
    async save() {
      calls.push("stopStore.save");
      this.savedCount += 1;
    },
  };

  const api = {
    resolved: false,
    notifyStop() {
      calls.push("api.notifyStop");
      return serverStop.then(() => {
        this.resolved = true;
      });
    },
  };

  const result = await stopElderCollection({
    api,
    now: () => new Date("2026-08-10T08:00:00.000Z"),
    recorder,
    sessionId: "session-a",
    stopStore,
    subjectId: "subject-a",
    tts,
  });

  assert.equal(recorder.stopCount, 1);
  assert.equal(tts.cancelCount, 1);
  assert.equal(stopStore.savedCount, 1);
  assert.equal(result.state.recordingStatus, "stopped");
  assert.equal(result.state.stopSyncStatus, "pending");
  assert.deepEqual(calls, ["recorder.stop", "tts.cancel", "stopStore.save", "api.notifyStop"]);
  assert.equal(api.resolved, false);

  resolveServerStop();
  await result.sync;
  assert.equal(api.resolved, true);
});

test("keeps an unsynced local stop event when the server cannot be reached", async () => {
  const storage = new MemoryStorage();
  const stopStore = createLocalStopIntentStore({ key: "test.stop-intents", storage });

  const result = await stopElderCollection({
    api: {
      async notifyStop() {
        throw new Error("Field Server offline");
      },
    },
    now: () => new Date("2026-08-10T08:01:00.000Z"),
    recorder: {
      stop() {
        return undefined;
      },
    },
    sessionId: "session-b",
    stopStore,
    subjectId: "subject-a",
  });

  assert.equal(result.state.recordingStatus, "stopped");
  assert.equal(result.state.stopSyncStatus, "pending");

  const syncResult = await result.sync;
  assert.equal(syncResult.ok, false);
  assert.equal(stopStore.listUnsynced()[0]?.sessionId, "session-b");
  assert.equal(stopStore.listUnsynced()[0]?.lastError, "Field Server offline");
});

class MemoryStorage {
  private values = new Map<string, string>();

  getItem(key: string) {
    return this.values.get(key) ?? null;
  }

  removeItem(key: string) {
    this.values.delete(key);
  }

  setItem(key: string, value: string) {
    this.values.set(key, value);
  }
}
