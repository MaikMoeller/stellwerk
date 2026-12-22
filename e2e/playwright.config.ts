import { defineConfig, devices } from "@playwright/test";

// Most tests run against the UI in demo mode (API from fixtures): no Rust, no Syncthing. Those in
// tests/server use the real build, whose requests and WebSocket the tests answer themselves. The CI
// job runs in the official Playwright image; elsewhere PW_CHROMIUM can point at an installed
// Chromium and PW_PORT can move the preview servers off 4173 and 4174 when those ports are taken.
const port = Number(process.env.PW_PORT ?? 4173);

// `bun --bun vite`: Vite on Bun, as the runner (`bunx vite` would start it on Node through the
// binary's shebang). `--bypass-lock`: Vite otherwise allows one preview per project, and these two
// serve different directories.
const preview = (outDir: string, onPort: number, options: string) => ({
  command: `bun --bun vite build ${options} --outDir ${outDir} && bun --bun vite preview --outDir ${outDir} --host 127.0.0.1 --strictPort --port ${onPort} --bypass-lock`,
  cwd: "../web",
  url: `http://127.0.0.1:${onPort}`,
  reuseExistingServer: !process.env.CI,
  timeout: 120_000,
  stdout: "pipe" as const,
});

export default defineConfig({
  testDir: "tests",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    locale: "de-DE",
    timezoneId: "Europe/Berlin",
    colorScheme: "light",
    launchOptions: process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {},
  },
  projects: [
    { name: "chromium", testIgnore: "**/tests/server/**", use: { ...devices["Desktop Chrome"] } },
    {
      name: "server",
      testDir: "tests/server",
      use: { ...devices["Desktop Chrome"], baseURL: `http://127.0.0.1:${port + 1}` },
    },
  ],
  webServer: [
    preview("dist-demo", port, "--mode demo"),
    // An own directory: `dist` is what the server embeds.
    preview("dist-server", port + 1, "--emptyOutDir"),
  ],
});
