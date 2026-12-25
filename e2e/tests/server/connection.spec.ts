import { expect, test } from "@playwright/test";
import { pickMode } from "../pick-mode";
import { fakeServer } from "./fake-server";

test("a change made elsewhere shows at once", async ({ page }) => {
  const server = await fakeServer(page);
  await page.goto("/");
  await expect(page.getByRole("row", { name: /^Photos/ })).toBeVisible();
  server.rename("Pictures");
  await expect(page.getByRole("row", { name: /^Pictures/ })).toBeVisible();
});

test("a lost connection is shown, and what was missed comes once it is back", async ({ page }) => {
  const server = await fakeServer(page);
  const link = page.getByRole("complementary").getByRole("status");
  await page.goto("/");
  await expect(link).toHaveText("Server online");
  server.drop();
  await expect(link).toHaveText("Server nicht erreichbar");
  server.rename("Pictures");
  server.recover();
  await expect(link).toHaveText("Server online");
  await expect(page.getByRole("row", { name: /^Pictures/ })).toBeVisible();
});

test("changes that could not be saved stay", async ({ page }) => {
  const server = await fakeServer(page);
  server.fail("/api/shares", 500);
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText(/boom|Fehler gemeldet/)).toBeVisible();
  await expect(page.getByText("1 ungespeicherte Änderung.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Anwenden" })).toBeEnabled();
});

test("a session that ended leads to the login", async ({ page }) => {
  const server = await fakeServer(page);
  await page.goto("/");
  await expect(page.getByRole("row", { name: /^Photos/ })).toBeVisible();
  server.fail("/api/overview", 401);
  server.rename("Pictures");
  await expect(page).toHaveURL(/\/login$/);
});
