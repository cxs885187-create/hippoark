export type CollectionSessionSummary = {
  session_id: string;
  subject_id: string;
  chunk_count: number;
  total_bytes: number;
  last_chunk_at: string | null;
  stopped: boolean;
  stop_synced_at: string | null;
  mode: string;
  degraded: boolean;
  needs_manual_reconciliation: boolean;
};

export function formatBytes(value: number) {
  if (value < 1024) {
    return `${value} B`;
  }
  if (value < 1024 * 1024) {
    return `${(value / 1024).toFixed(1)} KB`;
  }
  return `${(value / 1024 / 1024).toFixed(1)} MB`;
}

export function summaryStatusText(
  summary: Pick<CollectionSessionSummary, "degraded" | "needs_manual_reconciliation" | "stopped">,
) {
  if (summary.needs_manual_reconciliation) {
    return "需要人工核对本地证据";
  }
  if (summary.stopped) {
    return summary.degraded ? "已停止，待人工处理" : "已停止";
  }
  return summary.degraded ? "人工降级采集中" : "采集中";
}
