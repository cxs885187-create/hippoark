import { expect, test } from "@playwright/test";

const viewports = [
  { height: 667, label: "mobile", width: 375 },
  { height: 800, label: "desktop", width: 1280 },
];

for (const viewport of viewports) {
  test(`elder controls stay reachable and stop locally first at ${viewport.label} size`, async ({ page }) => {
    await page.setViewportSize({ width: viewport.width, height: viewport.height });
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

      Object.defineProperty(window, "__elderRecorderEvents", {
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
    await page.route("**/api/v1/elder/sessions/**/stop", (route) => route.abort("failed"));
    await page.goto("/elder");

    const startButton = page.getByRole("button", { exact: true, name: "开始访谈" });
    const topicButton = page.getByRole("button", { exact: true, name: "换个话题" });
    const stopButton = page.getByRole("button", { exact: true, name: "停止访谈" });

    await expect(startButton).toBeVisible();
    await expect(topicButton).toBeVisible();
    await expect(stopButton).toBeVisible();

    await startButton.click();
    await expect(page.getByRole("button", { exact: true, name: "暂停访谈" })).toBeVisible();
    await stopButton.click();

    await expect(page.getByText("访谈已停止")).toBeVisible();
    await expect(page.getByText("停止事件待同步")).toBeVisible();
    await expect(page.locator("body")).not.toContainText("100%");

    for (const button of [topicButton, stopButton]) {
      const box = await button.boundingBox();
      expect(box).not.toBeNull();
      if (!box) {
        continue;
      }
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.y).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
      expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
    }
  });
}
