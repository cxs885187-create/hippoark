export type AssetEvidenceLevel = "source_fact" | "model_interpretation" | "wisdom_quote";
export type AssetReviewStatus = "needs_review" | "research_approved" | "approved_for_family";
export type AssetSourceKind = "reviewed_source_span" | "raw_transcript" | "memory_persona";

export type AssetRecord = {
  id: string;
  title: string;
  body: string;
  evidenceLevel: AssetEvidenceLevel;
  reviewStatus: AssetReviewStatus;
  sourceKind: AssetSourceKind;
  sourceLabel: string;
  timeRangeLabel: string;
  internalTags: string[];
};

export type AssetReviewRow = {
  id: string;
  title: string;
  body: string;
  evidenceLevel: AssetEvidenceLevel;
  evidenceBadge: string;
  reviewBadge: string;
  sourceLabel: string;
  timeRangeLabel: string;
};

export const demoAssetRecords: AssetRecord[] = [
  {
    id: "asset-story-1",
    title: "学习织网的经历",
    body: "年轻时跟着师傅学习织网，先学辨线，再学收边。",
    evidenceLevel: "source_fact",
    reviewStatus: "approved_for_family",
    sourceKind: "reviewed_source_span",
    sourceLabel: "source span：segment-1",
    timeRangeLabel: "00:01:18 - 00:01:34",
    internalTags: [],
  },
  {
    id: "asset-attribution-1",
    title: "可能适合从手艺细节继续追问",
    body: "模型解释：受试者在手艺细节上表达更连贯，建议研究员人工判断是否继续追问。",
    evidenceLevel: "model_interpretation",
    reviewStatus: "needs_review",
    sourceKind: "reviewed_source_span",
    sourceLabel: "source span：segment-1",
    timeRangeLabel: "00:01:18 - 00:01:34",
    internalTags: ["research_internal", "requires_human_review"],
  },
  {
    id: "asset-wisdom-1",
    title: "慢慢织，线才不会乱",
    body: "慢慢织，线才不会乱。",
    evidenceLevel: "wisdom_quote",
    reviewStatus: "approved_for_family",
    sourceKind: "reviewed_source_span",
    sourceLabel: "source span：segment-1",
    timeRangeLabel: "00:01:18 - 00:01:34",
    internalTags: [],
  },
  {
    id: "asset-raw-1",
    title: "原始转录片段",
    body: "Synthetic raw transcript placeholder.",
    evidenceLevel: "source_fact",
    reviewStatus: "research_approved",
    sourceKind: "raw_transcript",
    sourceLabel: "raw transcript：segment-1",
    timeRangeLabel: "00:01:18 - 00:01:34",
    internalTags: ["raw_transcript"],
  },
  {
    id: "asset-persona-1",
    title: "Persona 内部标签",
    body: "偏好慢节奏交流",
    evidenceLevel: "model_interpretation",
    reviewStatus: "research_approved",
    sourceKind: "memory_persona",
    sourceLabel: "L3 persona：claim-slow-pace",
    timeRangeLabel: "derived",
    internalTags: ["memory_persona", "research_internal"],
  },
];

export function buildAssetReviewRows(records: AssetRecord[]): AssetReviewRow[] {
  return records.map((record) => ({
    id: record.id,
    title: record.title,
    body: record.body,
    evidenceLevel: record.evidenceLevel,
    evidenceBadge: evidenceBadge(record.evidenceLevel),
    reviewBadge: reviewBadge(record.reviewStatus),
    sourceLabel: record.sourceLabel,
    timeRangeLabel: record.timeRangeLabel,
  }));
}

export function selectFamilyPreviewAssets(records: AssetRecord[]): AssetRecord[] {
  return records.filter(
    (record) =>
      record.reviewStatus === "approved_for_family" &&
      record.evidenceLevel !== "model_interpretation" &&
      record.sourceKind === "reviewed_source_span" &&
      record.internalTags.length === 0,
  );
}

function evidenceBadge(level: AssetEvidenceLevel) {
  if (level === "model_interpretation") {
    return "归因层 · model_interpretation";
  }

  if (level === "wisdom_quote") {
    return "智慧层 · 原句保留";
  }

  return "事实层 · source span";
}

function reviewBadge(status: AssetReviewStatus) {
  if (status === "needs_review") {
    return "需人工审核";
  }

  if (status === "approved_for_family") {
    return "家庭可见";
  }

  return "研究可见";
}
