import assert from "node:assert/strict";
import test from "node:test";

import { canSubmitPairing, pairingMessage } from "./elder-pairing-gate-model.ts";

test("pairing gate requires an entered code before submission", () => {
  assert.equal(pairingMessage("needs_code"), "请输入研究员端显示的配对码");
  assert.equal(canSubmitPairing("needs_code", ""), false);
  assert.equal(canSubmitPairing("needs_code", "PAIR-1234"), true);
  assert.equal(canSubmitPairing("checking", "PAIR-1234"), false);
});
