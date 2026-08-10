import assert from "node:assert/strict";
import test from "node:test";

import { fakeLiveApi, fakeMemoryChainApi, fakeRecorder } from "./fakes.ts";

test("recorder fake fails closed until recording is explicitly enabled", async () => {
  const recorder = fakeRecorder();

  await assert.rejects(recorder.start(), /Recorder fake is not configured/);
});

test("live API fake fails closed until streaming is explicitly enabled", async () => {
  const live = fakeLiveApi();

  await assert.rejects(live.publish({ type: "session.started" }), /Live API fake is not configured/);
});

test("memory chain fake fails closed until memory access is explicitly enabled", async () => {
  const memory = fakeMemoryChainApi();

  await assert.rejects(memory.search("subject-a", "童年"), /Memory Chain fake is not configured/);
});
