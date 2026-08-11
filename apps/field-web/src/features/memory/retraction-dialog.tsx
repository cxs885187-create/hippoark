"use client";

import { useMemo, useState } from "react";

import {
  advanceRetractionRebuild,
  confirmRetraction,
  createRetractionDraft,
  MemoryBrowserState,
  RetractionScope,
  searchRetractionTargets,
} from "./memory-browser-model.ts";

const scopeOptions: Array<{ value: RetractionScope; label: string }> = [
  { value: "persona_claim", label: "Persona claim" },
  { value: "segment", label: "单片段" },
  { value: "interview", label: "访谈" },
  { value: "use_authorization", label: "用途授权" },
  { value: "subject_all", label: "受试者全部数据" },
];

export function RetractionDialog({
  onStateChange,
  state,
}: Readonly<{
  state: MemoryBrowserState;
  onStateChange: (nextState: MemoryBrowserState) => void;
}>) {
  const [query, setQuery] = useState("偏好慢节奏交流");
  const [scope, setScope] = useState<RetractionScope>("persona_claim");
  const [selectedTargetId, setSelectedTargetId] = useState("claim-slow-pace");
  const results = useMemo(() => searchRetractionTargets(state, query), [state, query]);
  const workflow = state.activeRetraction;

  function handlePrepareRetraction() {
    const targetId = selectedTargetId || results[0]?.claimId;

    if (!targetId) {
      return;
    }

    onStateChange(createRetractionDraft(state, { query, scope, targetId }));
  }

  function handleConfirmRetraction() {
    onStateChange(confirmRetraction(state, "researcher-a", "2026-08-11T10:10:00.000Z"));
  }

  function handleAdvance() {
    onStateChange(advanceRetractionRebuild(state));
  }

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="grid gap-4 md:grid-cols-[1fr_auto] md:items-start">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">RETRACTION</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">撤回工作台</h2>
          <p className="mt-2 text-sm leading-6 text-[var(--muted)]">
            支持按 subject、用途、evidence 或 Persona claim 搜索撤回目标；确认后重建事实、音频索引、场景、画像、资产草稿和导出包。
          </p>
        </div>
        {workflow?.status === "completed" ? (
          <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs font-semibold text-[var(--accent)]">撤回完成</span>
        ) : null}
      </div>

      <div className="mt-5 grid gap-3 md:grid-cols-[1fr_220px_auto]">
        <label className="grid gap-2 text-sm font-semibold" htmlFor="retraction-query">
          搜索撤回目标
          <input
            className="rounded-2xl border border-[var(--line)] bg-white/80 px-4 py-3 text-sm font-normal outline-none focus:border-[var(--accent)]"
            id="retraction-query"
            onChange={(event) => setQuery(event.target.value)}
            value={query}
          />
        </label>
        <label className="grid gap-2 text-sm font-semibold" htmlFor="retraction-scope">
          撤回范围
          <select
            className="rounded-2xl border border-[var(--line)] bg-white/80 px-4 py-3 text-sm font-normal outline-none focus:border-[var(--accent)]"
            id="retraction-scope"
            onChange={(event) => setScope(event.target.value as RetractionScope)}
            value={scope}
          >
            {scopeOptions.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <button
          className="self-end rounded-full bg-[var(--accent)] px-4 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-40"
          disabled={results.length === 0}
          onClick={handlePrepareRetraction}
          type="button"
        >
          生成撤回确认
        </button>
      </div>

      <div className="mt-4 grid gap-3">
        {results.length === 0 ? (
          <p className="rounded-2xl border border-dashed border-[var(--line)] p-4 text-sm text-[var(--muted)]">无可撤回搜索结果。</p>
        ) : (
          results.map((result) => (
            <label key={result.claimId} className="flex gap-3 rounded-2xl border border-[var(--line)] bg-white/80 p-4 text-sm">
              <input
                checked={selectedTargetId === result.claimId}
                name="retraction-target"
                onChange={() => setSelectedTargetId(result.claimId)}
                type="radio"
              />
              <span>
                <span className="font-semibold">命中：{result.label}</span>
                <span className="mt-1 block text-xs text-[var(--muted)]">
                  subject：{result.subjectId} · evidence：{result.evidenceIds.join(", ") || "缺失"}
                </span>
              </span>
            </label>
          ))
        )}
      </div>

      {workflow ? (
        <div className="mt-5 rounded-3xl border border-[var(--line)] bg-white/80 p-5">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <h3 className="text-lg font-black tracking-[-0.02em]">撤回确认：{workflow.scope}</h3>
              <p className="mt-1 font-data text-xs text-[var(--muted)]">targetId：{workflow.targetId}</p>
            </div>
            {workflow.status === "draft" ? (
              <button className="rounded-full bg-[var(--accent)] px-4 py-2 text-sm font-semibold text-white" onClick={handleConfirmRetraction} type="button">
                确认撤回并重建
              </button>
            ) : null}
            {workflow.status === "rebuilding" ? (
              <button className="rounded-full bg-[var(--accent)] px-4 py-2 text-sm font-semibold text-white" onClick={handleAdvance} type="button">
                完成完整性扫描
              </button>
            ) : null}
          </div>

          {workflow.status === "rebuilding" ? (
            <p className="mt-4 rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] p-4 text-sm font-semibold text-[var(--accent)]">
              重建中 · 完整性扫描剩余 {workflow.integrityScanRemaining} 项
            </p>
          ) : null}

          {workflow.affectedArtifacts.length > 0 ? (
            <div className="mt-4 grid gap-2 md:grid-cols-4">
              {workflow.affectedArtifacts.map((artifact) => (
                <p key={artifact.kind} className="rounded-2xl border border-[var(--line)] bg-white p-3 text-sm">
                  <span className="font-data text-xs text-[var(--muted)]">{artifact.kind}</span>
                  <span className="mt-1 block font-semibold">{artifact.status}</span>
                </p>
              ))}
            </div>
          ) : null}

          {workflow.status === "completed" && workflow.tombstone ? (
            <div className="mt-4 grid gap-3 rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] p-4 text-sm">
              <p className="font-semibold">撤回后原内容无法搜索</p>
              <p>重建状态可见：完整性扫描剩余 {workflow.integrityScanRemaining} 项</p>
              <p>审计记录不含敏感正文</p>
              <p className="font-data text-xs">Tombstone target：{workflow.tombstone.targetId}</p>
            </div>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
