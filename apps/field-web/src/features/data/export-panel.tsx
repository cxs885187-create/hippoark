const exportScopes = [
  {
    label: "家庭导出",
    body: "只包含 approved_for_family 的生命故事和通俗说明；不包含 raw-audio、内部 Prompt 或原始日志。",
  },
  {
    label: "比赛演示",
    body: "只导出合成或已授权展示材料，保留 schema version、consent version、对象清单和文件 hash。",
  },
  {
    label: "研究副本",
    body: "仅研究员可见，按 consent scope allowlist 输出，生成 audit-export-* 审计编号。",
  },
];

export function ExportPanel() {
  return (
    <section className="rounded-3xl border border-[var(--line)] bg-white p-5 shadow-sm md:p-7">
      <div className="flex flex-col justify-between gap-3 md:flex-row md:items-end">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">AUTHORIZED EXPORT</p>
          <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">用途授权导出</h2>
        </div>
        <span className="rounded-full border border-[var(--line)] px-3 py-1 text-xs text-[var(--muted)]">
          默认加密 · 不含接口密钥 / 内部 Prompt
        </span>
      </div>
      <div className="mt-5 grid gap-3 md:grid-cols-3">
        {exportScopes.map((scope) => (
          <article key={scope.label} className="rounded-2xl border border-[var(--line)] bg-[var(--surface)] p-4">
            <h3 className="text-sm font-bold">{scope.label}</h3>
            <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{scope.body}</p>
          </article>
        ))}
      </div>
    </section>
  );
}
