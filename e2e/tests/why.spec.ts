import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

// "Why not 100 %?": the Steamdeck only receives PAW Patrol World and saved the game itself. The
// demo answers like the real Zentrale (web/src/demo/why.ts).

const save = "GameProgression.sav";

test("the percentage on a cell says why and offers what to do", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Warum? PAW Patrol World auf steamdeck" }).click();
  const why = page.getByRole("dialog", { name: "PAW Patrol World auf steamdeck" });
  await expect(
    why.getByText(`steamdeck hat eine eigene Fassung von ${save} und behält sie.`),
  ).toBeVisible();
  await expect(why.getByText(/Darum bleibt steamdeck unter 100 %/)).toBeVisible();
  await expect(
    why.getByText(/^Auf steamdeck geändert \(.+\), neuer als die Fassung von workbench/),
  ).toBeVisible();
  await expect(why.getByText("145.092 B")).toBeVisible();

  // The newer save is on the deck: keeping it comes first.
  const actions = why.getByRole("button", { name: /^Fassung/ });
  await expect(actions.first()).toHaveText("Fassung von steamdeck behalten");
  await why.getByRole("button", { name: "Fassung vom Server übernehmen" }).click();
  await why.getByRole("button", { name: "Ja, alle 2 eigenen Änderungen ersetzen" }).click();
  await expect(why.getByText(/steamdeck übernimmt jetzt die Fassung vom Server/)).toBeVisible();
  await expect(
    why.getByText("Nichts zu tun, läuft: 2.000 Dateien werden gerade nach steamdeck übertragen."),
  ).toBeVisible();
});

test("keeping the device's version lets it send too", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Warum? PAW Patrol World auf steamdeck" }).click();
  const why = page.getByRole("dialog", { name: "PAW Patrol World auf steamdeck" });
  await why.getByRole("button", { name: "Fassung von steamdeck behalten" }).click();
  await expect(why.getByText(/Stellt steamdeck in diesem Ordner auf „Beides“/)).toBeVisible();
  await why.getByRole("button", { name: "Ja, steamdeck auf „Beides“ stellen" }).click();
  await expect(why.getByText(/steamdeck sendet jetzt auch/)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("button", { name: /^PAW Patrol World auf steamdeck: Beides/ }),
  ).toBeVisible();
});

test("the overview lists the kept save and leads to its reasons", async ({ page }) => {
  await page.goto("/");
  const attention = page.getByRole("region", { name: "Braucht dich" });
  const row = attention.getByRole("listitem").filter({ hasText: "PAW Patrol World: steamdeck" });
  await expect(row).toHaveText(/hat eigene Änderungen und gibt sie nicht weiter/);
  await row.getByRole("link", { name: "Ansehen" }).click();
  await expect(page).toHaveURL(/\/folders\/paw\?why=steamdeck$/);
  const why = page.getByRole("dialog", { name: "PAW Patrol World auf steamdeck" });
  await expect(why.getByText(`steamdeck hat eine eigene Fassung von ${save}`)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(why).toBeHidden();
  await expect(page).not.toHaveURL(/why=/);
});

test("among 2 000 files on their way the deck's own save stays on top", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Warum? PAW Patrol World auf steamdeck" }).click();
  const why = page.getByRole("dialog", { name: "PAW Patrol World auf steamdeck" });
  const totals = why.getByRole("region", { name: "Nach Grund" }).getByRole("button");
  await expect(totals).toHaveText([
    /Auf steamdeck geändert, wird nicht überschrieben\s*1 Datei · 145,1 KB/,
    /Konfliktkopien auf steamdeck\s*1 Datei/,
    /Wartet auf Übertragung vom Server\s*2\.000 Dateien · 2,3 GB/,
    /Nur auf steamdeck, zählt nicht mit\s*1 Datei/,
  ]);
  // The answer names the save at the top; its directory comes first and open, the 577 files of
  // system32 stay folded.
  await expect(why.getByText(`eigene Fassung von ${save}`, { exact: false })).toBeInViewport();
  await expect(why.getByText(save, { exact: true })).toBeVisible();
  const system32 = why.getByText("prefix/drive_c/windows/system32/", { exact: true });
  await expect(system32.locator("..")).toContainText("577 Dateien");
  await expect(why.getByText("file0000.dll").first()).toBeHidden();

  // Only the transfers, then a search within them.
  await totals.filter({ hasText: "Wartet auf Übertragung" }).click();
  await expect(why.getByText(save, { exact: true })).toBeHidden();
  await why.getByRole("searchbox", { name: "Pfad durchsuchen" }).fill("syswow64 file0001");
  await expect(why.getByText("1 Datei", { exact: true })).toBeVisible();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the answer in ${colorScheme} has no accessibility violations`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/");
    await page.getByRole("button", { name: "Warum? PAW Patrol World auf steamdeck" }).click();
    const why = page.getByRole("dialog", { name: "PAW Patrol World auf steamdeck" });
    await expect(why.getByText(save, { exact: true })).toBeVisible();
    const { violations } = await new AxeBuilder({ page }).include('[role="dialog"]').analyze();
    expect(
      violations.map(({ id, nodes }) => ({ id, targets: nodes.map((n) => n.target) })),
    ).toEqual([]);
  });
}
