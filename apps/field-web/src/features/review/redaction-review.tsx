"use client";

import type { PiiFinding } from "./audio-transcript-review-model.ts";

export function RedactionReview({
  findings,
  onAddManual,
  onAdjust,
  onConfirm,
  onFalsePositive,
}: Readonly<{
  findings: PiiFinding[];
  onAddManual: () => void;
  onAdjust: (findingId: string) => void;
  onConfirm: (findingId: string) => void;
  onFalsePositive: (findingId: string) => void;
}>) {
  const pendingCount = findings.filter((finding) => finding.status === "pending").length;

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">PII REDACTION</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">脱敏复核</h2>
          <p className="mt-2 text-sm leading-6 text-[var(--muted)]">
            逐项确认、调整范围、标记误报，或新增人工 Finding。未处理项会阻止进入 Memory。
          </p>
        </div>
        <button
          className="rounded-full border border-[var(--line)] bg-[var(--accent-soft)] px-4 py-2 text-sm font-semibold text-[var(--accent)]"
          onClick={onAddManual}
          type="button"
        >
          新增手动 Finding
        </button>
      </div>

      <div className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4 text-sm">
        <span className="font-semibold">待处理：</span>
        <span>{pendingCount} 项</span>
      </div>

      <div className="mt-4 grid gap-3">
        {findings.map((finding) => (
          <article key={finding.id} className="rounded-2xl border border-[var(--line)] bg-white/80 p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <p className="font-data text-xs uppercase tracking-[0.12em] text-[var(--muted)]">{finding.kind}</p>
                <h3 className="mt-1 font-semibold">{finding.id}</h3>
              </div>
              <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs font-semibold text-[var(--accent)]">
                {statusLabel(finding.status)}
              </span>
            </div>
            <p className="mt-3 text-sm leading-6 text-[var(--muted)]">
              范围 {finding.startOffset}-{finding.endOffset} · 原文片段：{finding.text}
            </p>
            {finding.replacement ? (
              <p className="mt-2 text-sm font-semibold text-[var(--accent)]">替换为：{finding.replacement}</p>
            ) : null}
            {finding.reviewerNote ? <p className="mt-2 text-xs text-[var(--muted)]">备注：{finding.reviewerNote}</p> : null}
            <div className="mt-4 flex flex-wrap gap-2">
              <button
                className="rounded-full bg-[var(--accent)] px-3 py-2 text-xs font-semibold text-white disabled:opacity-40"
                disabled={finding.status !== "pending"}
                onClick={() => onConfirm(finding.id)}
                type="button"
              >
                确认替换
              </button>
              <button
                className="rounded-full border border-[var(--line)] px-3 py-2 text-xs font-semibold"
                onClick={() => onAdjust(finding.id)}
                type="button"
              >
                调整范围
              </button>
              <button
                className="rounded-full border border-[var(--line)] px-3 py-2 text-xs font-semibold"
                onClick={() => onFalsePositive(finding.id)}
                type="button"
              >
                标记误报
              </button>
            </div>
          </article>
        ))}
      </div>
    </section>
  );
}

function statusLabel(status: PiiFinding["status"]) {
  if (status === "confirmed") {
    return "已确认";
  }

  if (status === "false_positive") {
    return "误报";
  }

  return "待处理";
}
