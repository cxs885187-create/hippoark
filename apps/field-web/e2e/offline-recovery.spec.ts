import { expect, type Page, test } from "@playwright/test";

test("offline recovery keeps local collection state and reconnects supervised live control", async ({ page }) => {
  await allowResearcherSession(page);
  await installSyntheticRecorder(page);
  await page.route("**/api/v1/elder/sessions/**/stop", (route) => route.abort("failed"));

  await page.goto("/elder");

  await page.getByRole("button", { name: "开始访谈" }).click();
  await page.getByRole("button", { name: "停止访谈" }).click();
  await expect(page.getByText("访谈已停止")).toBeVisible();
  await expect(page.getByText("停止事件待同步")).toBeVisible();
  await expect(page.locator("body")).not.toContainText("100%");

  await page.goto("/live");

  await expect(page.getByText("Synthetic transcript: participant describes a demo courtyard and radio.")).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event("offline")));
  await expect(page.getByText("SSE 断开，保留当前界面")).toBeVisible();
  await expect(page.getByText(/重连将从事件序号/)).toBeVisible();

  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(page.getByText("SSE 已重连")).toBeVisible();
  await expect(page.getByText("Synthetic transcript: participant describes a demo courtyard and radio.")).toBeVisible();
});

test("memory retraction and backup pages state residual-sensitive data does not become releasable", async ({ page }) => {
  await allowResearcherSession(page);

  await page.goto("/subjects/memory");

  await page.getByRole("button", { name: "偏好慢节奏交流" }).click();
  await page.getByRole("button", { name: "查看来源" }).click();
  await expect(page.getByText("Evidence：evidence-slow-pace", { exact: true })).toBeVisible();

  await page.getByLabel("搜索撤回目标").fill("慢节奏交流");
  await page.getByRole("button", { name: "生成撤回确认" }).click();
  await page.getByRole("button", { name: "确认撤回并重建" }).click();
  await expect(page.getByText("重建中 · 完整性扫描剩余 8 项")).toBeVisible();
  await page.getByRole("button", { name: "完成完整性扫描" }).click();
  await expect(page.getByText("撤回完成")).toBeVisible();
  await expect(page.getByText("重建状态可见：完整性扫描剩余 0 项")).toBeVisible();
  await expect(page.getByText("审计记录不含敏感正文")).toBeVisible();
  await expect(page.getByText("命中：偏好慢节奏交流")).toHaveCount(0);

  await page.goto("/data");

  await expect(page.getByText("作废导出包")).toBeVisible();
  await expect(page.getByText("写入无正文完成记录")).toBeVisible();
  await expect(page.getByText("错误密码或 hash 失败不会切换 active data pointer。")).toBeVisible();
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

async function installSyntheticRecorder(page: Page) {
  await page.addInitScript(() => {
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

      stop() {
        events.push("recorder.stop");
        this.state = "inactive";
        this.onstop?.();
      }
    }

    Object.defineProperty(window, "__offlineRecoveryRecorderEvents", {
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
      },
    });
  });
}
