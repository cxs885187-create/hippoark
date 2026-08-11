"use client";

import { useMemo, useState } from "react";

import { EvidenceDrawer } from "./evidence-drawer";
import {
  createDemoMemoryChain,
  createMemoryBrowserState,
  evaluateMemoryExportGate,
  getSelectedSubject,
  openClaimEvidenceDrawer,
  openPersonaClaim,
  revealEvidenceExcerpt,
  selectMemorySubject,
} from "./memory-browser-model.ts";
import { RetractionDialog } from "./retraction-dialog";

export function MemoryBrowser() {
  const [state, setState] = useState(() =>
    createMemoryBrowserState({
      subjects: createDemoMemoryChain(),
      subjectId: "subject-a",
    }),
  );
  const [isDrawerOpen, setIsDrawerOpen] = useState(false);
  const selectedSubject = getSelectedSubject(state);
  const exportGate = useMemo(() => evaluateMemoryExportGate(selectedSubject), [selectedSubject]);
  const drawer = isDrawerOpen ? openClaimEvidenceDrawer(state) : null;
  const visibleClaims = selectedSubject.personaClaims.filter((claim) => !state.retractedClaimIds.includes(claim.id));
  const revealed = drawer?.evidenceId ? state.revealedEvidenceIds.includes(drawer.evidenceId) : false;

  function handleSelectSubject(subjectId: string) {
    setState((current) => selectMemorySubject(current, subjectId));
    setIsDrawerOpen(false);
  }

  function handleSelectClaim(claimId: string) {
    setState((current) => openPersonaClaim(current, claimId));
    setIsDrawerOpen(false);
  }

  function handleRevealEvidence() {
    if (!drawer?.evidenceId) {
      return;
    }

    setState((current) => revealEvidenceExcerpt(current, drawer.evidenceId ?? ""));
  }

  return (
    <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">MEMORY BROWSER</p>
        <div className="mt-4 grid gap-4 md:grid-cols-[1fr_auto] md:items-end">
          <div>
            <h1 className="text-4xl font-black tracking-[-0.05em] md:text-6xl">受试者 Memory 下钻</h1>
            <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
              从 subject 列表进入 L0/L1/L2/L3 记忆链；每条 Persona claim 都必须能下钻到 Scene、Atom、Evidence 和 transcript time range。
            </p>
          </div>
          <div className="rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-5 py-4">
            <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">EXPORT GATE</p>
            <p className="mt-1 text-lg font-black">{exportGate.canExport ? "可发布" : "不可发布"}</p>
          </div>
        </div>
      </section>

      <div className="grid gap-5 lg:grid-cols-[280px_minmax(0,1fr)]">
        <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm">
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">SUBJECTS</p>
          <h2 className="mt-2 text-xl font-black">受试者</h2>
          <div className="mt-4 grid gap-2">
            {state.subjects.map((subject) => (
              <button
                key={subject.id}
                className={`rounded-2xl border px-4 py-3 text-left text-sm transition ${
                  state.selectedSubjectId === subject.id
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                    : "border-[var(--line)] bg-white/80"
                }`}
                onClick={() => handleSelectSubject(subject.id)}
                type="button"
              >
                {subject.displayCode}
              </button>
            ))}
          </div>
          {!exportGate.canExport ? (
            <div className="mt-4 rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm leading-6 text-[var(--warning)]">
              {exportGate.blockers.join("；")}
            </div>
          ) : null}
        </section>

        <section className="grid gap-4 rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
          <div>
            <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">CHAIN</p>
            <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">{selectedSubject.displayCode}</h2>
          </div>
          <div className="grid gap-4 xl:grid-cols-4">
            <MemoryColumn
              eyebrow="L0 EVIDENCE"
              items={selectedSubject.evidence.map((entry) => ({
                id: entry.id,
                title: entry.id,
                meta: `${entry.transcriptId} · ${entry.reviewStatus}`,
              }))}
              title="证据片段"
            />
            <MemoryColumn
              eyebrow="L1 ATOM"
              items={selectedSubject.atoms.map((entry) => ({
                id: entry.id,
                title: entry.title,
                meta: `confidence ${Math.round(entry.confidence * 100)}% · ${entry.sensitivity}`,
              }))}
              title="Memory Atom"
            />
            <MemoryColumn
              eyebrow="L2 SCENE"
              items={selectedSubject.scenes.map((entry) => ({
                id: entry.id,
                title: entry.title,
                meta: `confidence ${Math.round(entry.confidence * 100)}% · ${entry.reviewStatus}`,
              }))}
              title="Scene"
            />
            <div className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
              <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">L3 PERSONA</p>
              <h3 className="mt-2 font-black">Persona claim</h3>
              <div className="mt-3 grid gap-2">
                {visibleClaims.length === 0 ? (
                  <p className="rounded-xl border border-dashed border-[var(--line)] p-3 text-sm text-[var(--muted)]">相关画像已撤回。</p>
                ) : (
                  visibleClaims.map((claim) => (
                    <article key={claim.id} className="rounded-xl border border-[var(--line)] bg-white p-3">
                      <button
                        className="text-left text-sm font-semibold"
                        onClick={() => handleSelectClaim(claim.id)}
                        type="button"
                      >
                        {claim.text}
                      </button>
                      <p className="mt-1 text-xs leading-5 text-[var(--muted)]">
                        召回原因：{claim.recallReason} · 冲突：{claim.conflicts.length === 0 ? "无" : claim.conflicts.join("、")}
                      </p>
                      {state.selectedClaimId === claim.id ? (
                        <button
                          className="mt-3 rounded-full bg-[var(--accent)] px-3 py-2 text-xs font-semibold text-white"
                          onClick={() => setIsDrawerOpen(true)}
                          type="button"
                        >
                          查看来源
                        </button>
                      ) : null}
                    </article>
                  ))
                )}
              </div>
            </div>
          </div>
        </section>
      </div>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
        <EvidenceDrawer drawer={drawer} onReveal={handleRevealEvidence} revealed={revealed} />
        <RetractionDialog onStateChange={setState} state={state} />
      </div>

      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">AUDIT</p>
        <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">审计事件</h2>
        <div className="mt-4 grid gap-2">
          {state.auditEvents.slice(-8).map((event) => (
            <p key={event} className="font-data rounded-2xl border border-[var(--line)] bg-white/80 p-3 text-xs text-[var(--muted)]">
              {event}
            </p>
          ))}
        </div>
      </section>
    </main>
  );
}

function MemoryColumn({
  eyebrow,
  items,
  title,
}: Readonly<{
  eyebrow: string;
  title: string;
  items: Array<{ id: string; title: string; meta: string }>;
}>) {
  return (
    <div className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
      <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">{eyebrow}</p>
      <h3 className="mt-2 font-black">{title}</h3>
      <div className="mt-3 grid gap-2">
        {items.length === 0 ? (
          <p className="rounded-xl border border-dashed border-[var(--line)] p-3 text-sm text-[var(--muted)]">暂无可发布内容。</p>
        ) : (
          items.map((item) => (
            <article key={item.id} className="rounded-xl border border-[var(--line)] bg-white p-3">
              <p className="text-sm font-semibold">{item.title}</p>
              <p className="mt-1 text-xs text-[var(--muted)]">{item.meta}</p>
            </article>
          ))
        )}
      </div>
    </div>
  );
}
