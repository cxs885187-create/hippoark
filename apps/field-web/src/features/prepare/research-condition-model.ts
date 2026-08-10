export type OperatorMode = "manual_researcher" | "wizard_of_oz" | "supervised_agent";

export type FeedbackPolicy = "neutral" | "encouragement_disclosed";

export type ResearchCondition = {
  subjectId: string;
  protocolId: string;
  operatorMode: OperatorMode;
  feedbackPolicy: FeedbackPolicy;
  separatesFeedbackFromActualProgress: boolean;
  conditionVersion: string;
};

export type BuildResearchConditionInput = {
  subjectId: string;
  protocolId: string;
  operatorMode: OperatorMode;
  encouragementEnabled: boolean;
  previousVersion: number;
};

export const operatorModeOptions: Array<{ id: OperatorMode; label: string; description: string }> = [
  {
    id: "manual_researcher",
    label: "研究员手动",
    description: "智能体不主动生成话术，所有对话由研究员直接控制。",
  },
  {
    id: "wizard_of_oz",
    label: "绿野仙踪",
    description: "系统记录为实验条件，老人端只看到经过研究员确认的话术。",
  },
  {
    id: "supervised_agent",
    label: "受监督智能体",
    description: "智能体可提出候选追问，但必须经过安全 Gate 和研究员接管机制。",
  },
];

export function buildResearchCondition({
  subjectId,
  protocolId,
  operatorMode,
  encouragementEnabled,
  previousVersion,
}: BuildResearchConditionInput): ResearchCondition {
  return {
    subjectId,
    protocolId,
    operatorMode,
    feedbackPolicy: encouragementEnabled ? "encouragement_disclosed" : "neutral",
    separatesFeedbackFromActualProgress: true,
    conditionVersion: `${subjectId}-condition-v${previousVersion + 1}`,
  };
}
