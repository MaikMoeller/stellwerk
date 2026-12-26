import { expect, type Page, test } from "@playwright/test";
import web from "../../web/package.json" with { type: "json" };

const { version } = web;

const devicesList = (page: Page) => page.getByRole("list", { name: "Geräteliste" });

test("pairing shows a command, waits for the device and sets it up", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Gerät koppeln" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät koppeln" });
  const origin = new URL(page.url()).origin;
  // The demo Zentrale reports version web/package.json has.
  const releases = `https://github.com/Speicherstadt/stellwerk/releases/download/v${version}`;
  await expect(dialog.getByTestId("pair-command")).toContainText(
    `curl -fsSL ${releases}/install.sh | sh -s -- ${origin} K7Q2-MX9P-41TZ`,
  );
  await dialog.getByRole("tab", { name: "Windows" }).click();
  await expect(dialog.getByTestId("pair-command")).toContainText(
    `& ([scriptblock]::Create((irm ${releases}/install.ps1))) ${origin} K7Q2-MX9P-41TZ`,
  );
  await expect(dialog.getByText("In PowerShell ausführen", { exact: false })).toBeVisible();

  await expect(dialog.getByText("Neues Gerät verbunden")).toBeVisible({ timeout: 10_000 });
  await dialog.getByLabel("Name").fill("workshop");
  await dialog.getByRole("checkbox", { name: "Documents" }).check();
  // Where the folder goes on the new device, picked from its folders.
  await dialog.getByRole("button", { name: "Ordner auf workshop-pc auswählen" }).click();
  const picker = page.getByRole("dialog", { name: "Ordner auf workshop-pc" });
  await picker.getByRole("button", { name: "Documents" }).click();
  await picker.getByRole("button", { name: "Diesen Ordner wählen" }).click();
  await expect(dialog.getByLabel("Documents auf workshop")).toHaveValue("/home/demo/Documents");
  await dialog.getByRole("button", { name: "Gerät mit 1 Ordner einrichten" }).click();
  await expect(dialog).toBeHidden();

  await expect(devicesList(page).getByRole("region", { name: "workshop" })).toContainText("Linux");
  await page.getByRole("link", { name: "Übersicht" }).click();
  await expect(page.getByRole("button", { name: /^Documents auf workshop: Beides/ })).toBeVisible();
  await page.getByRole("link", { name: "Documents", exact: true }).click();
  await expect(page.getByLabel("Pfad auf workshop")).toHaveValue("/home/demo/Documents");
});

test("search and filter narrow the list", async ({ page }) => {
  await page.goto("/devices");
  const card = (name: string) => devicesList(page).getByRole("region", { name });
  await page.getByRole("button", { name: "Offline 1" }).click();
  await expect(card("office-pc")).toContainText("Windows");
  await expect(card("laptop")).toBeHidden();
  await page.getByRole("button", { name: "Alle 6" }).click();
  await page.getByPlaceholder("Geräte durchsuchen").fill("mac");
  await expect(card("macbook")).toContainText("macOS");
  await expect(card("laptop")).toBeHidden();
});

test("a blocked device says so and can be unblocked from its card", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Aktionen für laptop" }).click();
  await page.getByRole("menuitem", { name: "Sperren" }).click();
  const laptop = devicesList(page).getByRole("region", { name: "laptop" });
  await expect(laptop.getByText("Gesperrt")).toBeVisible();
  await laptop.getByRole("button", { name: "Entsperren" }).click();
  await expect(laptop.getByText("Gesperrt")).toBeHidden();
});

test("cards say below the name what needs someone and sort problems first", async ({ page }) => {
  await page.goto("/devices");
  const cards = devicesList(page).getByRole("region");
  // The demo (src/demo/fixtures.ts): laptop fails files in Documents, the Steamdeck keeps its
  // own save, the phone pixel-9 has not accepted Documents in its app, office-pc is offline;
  // every agent but the Steamdeck's is older than the Zentrale.
  await expect(cards).toHaveText([
    /^workbenchUpdate verfügbar/,
    /^laptopFehler in 1 Ordner.*Documents: Fehler/,
    /^macbookUpdate verfügbar/,
    /^steamdeck1 eigene Fassung.*PAW Patrol World: eigene Fassung/,
    /^pixel-9Einladung offen.*Documents: Einladung offen/,
    /^office-pcOffline seit 3 Tagen/,
    /^ServerOnline/,
  ]);
  // The card leads to the files with the problem.
  await cards
    .filter({ hasText: "steamdeck" })
    .getByRole("link", { name: "PAW Patrol World: eigene Fassung" })
    .click();
  await expect(page).toHaveURL(/\/folders\/paw\/devices\/steamdeck$/);
});

