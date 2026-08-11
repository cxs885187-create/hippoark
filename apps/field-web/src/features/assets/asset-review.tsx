import { buildAssetReviewRows, demoAssetRecords } from "./asset-review-model.ts";

export function AssetReview() {
  const rows = buildAssetReviewRows(demoAssetRecords);

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ASSET CURATOR</p>
      <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">一源双流资产审核</h2>
      <p className="mt-3 max-w-3xl text-sm leading-6 text-[var(--muted)]">
        资产流和语言分析流消费同一个已批准 source span，但使用独立 job、独立状态和独立重试。事实层必须带来源；
        归因层标记 model_interpretation；智慧层保留原句与音频时间段。
      </p>

      <div className="mt-5 grid gap-3">
        {rows.map((row) => (
          <article key={row.id} className="rounded-2xl border border-[var(--line)] bg-white/80 p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h3 className="text-lg font-black tracking-[-0.02em]">{row.title}</h3>
                <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{row.body}</p>
              </div>
              <div className="flex flex-wrap gap-2">
                <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs font-semibold text-[var(--accent)]">
                  {row.evidenceBadge}
                </span>
                <span className="rounded-full border border-[var(--line)] px-3 py-1 text-xs font-semibold">{row.reviewBadge}</span>
              </div>
            </div>
            <p className="mt-3 font-data text-xs text-[var(--muted)]">
              {row.sourceLabel} · {row.timeRangeLabel}
            </p>
          </article>
        ))}
      </div>
    </section>
  );
}
