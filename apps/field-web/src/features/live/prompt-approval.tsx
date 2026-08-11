"use client";

import { useState } from "react";

import type { CandidatePrompt } from "./event-stream.ts";

type PromptApprovalProps = {
  prompt: CandidatePrompt | null;
  busy?: boolean;
  onApprove: () => void;
  onEdit: (prompt: string) => void;
  onReject: () => void;
  onStop: () => void;
  onSwitchTopic: () => void;
};

const safetyLabels: Record<CandidatePrompt["safety"], string> = {
  blocked: "Safety Gate 已阻止",
  passed: "Safety Gate 已通过",
  pending: "Safety Gate 待重新检查",
};

const statusLabels: Record<CandidatePrompt["status"], string> = {
  approved: "已批准",
  blocked: "已阻断",
  pending: "等待研究员决定",
  rejected: "已拒绝",
  stopped: "已停止",
  switching_topic: "正在换话题",
};

export function PromptApproval({
  busy = false,
  onApprove,
  onEdit,
  onReject,
  onStop,
  onSwitchTopic,
  prompt,
}: Readonly<PromptApprovalProps>) {
  if (!prompt) {
    return (
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">PROMPT APPROVAL</p>
        <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">候选话术</h2>
        <p className="mt-4 text-sm leading-6 text-[var(--muted)]">当前没有待审批候选话术。</p>
      </section>
    );
  }

  return (
    <PromptApprovalForm
      busy={busy}
      key={prompt.decisionId}
      onApprove={onApprove}
      onEdit={onEdit}
      onReject={onReject}
      onStop={onStop}
      onSwitchTopic={onSwitchTopic}
      prompt={prompt}
    />
  );
}

function PromptApprovalForm({
  busy,
  onApprove,
  onEdit,
  onReject,
  onStop,
  onSwitchTopic,
  prompt,
}: Readonly<PromptApprovalProps & { prompt: CandidatePrompt }>) {
  const [draft, setDraft] = useState(prompt.prompt);

  const canApprove = prompt.safety === "passed" && prompt.status === "pending" && !busy;
  const canDecide = prompt.status === "pending" && !busy;
  const canEdit = draft.trim().length > 0 && draft !== prompt.prompt && !busy;

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">PROMPT APPROVAL</p>
          <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">候选话术</h2>
        </div>
        <div className="flex flex-wrap gap-2 text-xs">
          <span className="rounded-full bg-[var(--accent-soft)] px-3 py-1 text-[var(--accent)]">
            {safetyLabels[prompt.safety]}
          </span>
          <span className="rounded-full border border-[var(--line)] px-3 py-1">{statusLabels[prompt.status]}</span>
        </div>
      </div>

      <div className="mt-5 rounded-2xl border border-[var(--line)] bg-white/70 p-4">
        <p className="text-xs text-[var(--muted)]">候选话术及原因</p>
        <p className="mt-2 text-xl font-semibold leading-8">{prompt.prompt}</p>
        <p className="mt-3 text-sm leading-6 text-[var(--muted)]">{prompt.reason}</p>
        {prompt.supersedesDecisionId ? (
          <p className="mt-2 font-data text-xs text-[var(--warning)]">
            已失效旧决策：{prompt.supersedesDecisionId}
          </p>
        ) : null}
      </div>

      <label className="mt-5 block text-sm font-semibold" htmlFor="candidate-prompt-edit">
        编辑候选话术
      </label>
      <textarea
        className="mt-2 min-h-28 w-full rounded-2xl border border-[var(--line)] bg-white p-4 text-base leading-7 outline-none focus:border-[var(--accent)]"
        id="candidate-prompt-edit"
        onChange={(event) => setDraft(event.target.value)}
        value={draft}
      />

      <div className="mt-5 flex flex-wrap gap-3">
        <button
          className="rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-45"
          disabled={!canApprove}
          onClick={onApprove}
          type="button"
        >
          批准发送
        </button>
        <button
          className="rounded-full border border-[var(--line)] bg-white px-5 py-3 text-sm font-semibold disabled:cursor-not-allowed disabled:opacity-45"
          disabled={!canEdit}
          onClick={() => onEdit(draft)}
          type="button"
        >
          编辑后重新检查
        </button>
        <button
          className="rounded-full border border-[var(--line)] bg-white px-5 py-3 text-sm font-semibold disabled:cursor-not-allowed disabled:opacity-45"
          disabled={!canDecide}
          onClick={onReject}
          type="button"
        >
          拒绝
        </button>
        <button
          className="rounded-full border border-[var(--line)] bg-white px-5 py-3 text-sm font-semibold disabled:cursor-not-allowed disabled:opacity-45"
          disabled={!canDecide}
          onClick={onSwitchTopic}
          type="button"
        >
          换个话题
        </button>
        <button
          className="rounded-full border border-[var(--line)] bg-white px-5 py-3 text-sm font-semibold text-[var(--warning)] disabled:cursor-not-allowed disabled:opacity-45"
          disabled={!canDecide}
          onClick={onStop}
          type="button"
        >
          停止话术
        </button>
      </div>
    </section>
  );
}
