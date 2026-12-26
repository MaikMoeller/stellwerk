import { expect, test } from "@playwright/test";
import { PASSWORD } from "./password";

test("the built UI and the real server work together", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const live: string[] = [];
  page.on("websocket", (socket) =>
    socket.on("framereceived", ({ payload }) => live.push(JSON.parse(String(payload)).type)),
  );

  await page.goto("/");
  await page.getByLabel("Passwort").fill("wrong-password");
  await page.getByRole("button", { name: "Anmelden" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByLabel("Passwort").fill(PASSWORD);
  await page.getByRole("button", { name: "Anmelden" }).click();

  // A new server shows the way to the first folder.
  await expect(page.getByRole("region", { name: "So geht es los" })).toBeVisible();
  await expect.poll(() => live).toContain("update");

  await page.getByRole("link", { name: /^Ordner/ }).click();
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  const dialog = page.getByRole("dialog", { name: "Neuer Ordner" });
  await dialog.getByLabel("Name", { exact: true }).fill("Fotos");
  await dialog.getByRole("button", { name: "Anlegen" }).click();
  // Its state comes from the server's Syncthing: the folder is set up there.
  await expect(page.getByRole("link", { name: /^Fotos/ })).toContainText("0 Dateien");

  await page.getByRole("link", { name: "API-Tokens" }).click();
  await page.getByLabel("Name").fill("Backup");
  await page.getByRole("button", { name: "Token erstellen" }).click();
  const secret = await page.getByText(/^stw_\S+$/).textContent();
  const headers = { Authorization: `Bearer ${secret}` };
  const overview = await page.request.get("/api/overview", { headers });
  expect((await overview.json()).folders).toMatchObject([{ label: "Fotos" }]);

  await page.getByRole("link", { name: "Übersicht" }).click();
  await expect(page.getByText("API-Token Backup erstellt", { exact: false })).toBeVisible();

  await page.getByRole("button", { name: "Abmelden" }).click();
  await expect(page.getByLabel("Passwort")).toBeVisible();
  expect((await page.request.get("/api/overview")).status()).toBe(401);
  expect(errors).toEqual([]);
});