test("the lines of neighbouring cards are level, whatever they say", async ({ page }) => {
  await page.setViewportSize({ width: 1500, height: 1000 });
  await page.goto("/devices");
  const cards = devicesList(page).getByRole("region");
  await expect(cards).toHaveCount(7);
  // The second row: the Steamdeck's first line wraps, its neighbours' do not.
  const tops = await Promise.all(
    ["steamdeck", "pixel-9", "office-pc"].map((name) =>
      cards
        .filter({ has: page.getByRole("heading", { name }) })
        .locator("dt")
        .evaluateAll((lines) => lines.map((line) => Math.round(line.getBoundingClientRect().top))),
    ),
  );
  expect(tops[0]).toHaveLength(5);
  expect(tops[1]).toEqual(tops[0]);
  expect(tops[2]).toEqual(tops[0]);
});

test("the list keeps the order, and the choice is remembered", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Liste" }).click();
  await expect(page.getByRole("button", { name: "Liste" })).toHaveAttribute("aria-pressed", "true");
  const rows = devicesList(page).getByRole("listitem");
  await expect(rows.first()).toHaveAccessibleName("workbench");
  await expect(rows.nth(4)).toHaveAccessibleName("pixel-9");
  await expect(rows.nth(5)).toHaveAccessibleName("office-pc");
  await expect(rows.last()).toHaveAccessibleName("Server");
  await page.reload();
  await expect(page.getByRole("button", { name: "Liste" })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Karten" }).click();
  await expect(devicesList(page).getByRole("region", { name: "workbench" })).toBeVisible();
});

test("a card opens the device with its folders", async ({ page }) => {
  await page.goto("/devices");
  await devicesList(page).getByRole("link", { name: "laptop" }).click();
  await expect(page.getByRole("heading", { name: "laptop", level: 1 })).toBeVisible();
  await expect(page.getByText("Windows · Agent 0.3.0")).toBeVisible();
  const folders = page.getByRole("region", { name: "Ordner" });
  await expect(folders.getByRole("link", { name: "Documents" })).toBeVisible();
  await expect(folders.getByRole("listitem").filter({ hasText: "Documents" })).toContainText(
    "Beides",
  );
  await page.getByRole("link", { name: "Geräte", exact: true }).first().click();
  await expect(page.getByRole("heading", { name: "Geräte", level: 1 })).toBeVisible();
});

test("a device waiting in the LAN is approved with its fingerprint", async ({ page }) => {
  await page.goto("/");
  const attention = page.getByRole("region", { name: "Braucht dich" });
  await expect(attention.getByText("living-room-pc wartet auf Freigabe")).toBeVisible();
  await expect(attention.getByText("9C41-07AB-E2D5-3F18")).toBeVisible();
  await attention
    .getByRole("listitem")
    .filter({ hasText: "living-room-pc" })
    .getByRole("link", { name: "Prüfen" })
    .click();

  const waiting = page.getByRole("region", { name: "Wartende Geräte" });
  await expect(waiting.getByText("9C41-07AB-E2D5-3F18")).toBeVisible();
  await waiting.getByRole("button", { name: "living-room-pc freigeben" }).click();
  await expect(waiting.getByText("living-room-pc")).toHaveCount(0);
  await expect(devicesList(page).getByRole("region", { name: "living-room-pc" })).toBeVisible();
});

test("a device waiting in the LAN can be rejected", async ({ page }) => {
  await page.goto("/devices");
  const waiting = page.getByRole("region", { name: "Wartende Geräte" });
  await waiting.getByRole("button", { name: "living-room-pc ablehnen" }).click();
  await expect(waiting.getByText("living-room-pc")).toHaveCount(0);
  await expect(devicesList(page).getByRole("region", { name: "living-room-pc" })).toHaveCount(0);
});

test("a device can be removed", async ({ page }) => {
  page.on("dialog", (dialog) => dialog.accept());
  await page.goto("/devices");
  await page.getByRole("button", { name: "Aktionen für macbook" }).click();
  await page.getByRole("menuitem", { name: "Entfernen …" }).click();
  await expect(devicesList(page).getByRole("region", { name: "macbook" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Alle 5" })).toBeVisible();
});
