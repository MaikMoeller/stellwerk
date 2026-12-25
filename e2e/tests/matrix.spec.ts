import { expect, type Page, test } from "@playwright/test";
import { pickMode } from "./pick-mode";

test("a draft collects changes until it is applied or discarded", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Beides/ })).toBeVisible();
  await expect(page.getByText("1 ungespeicherte Änderung.")).toBeVisible();
  await expect(
    page.getByText("Wird sofort auf allen betroffenen Geräten angewendet."),
  ).toBeVisible();

  await page.getByRole("button", { name: "Verwerfen" }).click();
  await expect(page.getByText("ungespeicherte Änderung")).toBeHidden();
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Aus/ })).toBeVisible();

  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText("Gespeichert, wird an die Geräte übertragen.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Beides/ })).toBeVisible();
  await expect(page.getByText("Revision 13", { exact: true })).toBeVisible();
});

test("a folder new on a device asks where it goes there", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await expect(page.getByText("Wo soll es auf dem Gerät liegen?")).toBeVisible();
  const path = page.getByRole("textbox", { name: "Photos auf laptop" });
  await expect(path).toHaveAttribute("placeholder", "~/Stellwerk/Photos");

  await page.getByRole("button", { name: "Ordner auf laptop auswählen" }).click();
  const picker = page.getByRole("dialog", { name: "Ordner auf laptop" });
  await picker.getByRole("button", { name: "Pictures" }).click();
  await picker.getByRole("button", { name: "Diesen Ordner wählen" }).click();
  await expect(path).toHaveValue("C:\\Users\\demo\\Pictures");

  // A share the device already has keeps its path: no field for it.
  await pickMode(page, "Projects auf laptop: Beides", "Senden");
  await expect(page.getByRole("textbox", { name: "Projects auf laptop" })).toHaveCount(0);

  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText("Wo soll es auf dem Gerät liegen?")).toBeHidden();
  await page.getByRole("link", { name: "Photos", exact: true }).click();
  await expect(page.getByLabel("Pfad auf laptop")).toHaveValue("C:\\Users\\demo\\Pictures");
});

test("changes for an offline device wait for it", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Music auf office-pc: Aus", "Beides");
  await expect(
    page.getByText("1 davon betrifft ein Offline-Gerät und wird nachgeholt."),
  ).toBeVisible();
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText(/1 wartet auf Offline-Geräte/)).toBeVisible();
  const music = page.getByRole("row", { name: /Music/ });
  await expect(music.getByText("wartet", { exact: true })).toBeVisible();
});

test("the hub column cannot be switched off", async ({ page }) => {
  await page.goto("/");
  const projects = page.getByRole("row", { name: /Projects/ });
  await expect(projects.getByText("Speichert")).toBeVisible();
  await expect(projects.getByRole("button", { name: /auf Server/ })).toHaveCount(0);
});

test("every device column is equally wide, a long name is cut and in the title", async ({
  page,
}) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "living-room-pc freigeben" }).click();
  await page.getByRole("link", { name: "Übersicht" }).click();
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  const name = table.getByTitle("living-room-pc", { exact: true });
  await expect(name).toBeVisible();
  expect(await name.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);

  const [, ...columns] = await table.getByRole("columnheader").all();
  const boxes = await Promise.all(columns.map((column) => column.boundingBox()));
  expect(boxes.length).toBeGreaterThan(2);
  expect(new Set(boxes.map((box) => Math.round(box?.width ?? 0))).size).toBe(1);
});

test("with more devices than fit, the folder column keeps its width and the matrix scrolls", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto("/");
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  const folders = await table.getByRole("columnheader").first().boundingBox();
  expect(Math.round(folders?.width ?? 0)).toBe(220);
  const hidden = await table.evaluate(({ parentElement: box }) =>
    box ? box.scrollWidth - box.clientWidth : 0,
  );
  expect(hidden).toBeGreaterThan(0);
});

test("the matrix has no scrollbar while its columns fit", async ({ page }) => {
  page.on("dialog", (dialog) => dialog.accept());
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.goto("/devices");
  // Without the phone the last column is steamdeck, whose progress label leads to its files.
  await page.getByRole("button", { name: "Aktionen für pixel-9" }).click();
  await page.getByRole("menuitem", { name: "Entfernen …" }).click();
  await page.getByRole("link", { name: "Übersicht" }).click();
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  await expect(table.getByRole("columnheader").last()).toContainText("steamdeck");
  const hidden = await table.evaluate(({ parentElement: box }) =>
    box ? box.scrollWidth - box.clientWidth : null,
  );
  expect(hidden).toBe(0);
});

