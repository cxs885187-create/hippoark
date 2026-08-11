"use client";

import { useMemo, useState } from "react";

import { formatTranscriptRange } from "../memory/memory-browser-model.ts";
import {
  addManualPiiFinding,
  adjustPiiFindingRange,
  approveTranscriptForMemory,
  confirmPiiFinding,
  createDemoTranscriptReviewState,
  createTranscriptRevision,
  evaluateTranscriptApproval,
  markPiiFindingFalsePositive,
  markTranscriptSegmentReviewed,
  selectTranscriptSegment,
} from "./audio-transcript-review-model.ts";
import { RedactionReview } from "./redaction-review";

export function AudioTranscriptReview() {
  const [state, setState] = useState(() => createDemoTranscriptReviewState());
  const [revisionDraft, setRevisionDraft] = useState("Synthetic revised transcript: participant prefers a slower conversational pace.");
  const selectedSegment = state.segments.find((segment) => segment.id === state.selectedSegmentId) ?? state.segments[0];
  const approvalGate = useMemo(() => evaluateTranscriptApproval(state), [state]);
  const reviewedCount = state.reviewedSegmentIds.length;

  function handleCreateRevision() {
    if (!selectedSegment || !revisionDraft.trim()) {
      return;
    }

    setState((current) =>
      createTranscriptRevision(current, {
        revisionId: `rev-${current.revisions.length + 1}`,
        segmentId: selectedSegment.id,
        editedText: revisionDraft.trim(),
        authorRole: "researcher",
        reason: "人工复核后修订语义",
        createdAt: "2026-08-11T10:00:00.000Z",
      }),
    );
  }

  function handleAddManualPiiFinding() {
    const segmentId = state.selectedSegmentId ?? state.segments[0]?.id;

    if (!segmentId) {
      return;
    }

    setState((current) =>
      addManualPiiFinding(current, {
        id: `pii-manual-${current.piiFindings.length + 1}`,
        segmentId,
        kind: "custom",
        startOffset: 30,
        endOffset: 34,
        text: "demo",
        replacement: `CUSTOM_${current.piiFindings.length + 1}`,
      }),
    );
  }

  function handleApprove() {
    setState((current) => approveTranscriptForMemory(current, "researcher-a", "2026-08-11T10:05:00.000Z"));
  }

  return (
    <main className="mx-auto grid max-w-7xl gap-5 px-5 py-6 md:px-8 md:py-10">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">TRANSCRIPT REVIEW</p>
        <div className="mt-4 grid gap-4 md:grid-cols-[1fr_auto] md:items-end">
          <div>
            <h1 className="text-4xl font-black tracking-[-0.05em] md:text-6xl">转录复核与 Memory 准入</h1>
            <p className="mt-4 max-w-3xl text-base leading-7 text-[var(--muted)]">
              研究员在这里核对音频时间轴、保留机器原文、创建人工 revision，并完成 PII Finding 后再批准进入 Memory。
            </p>
          </div>
          <div className="rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-5 py-4">
            <p className="font-data text-xs tracking-[0.12em] text-[var(--accent)]">AUDIO POSITION</p>
            <p className="mt-1 text-lg font-black">{formatSeconds(state.audioPositionSeconds)}</p>
          </div>
        </div>
      </section>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,1.05fr)_minmax(380px,0.95fr)]">
        <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ALIGNMENT</p>
              <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">音频-转录对齐</h2>
              <p className="mt-2 text-sm leading-6 text-[var(--muted)]">点击任一 segment，会把音频定位到该段起始时间。</p>
            </div>
            <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-xs font-semibold text-[var(--accent)]">
              已复核 {reviewedCount}/{state.segments.length}
            </span>
          </div>

          <div className="mt-5 grid gap-3">
            {state.segments.map((segment) => (
              <article
                key={segment.id}
                className={`rounded-2xl border p-4 transition ${
                  state.selectedSegmentId === segment.id
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "border-[var(--line)] bg-white/80"
                }`}
              >
                <button
                  className="w-full text-left"
                  onClick={() => setState((current) => selectTranscriptSegment(current, segment.id))}
                  type="button"
                >
                  <span className="font-data text-xs text-[var(--muted)]">
                    {segment.id} · {formatTranscriptRange({ startSeconds: segment.startSeconds, endSeconds: segment.endSeconds })}
                  </span>
                  <span className="mt-2 block text-sm leading-6">{segment.machineText}</span>
                  <span className="mt-2 block text-xs text-[var(--muted)]">机器置信度：{Math.round(segment.confidence * 100)}%</span>
                </button>
                <button
                  className="mt-3 rounded-full border border-[var(--line)] px-3 py-2 text-xs font-semibold"
                  onClick={() => setState((current) => markTranscriptSegmentReviewed(current, segment.id))}
                  type="button"
                >
                  标记片段已复核
                </button>
              </article>
            ))}
          </div>
        </section>

        <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">REVISION LEDGER</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">人工修订账本</h2>
          <p className="mt-2 text-sm leading-6 text-[var(--muted)]">人工修订只新增 revision，不覆盖机器原文，便于后续审计和软著材料边界说明。</p>
          <label className="mt-4 block text-sm font-semibold" htmlFor="revision-draft">
            修订文本
          </label>
          <textarea
            className="mt-2 min-h-28 w-full rounded-2xl border border-[var(--line)] bg-white/80 p-3 text-sm leading-6 outline-none focus:border-[var(--accent)]"
            id="revision-draft"
            onChange={(event) => setRevisionDraft(event.target.value)}
            value={revisionDraft}
          />
          <button
            className="mt-3 rounded-full bg-[var(--accent)] px-4 py-2 text-sm font-semibold text-white"
            onClick={handleCreateRevision}
            type="button"
          >
            创建 revision
          </button>

          <div className="mt-5 grid gap-3">
            {state.revisions.length === 0 ? (
              <p className="rounded-2xl border border-dashed border-[var(--line)] p-4 text-sm text-[var(--muted)]">尚无人工 revision。</p>
            ) : (
              state.revisions.map((revision) => (
                <article key={revision.id} className="rounded-2xl border border-[var(--line)] bg-white/80 p-4">
                  <p className="font-data text-xs text-[var(--muted)]">{revision.id}</p>
                  <p className="mt-2 text-sm leading-6">{revision.editedText}</p>
                  <p className="mt-2 text-xs text-[var(--muted)]">来源 segment：{revision.segmentId}</p>
                </article>
              ))
            )}
          </div>
        </section>
      </div>

      <RedactionReview
        findings={state.piiFindings}
        onAddManual={handleAddManualPiiFinding}
        onAdjust={(findingId) =>
          setState((current) => adjustPiiFindingRange(current, findingId, { startOffset: 18, endOffset: 28, text: "Sample range" }))
        }
        onConfirm={(findingId) => setState((current) => confirmPiiFinding(current, findingId, "PERSON_1"))}
        onFalsePositive={(findingId) =>
          setState((current) => markPiiFindingFalsePositive(current, findingId, "合成样例，不含真实身份信息"))
        }
      />

      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
        <div className="grid gap-4 md:grid-cols-[1fr_auto] md:items-center">
          <div>
            <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">MEMORY GATE</p>
            <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">批准进入 Memory</h2>
            <p className="mt-2 text-sm leading-6 text-[var(--muted)]">
              {approvalGate.canApprove ? "复核完成，可以进入 Memory。" : approvalGate.blockers.join("；")}
            </p>
          </div>
          <button
            className="rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-40"
            disabled={!approvalGate.canApprove}
            onClick={handleApprove}
            type="button"
          >
            批准进入 Memory
          </button>
        </div>
        {state.approvalStatus === "approved_for_memory" ? (
          <p className="mt-4 rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] p-4 text-sm font-semibold text-[var(--accent)]">
            已批准进入 Memory · 审核人：{state.approvedBy}
          </p>
        ) : null}
      </section>
    </main>
  );
}

function formatSeconds(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;

  return `${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
}
