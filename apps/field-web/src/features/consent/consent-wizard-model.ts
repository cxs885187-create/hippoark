export type ConsentScopeId =
  | "audio_recording"
  | "transcription"
  | "local_agent_use"
  | "language_research"
  | "knowledge_asset"
  | "family_sharing"
  | "research_export"
  | "competition_demo"
  | "external_model";

export type ConsentScope = {
  id: ConsentScopeId;
  label: string;
  description: string;
  requiredForCollection: boolean;
};

export type ConsentConfirmation = {
  subjectId: string;
  scopes: string[];
  consentVersion: string;
  disclosureVersion: string;
  confirmedAt: string;
};

export type BuildConsentConfirmationInput = {
  subjectId: string;
  selectedScopes: ConsentScopeId[];
  previousVersion: number;
  now?: () => Date;
};

export const consentDisclosureVersion = "field-consent-disclosure-v1";

export const consentScopeCatalog: ConsentScope[] = [
  {
    id: "audio_recording",
    label: "录制音频",
    description: "允许采集访谈现场的老人自然口述音频，原始文件只保存在本地受控目录。",
    requiredForCollection: true,
  },
  {
    id: "transcription",
    label: "转录文本",
    description: "允许把音频转成可复核文本，低置信内容必须先进入人工复核。",
    requiredForCollection: true,
  },
  {
    id: "local_agent_use",
    label: "本地智能体使用",
    description: "允许受监督智能体在本地使用已授权内容辅助追问，不直接暴露原始身份信息。",
    requiredForCollection: false,
  },
  {
    id: "language_research",
    label: "语言研究",
    description: "允许把经脱敏和复核的语言现象用于研究分析。",
    requiredForCollection: false,
  },
  {
    id: "knowledge_asset",
    label: "知识资产",
    description: "允许把复核后的口述内容整理为家庭记忆、地方知识或非遗资料草稿。",
    requiredForCollection: false,
  },
  {
    id: "family_sharing",
    label: "家庭共享",
    description: "允许生成家庭可见预览；原始录音和未复核文本默认不可见。",
    requiredForCollection: false,
  },
  {
    id: "research_export",
    label: "研究导出",
    description: "允许把脱敏后的研究数据导出到指定研究材料。",
    requiredForCollection: false,
  },
  {
    id: "competition_demo",
    label: "比赛演示",
    description: "允许在比赛材料中使用合成或脱敏片段；真实身份和原始文件不得进入公开展示。",
    requiredForCollection: false,
  },
  {
    id: "external_model",
    label: "外部模型",
    description: "允许在单独脱敏和再次确认后调用外部模型；未勾选时绝不默认开启。",
    requiredForCollection: false,
  },
];

export const requiredCollectionScopeIds = consentScopeCatalog
  .filter((scope) => scope.requiredForCollection)
  .map((scope) => scope.id);

export function buildConsentConfirmation({
  subjectId,
  selectedScopes,
  previousVersion,
  now = () => new Date(),
}: BuildConsentConfirmationInput): ConsentConfirmation {
  const uniqueSelection = new Set(selectedScopes);
  const unknownScopes = [...uniqueSelection].filter((scope) => !consentScopeCatalog.some((item) => item.id === scope));
  if (unknownScopes.length > 0) {
    throw new Error(`未知授权项：${unknownScopes.join(", ")}`);
  }

  return {
    subjectId,
    scopes: consentScopeCatalog.filter((scope) => uniqueSelection.has(scope.id)).map((scope) => scope.id),
    consentVersion: `${subjectId}-consent-v${previousVersion + 1}`,
    disclosureVersion: consentDisclosureVersion,
    confirmedAt: now().toISOString(),
  };
}

export function missingRequiredConsentLabels(selectedScopes: string[]): string[] {
  const selected = new Set(selectedScopes);

  return consentScopeCatalog
    .filter((scope) => scope.requiredForCollection && !selected.has(scope.id))
    .map((scope) => scope.label);
}
