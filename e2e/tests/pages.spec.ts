import { expect, test } from "@playwright/test";

test("an unknown address says so and leads back", async ({ page }) => {
  await page.goto("/nirgendwo");
  await expect(page.getByRole("heading", { name: "Seite nicht gefunden" })).toBeVisible();
  await page.getByRole("link", { name: "Zur Übersicht" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
});

test("the sidebar stays put when switching between a long and a short page", async ({ page }) => {
  await page.goto("/");
  const language = page.getByRole("group", { name: "Sprache" });
  const before = await language.boundingBox();
  await page.getByRole("navigation").getByRole("link", { name: "Ordner" }).click();
  await expect(page.getByRole("heading", { name: "Ordner", level: 1 })).toBeVisible();
  expect(await language.boundingBox()).toEqual(before);
});

test("a phone never scrolls sideways", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  for (const path of [
    "/",
    "/folders",
    "/folders/projects",
    "/devices",
    "/conflicts",
    "/tokens",
    "/login",
  ]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    const [scroll, inner] = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      window.innerWidth,
    ]);
    expect(scroll, path).toBeLessThanOrEqual(inner);
  }
});

test("every page has its own title", async ({ page }) => {
  await page.goto("/");
  await expect(page).toHaveTitle("Übersicht – Stellwerk");
  await page.getByRole("navigation").getByRole("link", { name: "Ordner" }).click();
  await expect(page).toHaveTitle("Ordner – Stellwerk");
  await page.getByRole("link", { name: /Photos/ }).click();
  await expect(page).toHaveTitle("Photos – Stellwerk");
  await page.goto("/login");
  await expect(page).toHaveTitle("Stellwerk");
});

test("the list of folders shows size and state", async ({ page }) => {
  await page.goto("/folders");
  const photos = page.getByRole("link", { name: /^Photos/ });
  await expect(photos.getByText("Läuft · 72 %")).toBeVisible();
  await expect(photos.getByText("61.004 Dateien · 412 GB · auf 3 Geräten")).toBeVisible();
});

test("a folder's name is given once only", async ({ page }) => {
  await page.goto("/folders");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  const dialog = page.getByRole("dialog", { name: "Neuer Ordner" });
  await dialog.getByLabel("Name", { exact: true }).fill("photos");
  await expect(dialog.getByText("Einen Ordner mit diesem Namen gibt es schon.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Anlegen" })).toBeDisabled();
});
