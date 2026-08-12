"use client";

import { useEffect, useState } from "react";

import { fieldRequest } from "@/lib/request";

import { CollectionSessionSummary, formatBytes, summaryStatusText } from "./session-summary-model.ts";

export function SessionSummaryPanel({ sessionId }: { sessionId: string }) {
  const [summary, setSummary] = useState<CollectionSessionSummary | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "unavailable">("loading");

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const result = await fieldRequest<CollectionSessionSummary>(
          `/api/v1/sessions/${encodeURIComponent(sessionId)}/summary`,
        );
        if (!cancelled) {
          setSummary(result);
          setStatus("ready");
        }
      } catch {
        if (!cancelled) {
          setStatus("unavailable");
        }
      }
    }
    void load();
    const timer = window.setInterval(() => void load(), 5000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [sessionId]);

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LOCAL EVIDENCE</p>
      <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">本地真实采集摘要</h2>
      {status === "loading" ? <p className="mt-4 text-sm text-[var(--muted)]">正在读取本地证据摘要</p> : null}
      {status === "unavailable" ? (
        <p className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4 text-sm leading-7 text-[var(--muted)]">
          当前会话未连接真实本地证据摘要；如果正在演示 synthetic-demo，这是正常状态。
        </p>
      ) : null}
      {summary ? (
        <div className="mt-4 grid gap-3 text-sm">
          <p className="rounded-2xl border border-[var(--line)] bg-white/70 p-4 font-semibold">
            {summaryStatusText(summary)}
          </p>
          <dl className="grid grid-cols-2 gap-3">
            <Metric label="分块数" value={String(summary.chunk_count)} />
            <Metric label="总大小" value={formatBytes(summary.total_bytes)} />
            <Metric label="停止同步" value={summary.stopped ? "已同步" : "未停止"} />
            <Metric label="模式" value={summary.degraded ? "人工降级" : summary.mode} />
          </dl>
        </div>
      ) : null}
    </section>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
      <dt className="text-xs text-[var(--muted)]">{label}</dt>
      <dd className="mt-1 font-data text-lg font-black">{value}</dd>
    </div>
  );
}
