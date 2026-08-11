import { expect, test } from "@playwright/test";

test("memory retraction hides source claim search results and shows auditable rebuild status", async ({ page }) => {
  await page.route("**/api/v1/subjects", (route) =>
    route.fulfill({
      body: JSON.stringify([{ id: "subject-demo-a" }]),
      contentType: "application/json",
      status: 200,
    }),
  );

  await page.goto("/subjects/memory");

  await expect(page.getByRole("heading", { name: "受试者 Memory 下钻" })).toBeVisible();

  await page.getByRole("button", { name: "偏好慢节奏交流" }).click();
  await page.getByRole("button", { name: "查看来源" }).click();

  await expect(page.getByText("Scene：织网经历")).toBeVisible();
  await expect(page.getByText("Atom：交流节奏偏慢")).toBeVisible();
  await expect(page.getByText("00:01:18 - 00:01:34")).toBeVisible();

  await expect(page.getByText("命中：偏好慢节奏交流")).toBeVisible();
  await page.getByRole("button", { name: "生成撤回确认" }).click();

  await expect(page.getByText("撤回确认：persona_claim")).toBeVisible();
  await expect(page.getByText("targetId：claim-slow-pace")).toBeVisible();

  await page.getByRole("button", { name: "确认撤回并重建" }).click();

  await expect(page.getByText(/重建中 · 完整性扫描剩余/)).toBeVisible();
  await expect(page.getByText("facts", { exact: true })).toBeVisible();
  await expect(page.getByText("audio", { exact: true })).toBeVisible();
  await expect(page.getByText("export", { exact: true })).toBeVisible();

  await page.getByRole("button", { name: "完成完整性扫描" }).click();

  await expect(page.getByText("撤回完成")).toBeVisible();
  await expect(page.getByText("撤回后原内容无法搜索")).toBeVisible();
  await expect(page.getByText("重建状态可见：完整性扫描剩余 0 项")).toBeVisible();
  await expect(page.getByText("审计记录不含敏感正文")).toBeVisible();
  await expect(page.getByText("Tombstone target：claim-slow-pace")).toBeVisible();
  await expect(page.getByText("命中：偏好慢节奏交流")).toHaveCount(0);
});
