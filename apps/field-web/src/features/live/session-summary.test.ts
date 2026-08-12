import assert from "node:assert/strict";
import test from "node:test";

import { formatBytes, summaryStatusText } from "./session-summary-model.ts";

test("formats local collection summary status", () => {
  assert.equal(formatBytes(0), "0 B");
  assert.equal(formatBytes(1536), "1.5 KB");
  assert.equal(
    summaryStatusText({
      stopped: false,
      needs_manual_reconciliation: false,
      degraded: true,
    }),
    "人工降级采集中",
  );
  assert.equal(
    summaryStatusText({
      stopped: true,
      needs_manual_reconciliation: false,
      degraded: true,
    }),
    "已停止，待人工处理",
  );
  assert.equal(
    summaryStatusText({
      stopped: true,
      needs_manual_reconciliation: true,
      degraded: false,
    }),
    "需要人工核对本地证据",
  );
});
