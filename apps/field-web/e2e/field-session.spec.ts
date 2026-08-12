import { expect, type BrowserContext, type Page, test } from "@playwright/test";

test("synthetic V1 field session links consent, collection, review, agent control, memory, and data governance", async ({
  page,
}) => {
  await allowResearcherSession(page);

  await page.goto("/prepare");

  await expect(page.getByText("CONSENT", { exact: true })).toBeVisible();
  await page.getByLabel(/录制音频/).check();
  await page.getByLabel(/转录文本/).check();
  await page.getByLabel(/本地智能体使用/).check();
  await page.getByLabel(/比赛演示/).check();
  await page.getByRole("button", { name: "确认授权范围" }).click();
  await expect(page.getByText(/已生成 subject-a-consent-v1/)).toBeVisible();

  await page.getByRole("radio", { name: /受监督智能体/ }).check();
  await page.getByLabel(/使用鼓励性反馈/).check();
  await page.getByRole("button", { name: "确认研究条件" }).click();
  await expect(page.getByText(/已固定 subject-a-condition-v1/)).toBeVisible();

  const passButtons = page.getByRole("button", { name: "标记通过" });
  const passButtonCount = await passButtons.count();
  expect(passButtonCount).toBeGreaterThanOrEqual(9);
  for (let index = 0; index < passButtonCount; index += 1) {
    await passButtons.nth(index).click();
  }

  await expect(page.getByText("当前状态：可启动")).toBeVisible();
  await expect(page.getByRole("button", { name: "创建访谈会话" })).toBeEnabled();

  let pairingCodeRequestedFor = "";
  await page.route("**/api/v1/sessions/*/pairing-codes", (route) => {
    pairingCodeRequestedFor = route.request().url();
    return route.fulfill({
      body: JSON.stringify({ pairing_code: "PAIR-1234" }),
      contentType: "application/json",
      status: 200,
    });
  });
  await page.getByRole("button", { name: "创建访谈会话" }).click();
  await expect(page.getByText("访谈会话已创建")).toBeVisible();
  await expect(page.getByText("PAIR-1234")).toBeVisible();
  expect(pairingCodeRequestedFor).toContain("/api/v1/sessions/subject-a-");
  await expect(page.getByRole("link", { name: "在新窗口打开老人端" })).toHaveAttribute(
    "href",
    /\/elder\?session_id=subject-a-\d{14}&subject_id=subject-a/,
  );
  await expect(page.getByRole("link", { name: "在新窗口打开老人端" })).toHaveAttribute("target", "_blank");
  await expect(page.getByRole("link", { name: "在新窗口打开实时控制台" })).toHaveAttribute("target", "_blank");

  await installSyntheticRecorder(page.context());
  await page.context().route("**/api/v1/elder/sessions/**/status", (route) =>
    route.fulfill({
      body: JSON.stringify({ paired: false, session_id: "session-a" }),
      contentType: "application/json",
      status: 200,
    }),
  );
  await page.context().route("**/api/v1/elder/pairings/exchange", (route) => route.fulfill({ status: 204 }));
  await page.context().route("**/api/v1/elder/sessions/**/stop", (route) => route.fulfill({ status: 204 }));
  const elderPagePromise = page.waitForEvent("popup");
  await page.getByRole("link", { name: "在新窗口打开老人端" }).click();
  const elderPage = await elderPagePromise;
  await elderPage.waitForLoadState("domcontentloaded");

  await expect(page).toHaveURL(/\/prepare$/);
  await expect(page.getByText("访谈会话已创建")).toBeVisible();
  await expect(elderPage.getByText("ELDER PAIRING")).toBeVisible();
  await elderPage.locator('input[aria-label="老人端配对码"]').fill("PAIR-1234");
  await elderPage.locator('form button[type="submit"]').click();
  await expect(elderPage.getByText("ELDER COLLECTION")).toBeVisible();
  await elderPage.getByRole("button", { name: "开始访谈" }).click();
  await expect(elderPage.getByRole("status").getByText("正在录音")).toBeVisible();
  await elderPage.getByRole("button", { name: "暂停访谈" }).click();
  await expect(elderPage.getByRole("status").getByText("访谈已暂停")).toBeVisible();
  await elderPage.getByRole("button", { name: "继续访谈" }).click();
  await elderPage.getByRole("button", { name: "停止访谈" }).click();
  await expect(elderPage.getByRole("status").getByText("访谈已停止")).toBeVisible();
  await elderPage.close();

  await page.goto("/review");

  await expect(page.getByRole("heading", { name: "转录复核与 Memory 准入" })).toBeVisible();
  const reviewedButtons = page.getByRole("button", { name: "标记片段已复核" });
  const reviewedButtonCount = await reviewedButtons.count();
  expect(reviewedButtonCount).toBe(2);
  for (let index = 0; index < reviewedButtonCount; index += 1) {
    await reviewedButtons.nth(index).click();
  }
  await page.getByRole("button", { name: "确认替换" }).click();
  await expect(page.getByRole("button", { name: "批准进入 Memory" })).toBeEnabled();
  await page.getByRole("button", { name: "批准进入 Memory" }).click();
  await expect(page.getByText(/已批准进入 Memory/)).toBeVisible();

  await page.goto("/live");

  await expect(page.getByRole("heading", { name: "研究员实时访谈控制台" })).toBeVisible();
  await expect(page.getByText("Synthetic Memory M-104: demo courtyard, no identifying details.")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "编辑候选话术" })).toHaveValue("请继续讲讲这个演示话题里最清楚的一幕。");
  await page.getByRole("button", { name: "接管对话" }).click();
  await expect(page.getByText("Agent 待发话术已阻断")).toBeVisible();
  await expect(page.getByText("研究员正在接管")).toBeVisible();

  await page.goto("/subjects/memory");

  await expect(page.getByRole("heading", { name: "受试者 Memory 下钻" })).toBeVisible();
  await page.getByRole("button", { name: "偏好慢节奏交流" }).click();
  await page.getByRole("button", { name: "查看来源" }).click();
  await expect(page.getByText("Scene：织网经历")).toBeVisible();
  await expect(page.getByText("Atom：交流节奏偏慢")).toBeVisible();
  await expect(page.getByText("Synthetic evidence: participant explains they prefer slower turn-taking while describing weaving.")).toBeVisible();

  await page.goto("/data");

  await expect(page.getByRole("heading", { name: "数据导出、备份与恢复" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "用途授权导出" })).toBeVisible();
  await expect(page.getByText("默认加密 · 不含接口密钥 / 内部 Prompt")).toBeVisible();
  await expect(page.getByText("恢复先写入新目录并验证 file hash，确认无失败后再切换 active data pointer。")).toBeVisible();
});

