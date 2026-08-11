import { AppFrame } from "@/components/app-frame";
import { ResearcherSessionGate } from "@/features/auth/researcher-session-gate";
import { BackupPanel } from "@/features/data/backup-panel";
import { ExportPanel } from "@/features/data/export-panel";

export default function DataPage() {
  return (
    <ResearcherSessionGate>
      <AppFrame>
        <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
          <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
            <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">DATA</p>
            <h1 className="mt-4 text-4xl font-black tracking-[-0.05em] md:text-6xl">数据导出、备份与恢复</h1>
            <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
              按用途授权导出，默认加密；整站撤回失败时保持不可见，备份恢复先验证再切换 active data pointer。
            </p>
          </section>
          <ExportPanel />
          <BackupPanel />
        </main>
      </AppFrame>
    </ResearcherSessionGate>
  );
}
