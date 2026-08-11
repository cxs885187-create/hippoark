"use client";

import type { EvidenceDrawerState } from "./memory-browser-model.ts";

export function EvidenceDrawer({
  drawer,
  onReveal,
  revealed,
}: Readonly<{
  drawer: EvidenceDrawerState | null;
  onReveal: () => void;
  revealed: boolean;
}>) {
  if (!drawer) {
    return (
      <aside className="rounded-3xl border border-dashed border-[var(--line)] bg-white/60 p-5 text-sm leading-6 text-[var(--muted)]">
        请选择一条 Persona claim，并点击“查看来源”。
      </aside>
    );
  }

  const shouldMask = drawer.auditRequired && !revealed;

  return (
    <aside className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">SOURCE CHAIN</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">证据来源链</h2>
        </div>
        <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs font-semibold text-[var(--accent)]">
          {drawer.reviewStatus === "blocked" ? "不可发布" : "已复核"}
        </span>
      </div>

      <div className="mt-5 grid gap-3">
        <p className="rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm font-semibold">{drawer.sceneLabel}</p>
        <p className="rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm font-semibold">{drawer.atomLabel}</p>
        <p className="rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm font-semibold">{drawer.evidenceLabel}</p>
        <p className="font-data rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm font-semibold">{drawer.timeRangeLabel}</p>
      </div>

      <div className="mt-5 rounded-2xl border border-[var(--line)] bg-white/80 p-4">
        <p className="text-sm font-semibold">敏感级别：{sensitivityLabel(drawer.sensitivity)}</p>
        <p className="mt-3 text-sm leading-6 text-[var(--muted)]">
          {shouldMask ? "高敏感正文已遮蔽；显式查看会写入审计事件。" : drawer.excerpt}
        </p>
        {shouldMask ? (
          <button
            className="mt-3 rounded-full bg-[var(--accent)] px-4 py-2 text-sm font-semibold text-white"
            onClick={onReveal}
            type="button"
          >
            显式查看证据正文
          </button>
        ) : null}
      </div>
    </aside>
  );
}

function sensitivityLabel(level: EvidenceDrawerState["sensitivity"]) {
  if (level === "high") {
    return "高";
  }

  if (level === "medium") {
    return "中";
  }

  return "低";
}
