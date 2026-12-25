import { defineConfig, devices } from "@playwright/test";

// The UI as the server serves it, against the server itself: `bun run --filter e2e test:real`.
// Without STELLWERK_URL it starts one from target/ in an empty directory (real/server.ts); the CI
// points it at the image instead. No agent: that one looks for devices in the network, which a test
// must not (crates/zentrale/tests covers pairing and syncing).
const url = process.env.STELLWERK_URL;
const port = Number(process.env.PW_PORT ?? 4175);

export default defineConfig({
  testDir: "real",
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  use: {
    ...devices["Desktop Chrome"],
    baseURL: url ?? `http://127.0.0.1:${port}`,
    locale: "de-DE",
    launchOptions: process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {},
  },
  webServer: url
    ? undefined
    : {
        command: `bun real/server.ts ${port}`,
        url: `http://127.0.0.1:${port}/api/health`,
        reuseExistingServer: false,
        timeout: 120_000,
        stdout: "pipe",
        gracefulShutdown: { signal: "SIGTERM", timeout: 20_000 },
      },
});
