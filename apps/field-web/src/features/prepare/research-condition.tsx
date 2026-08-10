"use client";

import { useState } from "react";

import { buildResearchCondition, operatorModeOptions, OperatorMode, ResearchCondition as ResearchConditionRecord } from "./research-condition-model.ts";

export type ResearchConditionApi = {
  setCondition(condition: ResearchConditionRecord): Promise<ResearchConditionRecord>;
};

const localResearchConditionApi: ResearchConditionApi = {
  async setCondition(condition) {
    return condition;
  },
};

export function ResearchCondition({
  api = localResearchConditionApi,
  subjectId,
  onConditionChange,
}: {
  api?: ResearchConditionApi;
  subjectId: string;
  onConditionChange?: (condition: ResearchConditionRecord) => void;
}) {
  const [operatorMode, setOperatorMode] = useState<OperatorMode>("supervised_agent");
  const [encouragementEnabled, setEncouragementEnabled] = useState(false);
  const [previousVersion, setPreviousVersion] = useState(0);
  const [status, setStatus] = useState("尚未确认研究条件");

  async function confirm() {
    const condition = buildResearchCondition({
      subjectId,
      protocolId: "oral-memory-v1",
      operatorMode,
      encouragementEnabled,
      previousVersion,
    });
    const saved = await api.setCondition(condition);

    setPreviousVersion((version) => version + 1);
    setStatus(`已固定 ${saved.conditionVersion}`);
    onConditionChange?.(saved);
  }

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-white p-6 shadow-sm">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">CONDITION</p>
      <h2 className="mt-3 text-2xl font-black tracking-[-0.03em]">研究条件</h2>
      <p className="mt-3 text-sm leading-7 text-[var(--muted)]">先固定研究条件，再启动访谈；鼓励性反馈必须单独披露。</p>
      <div className="mt-5 grid gap-3">
        {operatorModeOptions.map((option) => (
          <label className="rounded-2xl border border-[var(--line)] px-4 py-4" key={option.id}>
            <span className="flex items-center gap-3 font-semibold">
              <input
                checked={operatorMode === option.id}
                className="h-5 w-5 accent-[var(--accent)]"
                name="operatorMode"
                onChange={() => setOperatorMode(option.id)}
                type="radio"
              />
              {option.label}
            </span>
            <span className="mt-2 block text-sm leading-6 text-[var(--muted)]">{option.description}</span>
          </label>
        ))}
        <label className="rounded-2xl border border-[var(--line)] px-4 py-4">
          <span className="flex items-center gap-3 font-semibold">
            <input
              checked={encouragementEnabled}
              className="h-5 w-5 accent-[var(--accent)]"
              onChange={() => setEncouragementEnabled((value) => !value)}
              type="checkbox"
            />
            使用鼓励性反馈
          </span>
          <span className="mt-2 block text-sm leading-6 text-[var(--muted)]">鼓励只记录为 feedback_event，不计入真实采集进度。</span>
        </label>
      </div>
      <button className="mt-5 rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white" onClick={confirm} type="button">
        确认研究条件
      </button>
      <p className="mt-3 text-sm text-[var(--muted)]" role="status">
        {status}
      </p>
    </section>
  );
}