test("the server and six devices fit on a wide screen without scrolling", async ({ page }) => {
  await page.setViewportSize({ width: 1520, height: 1000 });
  await page.goto("/");
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  // The folder column, the server and six devices
  await expect(table.getByRole("columnheader")).toHaveCount(8);
  const hidden = await table.evaluate(({ parentElement: box }) =>
    box ? box.scrollWidth - box.clientWidth : null,
  );
  expect(hidden).toBe(0);
});

test("what needs you is open when it is urgent, and stays folded once folded", async ({ page }) => {
  await page.goto("/");
  const card = page.getByRole("region", { name: "Braucht dich" });
  const toggle = card.getByRole("button", { name: /^Braucht dich \d+$/ });
  // The demo has a conflict.
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  const count = Number((await toggle.textContent())?.match(/\d+/)?.[0]);
  await expect(card.getByRole("listitem")).toHaveCount(count);

  await toggle.click();
  await expect(card.getByRole("listitem")).toHaveCount(0);
  await page.reload();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
});

test("a new folder appears as a row", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  await page.getByLabel("Name").fill("Spielstände");
  await page.getByRole("button", { name: "Anlegen" }).click();
  await expect(page.getByRole("link", { name: "Spielstände" })).toBeVisible();
});

test("folders and devices show what is happening right now", async ({ page }) => {
  await page.goto("/");
  const photos = page.getByRole("row", { name: /Photos/ });
  await expect(photos.getByText("Läuft · 72 %")).toBeVisible();
  await expect(photos.getByText("61.004 Dateien · 412 GB")).toBeVisible();
  await expect(page.getByRole("row", { name: /Documents/ }).getByText("Fehler")).toBeVisible();
  await expect(page.getByText("Fehler in Documents auf laptop")).toBeVisible();
  await expect(page.getByText("office-pc seit 3 Tagen offline", { exact: true })).toBeVisible();
  await expect(page.getByText("workbench hat 18 Dateien in Projects geändert")).toBeVisible();

  await page
    .getByRole("navigation")
    .getByRole("link", { name: /^Geräte/ })
    .click();
  await expect(page.getByText("Lädt 18 Änderungen · 72 %")).toBeVisible();
  await expect(page.getByText("214 Änderungen warten auf dem Server")).toBeVisible();
});

test("a draft outlives a look at the files of a device", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await page.getByRole("textbox", { name: "Photos auf laptop" }).fill("D:\\Pictures");
  await page.getByRole("link", { name: /PAW Patrol World.*steamdeck/ }).click();
  await expect(page).toHaveURL(/\/folders\/[^/]+\/devices\//);
  await page.goBack();
  await expect(page.getByText("1 ungespeicherte Änderung.")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Photos auf laptop" })).toHaveValue(
    "D:\\Pictures",
  );

  await page.getByRole("button", { name: "Verwerfen" }).click();
  await page.getByRole("link", { name: "Photos", exact: true }).click();
  await page.goBack();
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Aus/ })).toBeVisible();
  await expect(page.getByText("ungespeicherte Änderung")).toBeHidden();
});

test("an applied draft is gone and does not undo a later change elsewhere", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText("Gespeichert, wird an die Geräte übertragen.")).toBeVisible();

  await page.getByRole("link", { name: "Photos", exact: true }).click();
  await page.getByRole("combobox", { name: "Modus für laptop" }).click();
  await page.getByRole("option", { name: "Nur empfangen" }).click();
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("button", { name: "Verwerfen" })).toHaveCount(0);
  await page.getByRole("link", { name: "Übersicht" }).click();
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Empfangen/ })).toBeVisible();
  await expect(page.getByText("ungespeicherte Änderung")).toHaveCount(0);
});

test("any mode is one choice away, and the draft says what it does", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Empfangen");
  const summary = page.getByRole("list", { name: "Das ändert sich" });
  await expect(summary).toHaveText("Photos kommt neu auf laptop und braucht dort 412 GB.");
  await pickMode(page, "Photos auf laptop: Empfangen", "Aus");
  await expect(summary).toHaveCount(0);
});

