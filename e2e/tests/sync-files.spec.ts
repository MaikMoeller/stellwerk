import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// The page behind a percentage: which files of a folder are not in sync on one device. The
// Steamdeck only receives PAW Patrol World and saved the game itself. The demo answers like the
// real Zentrale (web/src/demo/why.ts).

const PAGE = "/folders/paw/devices/steamdeck";
const save = /^GameProgression\.sav/;

const tree = (page: Page) => page.getByRole("table", { name: "Nicht synchrone Dateien" });
const row = (page: Page, name: RegExp) =>
  tree(page)
    .getByRole("row")
    .filter({ has: page.getByRole("button", { name }) });

test("the percentage on a cell opens the page of that device's files", async ({ page }) => {
  await page.goto("/");
  await page
    .getByRole("link", { name: "73 % – Dateien ansehen: PAW Patrol World auf steamdeck" })
    .click();
  await expect(page).toHaveURL(new RegExp(`${PAGE}$`));
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "PAW Patrol World", level: 1 })).toBeVisible();
  await expect(page.getByText(/^steamdeck · Stand: \d\d:\d\d$/)).toBeVisible();
  await expect(
    page.getByRole("list", { name: "Zusammenfassung" }).getByRole("listitem"),
  ).toHaveText(["1 anders", "1 fehlt", "1 Konfliktkopie", "2.000 kommen noch"]);
  await page
    .getByRole("navigation", { name: "Pfad" })
    .getByRole("link", { name: "Übersicht" })
    .click();
  await expect(page).toHaveURL(/\/$/);
});

test("the tree is open where someone has to look and folded where files only come", async ({
  page,
}) => {
  await page.goto(PAGE);
  await expect(row(page, save)).toContainText("anders als auf dem Server");
  await expect(row(page, /^user\.reg/)).toContainText("fehlt");
  await expect(row(page, /sync-conflict/)).toContainText("Konfliktkopie");
  // 1 000 files in two directories: folded into one row, two after a click.
  await expect(row(page, /^windows/)).toContainText("1.000 kommen noch");
  await expect(row(page, /^system32/)).toHaveCount(0);
  await page.getByRole("button", { name: /^windows/ }).click();
  await expect(row(page, /^system32/)).toContainText("577 kommen noch");
  await page.getByRole("button", { name: /^system32/ }).click();
  await expect(row(page, /^file0099\.dll/)).toBeVisible();
  await expect(row(page, /^file0100\.dll/)).toHaveCount(0);
  await page.getByRole("button", { name: "Weitere 100 anzeigen" }).click();
  await expect(row(page, /^file0100\.dll/)).toBeVisible();
  await page.getByRole("button", { name: /^windows/ }).click();
  await expect(row(page, /^system32/)).toHaveCount(0);
});

test("the column heads stay in view while the tree scrolls", async ({ page }) => {
  await page.goto(PAGE);
  await page.getByRole("button", { name: /^windows/ }).click();
  await page.getByRole("button", { name: /^system32/ }).click();
  await row(page, /^file0099\.dll/).scrollIntoViewIfNeeded();
  await expect(tree(page).getByRole("columnheader", { name: "steamdeck" })).toBeInViewport();
});

test("the search narrows the tree to matching files and opens it", async ({ page }) => {
  await page.goto(PAGE);
  const search = page.getByRole("searchbox", { name: "In betroffenen Dateien suchen" });
  await search.fill("syswow64 file0001");
  await expect(row(page, /^file0001\.dll/)).toBeVisible();
  await expect(row(page, save)).toHaveCount(0);
  await search.fill("gibt es nicht");
  await expect(page.getByText("Keine Datei passt.")).toBeVisible();
});

test("the search shows its hits also in a directory folded before", async ({ page }) => {
  await page.goto(PAGE);
  // Opened and folded again by hand: the search still has to show what it finds in there.
  await page.getByRole("button", { name: /^windows/ }).click();
  await page.getByRole("button", { name: /^windows/ }).click();
  await page.getByRole("button", { name: /^prefix/ }).click();
  const search = page.getByRole("searchbox", { name: "In betroffenen Dateien suchen" });
  await search.fill("file0001");
  // One in each of the five directories of the update.
  await expect(row(page, /^file0001\.dll/)).toHaveCount(5);
  // Without the search the tree is as it was left.
  await search.fill("");
  await expect(row(page, /^prefix/)).toBeVisible();
  await expect(row(page, /^windows/)).toHaveCount(0);
});

