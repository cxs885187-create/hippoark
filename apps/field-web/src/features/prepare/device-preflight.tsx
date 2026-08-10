"use client";

import { PreflightCheckId, PreflightStatus, preflightCatalog } from "./session-launcher-model.ts";

export function DevicePreflight({
  checks,
  onChange,
}: {
  checks: Record<PreflightCheckId, PreflightStatus>;
  onChange: (id: PreflightCheckId, status: PreflightStatus) => void;
}) {
  return (
    <section className="rounded-3xl border border-[var(--line)] bg-white p-6 shadow-sm">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">PREFLIGHT</p>
      <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">设备预检与启动 Gate</h2>
      <p className="mt-3 text-sm leading-7 text-[var(--muted)]">
        事实账本、密钥、麦克风、试录回放和磁盘是硬门禁；ASR、模型和 Memory 不可用时进入人工降级模式。
      </p>
      <div className="mt-5 grid gap-3">
        {preflightCatalog.map((check) => (
          <div className="rounded-2xl border border-[var(--line)] px-4 py-4" key={check.id}>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <span>
                <span className="font-semibold">{check.label}</span>
                <span className="ml-2 rounded-full bg-[var(--accent-soft)] px-2 py-1 text-xs text-[var(--accent)]">
                  {check.gate === "hard" ? "硬门禁" : "可降级"}
                </span>
              </span>
              <span className="text-sm text-[var(--muted)]">当前：{statusLabel(checks[check.id])}</span>
            </div>
            <div className="mt-3 flex gap-2">
              <button
                className="rounded-full border border-[var(--line)] px-3 py-2 text-xs font-semibold hover:border-[var(--accent)]"
                onClick={() => onChange(check.id, "pass")}
                type="button"
              >
                标记通过
              </button>
              <button
                className="rounded-full border border-[var(--line)] px-3 py-2 text-xs font-semibold hover:border-[var(--accent)]"
                onClick={() => onChange(check.id, "fail")}
                type="button"
              >
                标记失败
              </button>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function statusLabel(status: PreflightStatus): string {
  if (status === "pass") {
    return "通过";
  }

  if (status === "fail") {
    return "失败";
  }

  return "未检查";
}
