import { buildPersonalTrendSummary, demoPersonalTrendInput } from "./personal-trend-model.ts";

export function PersonalTrend() {
  const summary = buildPersonalTrendSummary(demoPersonalTrendInput);

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LANGUAGE OBSERVATION</p>
      <div className="mt-3 grid gap-4 md:grid-cols-[1fr_auto] md:items-start">
        <div>
          <h2 className="text-2xl font-black tracking-[-0.03em]">非诊断性语言观察</h2>
          <p className="mt-3 max-w-3xl text-sm leading-6 text-[var(--muted)]">
            只展示确定性语言指标和样本质量，不展示人群医学阈值，不输出疾病诊断。反馈事件、未批准转录和 Agent 话术不会计入指标。
          </p>
        </div>
        <span className="rounded-full bg-[var(--accent-soft)] px-4 py-2 text-sm font-semibold text-[var(--accent)]">
          {summary.comparisonLabel}
        </span>
      </div>

      <div className="mt-5 grid gap-3 md:grid-cols-3">
        {summary.metrics.map((metric) => (
          <article key={metric.label} className="rounded-2xl border border-[var(--line)] bg-white/80 p-4">
            <p className="text-sm font-semibold text-[var(--muted)]">{metric.label}</p>
            <p className="mt-2 text-3xl font-black tracking-[-0.04em]">{metric.value}</p>
            <p className="mt-3 font-data text-xs text-[var(--muted)]">
              {metric.algorithmVersion} · {metric.sourceSegmentIds.join(", ")}
            </p>
          </article>
        ))}
      </div>

      <div className="mt-5 grid gap-3 md:grid-cols-2">
        <p className="rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm leading-6">
          <span className="font-semibold">研究条件：</span>
          {summary.researchConditionLabel}
        </p>
        <p className="rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm leading-6">
          <span className="font-semibold">样本质量：</span>
          {summary.qualityRecommendation}
        </p>
      </div>
      <p className="mt-4 text-xs leading-6 text-[var(--muted)]">
        人群医学阈值：{summary.populationThresholdLabel ?? "不展示"}。本页用于研究复核，不构成医学判断。
      </p>
    </section>
  );
}
