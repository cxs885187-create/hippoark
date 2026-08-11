import { demoAssetRecords, selectFamilyPreviewAssets } from "../assets/asset-review-model.ts";

export function FamilyPreview() {
  const assets = selectFamilyPreviewAssets(demoAssetRecords);

  return (
    <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">FAMILY PREVIEW</p>
        <h1 className="mt-4 text-4xl font-black tracking-[-0.05em] md:text-6xl">家庭共享预览</h1>
        <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
          这里只显示 `approved_for_family` 的生命故事和通俗说明；原始转录、Memory Persona、研究内部标签和未审核归因不会进入家庭交付。
        </p>
      </section>

      <section className="grid gap-4 md:grid-cols-2">
        {assets.map((asset) => (
          <article key={asset.id} className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
            <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">{asset.evidenceLevel}</p>
            <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">{asset.title}</h2>
            <p className="mt-4 text-base leading-8">{asset.body}</p>
            <p className="mt-4 rounded-2xl border border-[var(--line)] bg-white/80 p-4 font-data text-xs text-[var(--muted)]">
              证据时间段：{asset.timeRangeLabel}
            </p>
          </article>
        ))}
      </section>

      <section className="rounded-3xl border border-[var(--line)] bg-[var(--accent-soft)] p-5 text-sm leading-7 text-[var(--accent)] md:p-6">
        <p className="font-semibold">安全边界</p>
        <p className="mt-2">家庭端不展示原始转录、原始录音、Memory Persona、研究内部标签或非诊断性语言观察内部指标。</p>
      </section>
    </main>
  );
}
