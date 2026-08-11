import assert from "node:assert/strict";
import test from "node:test";

import { createChunkUploader } from "./chunk-uploader.ts";

test("retains failed chunks in the local retry queue", async () => {
  const uploader = createChunkUploader({
    now: () => new Date("2026-08-10T08:10:00.000Z"),
    sessionId: "session-a",
    subjectId: "subject-a",
  });

  const queued = await uploader.queueChunk(new Blob(["elder voice"], { type: "audio/webm" }));

  assert.equal(queued.index, 0);
  assert.equal(uploader.getPendingChunks().length, 1);

  const result = await uploader.flushPending(async () => {
    throw new Error("offline");
  });

  assert.equal(result.failed, 1);
  assert.equal(result.committed, 0);
  assert.equal(uploader.getPendingChunks().length, 1);
  assert.match(uploader.getPendingChunks()[0]?.lastError ?? "", /offline/);
});