test("a file shows both versions, the newer one marked, and the reason", async ({ page }) => {
  await page.goto(PAGE);
  await page.getByRole("button", { name: save }).click();
  await expect(tree(page).getByText("145.101 B")).toBeVisible();
  await expect(tree(page).getByText("von workbench")).toBeVisible();
  // The deck's version is the newer one.
  const newer = tree(page).locator("dl > div").filter({ hasText: "neuer" });
  await expect(newer).toHaveCount(1);
  await expect(newer).toContainText("145.092 B");
  await expect(
    tree(page).getByText("steamdeck hat die Datei selbst geändert.", { exact: false }),
  ).toBeVisible();
  await expect(tree(page).getByText("Der Stand auf steamdeck ist neuer.")).toBeVisible();

  // A file on its way has nothing to decide.
  await page.getByRole("button", { name: save }).click();
  await page.getByRole("button", { name: /^game/ }).click();
  await page.getByRole("button", { name: /^Content\/Paks/ }).click();
  await page.getByRole("button", { name: /^file0000\.dll/ }).click();
  await expect(tree(page).getByText("Sie wartet auf die Übertragung.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Stand/ })).toHaveCount(0);
});

test("getting the server's version asks first and then says so", async ({ page }) => {
  await page.goto(PAGE);
  await page.getByRole("button", { name: save }).click();
  const action = page.getByRole("button", { name: "Stand vom Server holen" });
  await action.click();
  const ask = page.getByRole("region", { name: "Stand vom Server holen" });
  await expect(ask).toContainText("Betrifft 2 Dateien in diesem Ordner.");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await ask.getByRole("button", { name: "Abbrechen" }).click();
  await expect(ask).toHaveCount(0);
  await expect(row(page, save)).toHaveCount(1);

  await action.click();
  await ask.getByRole("button", { name: "Ja, vom Server holen" }).click();
  const done = page.getByText("steamdeck holt jetzt den Stand vom Server.");
  await expect(done).toBeInViewport();
  await expect(done).toBeFocused();
  await expect(row(page, save)).toHaveCount(0);
  await expect(page.getByRole("list", { name: "Zusammenfassung" })).toContainText(
    "2.000 kommen noch",
  );
});

test("using the device's version everywhere lets it send too", async ({ page }) => {
  await page.goto(PAGE);
  await page.getByRole("button", { name: save }).click();
  await page.getByRole("button", { name: "Stand des Geräts überall verwenden" }).click();
  await expect(
    page.getByRole("region", { name: "Stand des Geräts überall verwenden" }),
  ).toContainText("steamdeck steht in diesem Ordner danach auf „Beides“");
  await page.getByRole("button", { name: "Ja, überall verwenden" }).click();
  await expect(page.getByText(/^steamdeck steht jetzt auf „Beides“/)).toBeVisible();
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await expect(
    page.getByRole("button", { name: /^PAW Patrol World auf steamdeck: Beides/ }),
  ).toBeVisible();
});

test("a file that failed says what is wrong and what helps, then the engine's words", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("link", { name: "99 % – Dateien ansehen: Documents auf laptop" }).click();
  await expect(page.getByRole("list", { name: "Zusammenfassung" })).toHaveText("2 Fehler");
  await page.getByRole("button", { name: /^tax-return\.pdf/ }).click();
  await expect(page.getByText("laptop darf die Datei nicht speichern")).toBeVisible();
  await expect(page.getByText("Was du tun kannst: Gib auf laptop dem Benutzer")).toBeVisible();
  await page.getByRole("button", { name: /^budget\.xlsx/ }).click();
  await expect(
    page.getByText("Die Datei ist auf laptop gerade in einem Programm geöffnet."),
  ).toBeVisible();
  await expect(page.getByText("Was du tun kannst: Schließ auf laptop das Programm")).toBeVisible();
  await expect(page.getByText("file is being used by another process")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Stand/ })).toHaveCount(0);
});

test("a device that is offline says so once, above the files", async ({ page }) => {
  await page.goto("/folders/projects/devices/office");
  await expect(page.getByText(/^office-pc ist seit 3 Tagen offline/)).toHaveCount(1);
  await expect(page.getByRole("list", { name: "Zusammenfassung" })).toHaveText("202 kommen noch");
  await expect(page.getByText("Angezeigt sind die ersten 5 Dateien.")).toBeVisible();
});

test("with nothing open the page only says that everything is in sync", async ({ page }) => {
  await page.goto("/folders/music/devices/laptop");
  await expect(page.getByText("Alles synchron")).toBeVisible();
  await expect(tree(page)).toHaveCount(0);
  await expect(page.getByRole("searchbox")).toHaveCount(0);
});

test("the overview and the folder page lead to the files too", async ({ page }) => {
  await page.goto("/");
  await page
    .getByRole("region", { name: "Braucht dich" })
    .getByRole("listitem")
    .filter({ hasText: "PAW Patrol World: steamdeck" })
    .getByRole("link", { name: "Ansehen" })
    .click();
  await expect(page).toHaveURL(new RegExp(`${PAGE}$`));
  await page
    .getByRole("navigation", { name: "Pfad" })
    .getByRole("link", { name: "PAW Patrol World" })
    .click();
  await page.getByRole("link", { name: "Dateien ansehen: PAW Patrol World auf steamdeck" }).click();
  await expect(page).toHaveURL(new RegExp(`${PAGE}$`));
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`an open file with its question has no accessibility violations in ${colorScheme}`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto(PAGE);
    await page.getByRole("button", { name: save }).click();
    await page.getByRole("button", { name: "Stand vom Server holen" }).click();
    await expect(page.getByRole("button", { name: "Ja, vom Server holen" })).toBeVisible();
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(
      violations.map(({ id, nodes }) => ({ id, targets: nodes.map((n) => n.target) })),
    ).toEqual([]);
  });
}

test("the counts in the sidebar share one centred column", async ({ page }) => {
  await page.goto("/");
  const nav = page.getByRole("navigation", { name: "Hauptnavigation" });
  const centre = async (name: RegExp, count: string) => {
    const box = await nav
      .getByRole("link", { name })
      .getByText(count, { exact: true })
      .boundingBox();
    if (!box) throw new Error(`no count in ${name}`);
    return box.x + box.width / 2;
  };
  const folders = await centre(/^Ordner/, "5");
  expect(await centre(/^Geräte/, "6")).toBeCloseTo(folders, 0);
  expect(await centre(/^Konflikte/, "1")).toBeCloseTo(folders, 0);
});