async function allowResearcherSession(page: Page) {
  await page.route("**/api/v1/subjects", (route) =>
    route.fulfill({
      body: JSON.stringify([{ id: "subject-demo-a" }]),
      contentType: "application/json",
      status: 200,
    }),
  );
}

async function installSyntheticRecorder(target: BrowserContext | Page) {
  await target.addInitScript(() => {
    const events: string[] = [];

    class FakeMediaRecorder {
      static isTypeSupported() {
        return true;
      }

      state: "inactive" | "recording" | "paused" = "inactive";
      ondataavailable: ((event: { data: Blob }) => void) | null = null;
      onstop: (() => void) | null = null;

      constructor(public stream: { getTracks: () => Array<{ stop: () => void }> }) {}

      start() {
        events.push("recorder.start");
        this.state = "recording";
      }

      pause() {
        events.push("recorder.pause");
        this.state = "paused";
      }

      resume() {
        events.push("recorder.resume");
        this.state = "recording";
      }

      stop() {
        events.push("recorder.stop");
        this.state = "inactive";
        this.onstop?.();
      }
    }

    Object.defineProperty(window, "__fieldSessionRecorderEvents", {
      configurable: true,
      value: events,
    });
    Object.defineProperty(window, "MediaRecorder", {
      configurable: true,
      value: FakeMediaRecorder,
    });
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: {
        getUserMedia: async () => ({
          getTracks: () => [
            {
              stop: () => events.push("track.stop"),
            },
          ],
        }),
      },
    });
    Object.defineProperty(window, "speechSynthesis", {
      configurable: true,
      value: {
        cancel: () => events.push("tts.cancel"),
        speak: () => events.push("tts.speak"),
      },
    });
  });
}
