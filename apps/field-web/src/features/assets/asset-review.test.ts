import assert from "node:assert/strict";
import test from "node:test";

import {
  buildAssetReviewRows,
  demoAssetRecords,
  selectFamilyPreviewAssets,
} from "./asset-review-model.ts";
import { buildPersonalTrendSummary, demoPersonalTrendInput } from "../analysis/personal-trend-model.ts";

test("asset review marks model interpretations as human-review required", () => {
  const rows = buildAssetReviewRows(demoAssetRecords);
  const attribution = rows.find((row) => row.id === "asset-attribution-1");

  assert.equal(attribution?.evidenceLevel, "model_interpretation");
  assert.equal(attribution?.reviewBadge, "需人工审核");
});

test("family preview exposes only approved family assets and hides internal sources", () => {
  const previewAssets = selectFamilyPreviewAssets(demoAssetRecords);

  assert.deepEqual(
    previewAssets.map((asset) => asset.id),
    ["asset-story-1", "asset-wisdom-1"],
  );
  assert.equal(previewAssets.some((asset) => asset.sourceKind === "raw_transcript"), false);
  assert.equal(previewAssets.some((asset) => asset.sourceKind === "memory_persona"), false);
  assert.equal(previewAssets.some((asset) => asset.internalTags.length > 0), false);
});

test("family preview excludes model interpretations even if they are accidentally approved", () => {
  const previewAssets = selectFamilyPreviewAssets([
    ...demoAssetRecords,
    {
      id: "asset-attribution-accidental-family",
      title: "Synthetic attribution draft",
      body: "Synthetic model interpretation for researcher review only.",
      evidenceLevel: "model_interpretation",
      reviewStatus: "approved_for_family",
      sourceKind: "reviewed_source_span",
      sourceLabel: "source span：segment-2",
      timeRangeLabel: "00:02:00 - 00:02:18",
      internalTags: [],
    },
  ]);

  assert.equal(
    previewAssets.some((asset) => asset.id === "asset-attribution-accidental-family"),
    false,
  );
});

test("personal trend summary avoids diagnostic thresholds and names research condition context", () => {
  const summary = buildPersonalTrendSummary(demoPersonalTrendInput);

  assert.equal(summary.comparisonLabel, "本次与个人基线相比");
  assert.equal(summary.populationThresholdLabel, null);
  assert.equal(summary.qualityRecommendation, "建议复核录音质量");
  assert.equal(summary.researchConditionLabel, "绿野仙踪/受监督模式 · 反馈策略：中性提示");
});
