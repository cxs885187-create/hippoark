import { defineConfig } from "@playwright/test";

const browserChannel = process.env.PLAYWRIGHT_CHANNEL === "chrome" ? "chrome" : undefined;
const browserExecutablePath = process.env.PLAYWRIGHT_EXECUTABLE_PATH;

export default defineConfig({
  reporter: "line",
  testDir: "./e2e",
  timeout: 30_000,
  use: {
    baseURL: "http://127.0.0.1:4173",
    channel: browserChannel,
    headless: true,
    launchOptions: browserExecutablePath
      ? {
          executablePath: browserExecutablePath,
        }
      : undefined,
    trace: "retain-on-failure",
  },
  webServer: {
    command: "npm run build && node scripts/serve-out.mjs",
    reuseExistingServer: true,
    timeout: 120_000,
    url: "http://127.0.0.1:4173",
  },
});
