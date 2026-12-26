import { expect, test } from "@playwright/test";
import { pickMode } from "./pick-mode";

test.describe("in an English browser", () => {
  test.use({ locale: "en-US" });

  test("the UI is English", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Overview" })).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
    await expect(page.getByRole("table", { name: "Share matrix" })).toBeVisible();
    await expect(
      page.getByRole("row", { name: /Photos/ }).getByText("Syncing · 72 %"),
    ).toBeVisible();
    await expect(page.getByText("workbench changed 18 files in Projects")).toBeVisible();
    await pickMode(page, "Photos on laptop: Off", "Both");
    await expect(page.getByText("1 unsaved change.")).toBeVisible();
  });
});

test("the language can be switched and is remembered", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  const german = page.getByRole("group", { name: "Sprache" });
  await expect(german.getByRole("button", { name: "de" })).toHaveAttribute("aria-pressed", "true");
  await german.getByRole("button", { name: "en" }).click();
  await expect(page.getByRole("heading", { name: "Overview" })).toBeVisible();
  await page.reload();
  await expect(page.getByRole("heading", { name: "Overview" })).toBeVisible();
  await page.getByRole("group", { name: "Language" }).getByRole("button", { name: "de" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "de");
});
