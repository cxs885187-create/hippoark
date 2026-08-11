const withdrawalSteps = [
  "冻结对外访问",
  "撤回事实对象",
  "清除证据文件",
  "清除 Memory/索引",
  "重建 Scene/Persona",
  "作废导出包",
  "扫描缓存/日志",
  "写入无正文完成记录",
];

export function BackupPanel() {
  return (
    <section className="grid gap-5 lg:grid-cols-[1.05fr_0.95fr]">
      <article className="rounded-3xl border border-[var(--line)] bg-white p-5 shadow-sm md:p-7">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">WITHDRAWAL</p>
        <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">整站撤回编排</h2>
        <ol className="mt-5 grid gap-2 text-sm text-[var(--muted)]">
          {withdrawalSteps.map((step, index) => (
            <li key={step} className="flex items-center gap-3 rounded-2xl bg-[var(--surface)] px-4 py-3">
              <span className="font-data text-xs text-[var(--accent)]">{String(index + 1).padStart(2, "0")}</span>
              <span>{step}</span>
            </li>
          ))}
        </ol>
        <p className="mt-4 text-sm leading-6 text-[var(--muted)]">
          任一子步骤失败时，受试者保持 hidden，并进入人工补救状态；完成记录不保存正文。
        </p>
      </article>
      <article className="rounded-3xl border border-[var(--line)] bg-white p-5 shadow-sm md:p-7">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">BACKUP / RESTORE</p>
        <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">加密备份与恢复</h2>
        <div className="mt-5 space-y-3 text-sm leading-6 text-[var(--muted)]">
          <p>备份包包含 hippo.db 一致性快照、证据文件、manifest、版本和 hash；memory.db 恢复后重建。</p>
          <p>恢复先写入新目录并验证 file hash，确认无失败后再切换 active data pointer。</p>
          <p>错误密码或 hash 失败不会切换 active data pointer。</p>
        </div>
      </article>
    </section>
  );
}
