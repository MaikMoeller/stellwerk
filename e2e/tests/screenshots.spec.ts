import { expect, type Page, test } from "@playwright/test";

// Pictures for the README and the docs, from the demo data: `bun run screenshots`. In English,
// for readers on GitHub; the language test covers the English UI too.

const VIEWPORT = { width: 1440, height: 960 };
const shot = (name: string) => `../docs/${name}.png`;

test.use({ viewport: VIEWPORT, deviceScaleFactor: 1, locale: "en-US" });

// The sidebar sticks to the window, so `fullPage` would show its foot at the window's edge, in the
// middle of a long page. Make the window as tall as the page instead, then put it back.
async function wholePage(page: Page, name: string) {
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  await page.setViewportSize({ ...VIEWPORT, height: Math.max(VIEWPORT.height, height) });
  await page.screenshot({ path: shot(name) });
  await page.setViewportSize(VIEWPORT);
}

test("overview @screenshots", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("table", { name: "Share matrix" })).toBeVisible();
  await page.getByRole("button", { name: /Photos on laptop/ }).click();
  await page.getByRole("button", { name: /Music on office-pc/ }).click();
  await wholePage(page, "screenshot");
});

// The README's picture: landscape, wide enough for the whole matrix (server and six devices), cut
// below the matrix so it doesn't fill more than a screen on GitHub. The window ends there too, so
// the sidebar's foot sits at the picture's edge.
const README_VIEWPORT = { width: 1520, height: 1200 };

async function readmeShot(page: Page, name: string) {
  await page.setViewportSize(README_VIEWPORT);
  await page.goto("/");
  const matrix = page.getByRole("table", { name: "Share matrix" });
  await expect(matrix).toBeVisible();
  const shares = page.getByRole("region", { name: "Shares" });
  const box = await shares.boundingBox();
  if (!box) throw new Error("Shares not on the page");
  const height = Math.min(README_VIEWPORT.height, Math.ceil(box.y + box.height + 20));
  await page.setViewportSize({ ...README_VIEWPORT, height });
  await page.screenshot({ path: shot(name) });
  await page.setViewportSize(VIEWPORT);
}

test("readme @screenshots", async ({ page }) => {
  await readmeShot(page, "readme");
  await page.emulateMedia({ colorScheme: "dark" });
  await readmeShot(page, "readme-dark");
});

test("devices and pairing @screenshots", async ({ page }) => {
  await page.goto("/devices");
  await expect(page.getByRole("region", { name: "office-pc" })).toBeVisible();
  await wholePage(page, "screenshot-devices");
  await page.getByRole("button", { name: "Pair device" }).click();
  await expect(page.getByTestId("pair-command")).toContainText("K7Q2-MX9P-41TZ");
  await page.screenshot({ path: shot("screenshot-pairing") });
});

test("folder @screenshots", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("link", { name: "Projects" }).click();
  await expect(page.getByRole("heading", { name: "Projects" })).toBeVisible();
  await wholePage(page, "screenshot-folder");
});

test("conflict @screenshots", async ({ page }) => {
  await page.goto("/conflicts");
  await expect(page.getByText("Version from workbench")).toBeVisible();
  await wholePage(page, "screenshot-conflict");
});

test("dark mode @screenshots", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  await expect(page.getByRole("table", { name: "Share matrix" })).toBeVisible();
  await wholePage(page, "screenshot-dark");
});
