export type PersonalTrendMetric = {
  label: string;
  value: string;
  sourceSegmentIds: string[];
  algorithmVersion: string;
};

export type PersonalTrendInput = {
  comparisonLabel: string;
  sampleQuality: number;
  operatorMode: "wizard_of_oz_supervised" | "manual_researcher";
  feedbackStrategy: "neutral_prompt" | "encouragement";
  metrics: PersonalTrendMetric[];
};

export type PersonalTrendSummary = {
  comparisonLabel: string;
  populationThresholdLabel: string | null;
  qualityRecommendation: string;
  researchConditionLabel: string;
  metrics: PersonalTrendMetric[];
};

export const demoPersonalTrendInput: PersonalTrendInput = {
  comparisonLabel: "本次与个人基线相比",
  sampleQuality: 0.62,
  operatorMode: "wizard_of_oz_supervised",
  feedbackStrategy: "neutral_prompt",
  metrics: [
    {
      label: "有效词数",
      value: "23",
      sourceSegmentIds: ["segment-1"],
      algorithmVersion: "hippo-language-observation-v1",
    },
    {
      label: "平均话语长度",
      value: "11.5",
      sourceSegmentIds: ["segment-1"],
      algorithmVersion: "hippo-language-observation-v1",
    },
    {
      label: "话题维持",
      value: "稳定",
      sourceSegmentIds: ["segment-1"],
      algorithmVersion: "hippo-language-observation-v1",
    },
  ],
};

export function buildPersonalTrendSummary(input: PersonalTrendInput): PersonalTrendSummary {
  return {
    comparisonLabel: input.comparisonLabel,
    populationThresholdLabel: null,
    qualityRecommendation: input.sampleQuality < 0.7 ? "建议复核录音质量" : "样本质量可比",
    researchConditionLabel: `${operatorModeLabel(input.operatorMode)} · 反馈策略：${feedbackStrategyLabel(input.feedbackStrategy)}`,
    metrics: input.metrics,
  };
}

function operatorModeLabel(mode: PersonalTrendInput["operatorMode"]) {
  if (mode === "wizard_of_oz_supervised") {
    return "绿野仙踪/受监督模式";
  }

  return "研究员手动模式";
}

function feedbackStrategyLabel(strategy: PersonalTrendInput["feedbackStrategy"]) {
  if (strategy === "encouragement") {
    return "鼓励反馈";
  }

  return "中性提示";
}
