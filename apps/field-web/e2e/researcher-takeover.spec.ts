import { expect, test } from "@playwright/test";

test("researcher takeover blocks pending agent speech and preserves live snapshot offline", async ({ page }) => {
  await page.route("**/api/v1/subjects", (route) =>
    route.fulfill({
      body: JSON.stringify([{ id: "subject-demo-a" }]),
      contentType: "application/json",
      status: 200,
    }),
  );

  await page.goto("/live");

  await expect(page.getByRole("heading", { name: "研究员实时访谈控制台" })).toBeVisible();
  await expect(page.getByText("Synthetic Memory M-104: demo courtyard, no identifying details.")).toBeVisible();

  await page.getByRole("button", { name: "接管对话" }).click();

  await expect(page.getByText("等待确认")).toBeVisible();
  await expect(page.getByText("Agent 待发话术已阻断")).toBeVisible();
  await expect(page.getByText("研究员正在接管")).toBeVisible();

  await page.evaluate(() => window.dispatchEvent(new Event("offline")));

  await expect(page.getByText("SSE 断开，保留当前界面")).toBeVisible();
  await expect(page.getByText(/重连将从事件序号/)).toBeVisible();
  await expect(page.getByText("Synthetic transcript: participant describes a demo courtyard and radio.")).toBeVisible();
});