test("device names and the draft stay in sight in a long matrix", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 520 });
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  const box = table.locator("xpath=..");
  // From its top, so that the wheel moves the matrix and not the page.
  await box.evaluate((el) => {
    el.scrollTop = 0;
    el.scrollIntoView({ block: "end" });
  });
  await box.hover();
  await page.mouse.wheel(0, 200);
  expect(await box.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeGreaterThan(0);
  await expect(table.getByRole("row").last()).toBeInViewport({ ratio: 0.8 });
  await expect(table.getByTitle("laptop", { exact: true })).toBeInViewport();
  await expect(page.getByRole("button", { name: "Anwenden" })).toBeInViewport();
});

test("a long list of folders can be searched", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("searchbox", { name: "Ordner suchen" })).toHaveCount(0);
  for (const name of ["Baustelle 10", "Baustelle 2", "Archiv"]) {
    await page.getByRole("button", { name: "Neuer Ordner" }).click();
    await page.getByLabel("Name").fill(name);
    await page.getByRole("button", { name: "Anlegen" }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
  }
  await page.getByRole("searchbox", { name: "Ordner suchen" }).fill("bau");
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  await expect(table.getByRole("link")).toHaveText(["Baustelle 2", "Baustelle 10"]);
  await page.getByRole("searchbox", { name: "Ordner suchen" }).fill("nichts davon");
  await expect(page.getByText("Kein Ordner passt zur Suche.")).toBeVisible();
});

/** The focused control if other content hides it, looked at in three places of its left edge. */
const hiddenFocus = (page: Page) =>
  page.evaluate(() => {
    const focused = document.activeElement as HTMLElement;
    const { x, y, height } = focused.getBoundingClientRect();
    const seen = [0.1, 0.5, 0.9].some((part) => {
      const hit = document.elementFromPoint(x + 8, y + height * part);
      return hit !== null && (focused.contains(hit) || hit.contains(focused));
    });
    return seen ? [] : [focused.getAttribute("aria-label") ?? focused.textContent];
  });

/** Presses `key` until the focus leaves the matrix; what was hidden on the way. */
const hiddenOnTheWay = async (page: Page, key: string, matrix = "table") => {
  const inside = page.locator(`[aria-labelledby=matrix-title] ${matrix}`).first();
  const hidden: (string | null)[] = [];
  for (let step = 0; step < 90; step++) {
    await page.keyboard.press(key);
    if (!(await inside.evaluate((el) => el.contains(document.activeElement)))) {
      expect(step).toBeGreaterThan(5);
      return hidden;
    }
    hidden.push(...(await hiddenFocus(page)));
  }
  return hidden;
};

test("the keyboard focus is not hidden under the device names", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 500 });
  await page.goto("/");
  for (const name of ["Eins", "Zwei", "Drei", "Vier", "Fünf"]) {
    await page.getByRole("button", { name: "Neuer Ordner" }).click();
    await page.getByLabel("Name", { exact: true }).fill(name);
    await page.getByRole("button", { name: "Anlegen" }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
  }
  const rows = page.getByRole("table", { name: "Freigabe-Matrix" }).getByRole("row");
  await rows.last().getByRole("button").last().focus();
  expect(await hiddenOnTheWay(page, "Shift+Tab")).toEqual([]);
});

test("the keyboard focus is not hidden under the draft", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 700 });
  await page.goto("/");
  await pickMode(page, "Photos auf laptop: Aus", "Beides");
  await page.evaluate(() => window.scrollTo(0, 0));
  const table = page.getByRole("table", { name: "Freigabe-Matrix" });
  await table.getByRole("link").first().focus();
  expect(await hiddenOnTheWay(page, "Tab")).toEqual([]);
});

test("nor in the list a narrow window shows instead of the table", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 700 });
  await page.goto("/");
  const folder = page.getByRole("listitem", { name: "Photos" });
  await folder.getByRole("button", { name: /ohne diesen Ordner/ }).click();
  await folder.getByRole("combobox").last().click();
  await page.getByRole("option", { name: "Empfangen" }).click();
  await expect(page.getByRole("list", { name: "Das ändert sich" })).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.locator("[aria-labelledby=matrix-title] li a").first().focus();
  expect(await hiddenOnTheWay(page, "Tab", "ul:has(a)")).toEqual([]);
});
