import { expect, type Page, test } from "@playwright/test";
import web from "../../web/package.json" with { type: "json" };

const background = (page: Page) =>
  page.locator("body").evaluate((body) => getComputedStyle(body).backgroundColor);

// --bg of @firsttris/design in both themes
const DARK = "rgb(15, 17, 19)";
const LIGHT = "rgb(245, 246, 248)";

test("the theme follows the system until one is picked, and is remembered", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  const html = page.locator("html");
  const theme = page.getByRole("group", { name: "Farbschema" });
  await expect(html).toHaveAttribute("data-theme", "auto");
  await expect(theme.getByRole("button", { name: "Wie das System" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  expect(await background(page)).toBe(DARK);

  await theme.getByRole("button", { name: "Hell" }).click();
  await expect(html).toHaveAttribute("data-theme", "light");
  expect(await background(page)).toBe(LIGHT);

  await page.reload();
  await expect(theme.getByRole("button", { name: "Hell" })).toHaveAttribute("aria-pressed", "true");
  expect(await background(page)).toBe(LIGHT);

  await theme.getByRole("button", { name: "Dunkel" }).click();
  await page.emulateMedia({ colorScheme: "light" });
  expect(await background(page)).toBe(DARK);

  await theme.getByRole("button", { name: "Wie das System" }).click();
  await expect(html).toHaveAttribute("data-theme", "auto");
  expect(await background(page)).toBe(LIGHT);
});

test("a theme chosen before the shared design is still the system's", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("stellwerk-theme", "system"));
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "auto");
});

test("the sidebar shows the installed version, linked to its release notes", async ({ page }) => {
  await page.goto("/");
  const version = page
    .getByRole("complementary")
    .getByRole("link", { name: `Version ${web.version}` });
  await expect(version).toBeVisible();
  await expect(version).toHaveAttribute(
    "href",
    `https://github.com/Speicherstadt/stellwerk/releases/tag/v${web.version}`,
  );
});

test("the sidebar runs the whole page down and its entries stay in view", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 500 });
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Freigaben" })).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollHeight))
    .toBeGreaterThan(800);
  const pageHeight = await page.evaluate(() => document.documentElement.scrollHeight);
  expect((await page.getByRole("complementary").boundingBox())?.height).toBeGreaterThan(
    pageHeight - 1,
  );
  await page.mouse.wheel(0, pageHeight);
  await expect(page.getByRole("link", { name: /^Geräte/ })).toBeInViewport();
});

test("logging out from the sidebar leads to the login", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Abmelden" }).click();
  await expect(page.getByLabel("Passwort")).toBeVisible();
  // The login card carries the same switches as the sidebar
  await expect(page.getByRole("group", { name: "Sprache" })).toBeVisible();
  await expect(page.getByRole("group", { name: "Farbschema" })).toBeVisible();
});

test("a fixed theme is set before the app's scripts run", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("stellwerk-theme", "dark"));
  // Without the app, only public/theme-init.js can set it: no flash of the system's theme
  await page.route("**/assets/*.js", (route) => route.abort());
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

test("the switch in the phone's menu shows the theme chosen in the sidebar", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.goto("/");
  const visibleTheme = page.getByRole("group", { name: "Farbschema" }).filter({ visible: true });
  await expect(visibleTheme).toHaveCount(1);
  await visibleTheme.getByRole("button", { name: "Dunkel" }).click();
  await page.setViewportSize({ width: 800, height: 900 });
  await page.getByRole("button", { name: /Menü öffnen/ }).click();
  await expect(visibleTheme).toHaveCount(1);
  await expect(visibleTheme.getByRole("button", { name: "Dunkel" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
});
