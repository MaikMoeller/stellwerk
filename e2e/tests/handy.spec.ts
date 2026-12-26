import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";

// The app on a phone: a menu instead of the sidebar, the shares as a list per folder, nothing
// that scrolls sideways, and what a finger taps at least 44 px high.

test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

const PAGES = [
  "/",
  "/folders",
  "/folders/projects",
  "/folders/projects?tab=settings",
  "/folders/paw/devices/steamdeck",
  "/folders/documents/devices/laptop",
  "/devices",
  "/devices/steamdeck",
  "/devices/pixel",
  "/conflicts",
  "/tokens",
  "/login",
];

async function scrollsSideways(page: Page) {
  return page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
}

/** Whether the element lies inside the visible screen. */
async function onScreen(page: Page, locator: Locator) {
  const box = await locator.boundingBox();
  const view = page.viewportSize();
  if (!box || !view) return false;
  return (
    box.x >= 0 && box.y >= 0 && box.x + box.width <= view.width && box.y + box.height <= view.height
  );
}

for (const size of [
  { width: 360, height: 780 },
  { width: 390, height: 844 },
  { width: 430, height: 932 },
  { width: 844, height: 390 },
]) {
  test(`no page scrolls sideways at ${size.width}×${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    for (const path of PAGES) {
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      expect(await scrollsSideways(page), path).toBe(false);
    }
  });
}

test("the menu replaces the sidebar and closes on a page", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeInViewport();
  await expect(page.getByRole("navigation", { name: "Hauptnavigation" })).toBeHidden();
  const open = page.getByRole("button", { name: "Menü öffnen" });
  expect((await open.boundingBox())?.height).toBeGreaterThanOrEqual(44);
  await open.click();
  const menu = page.getByRole("dialog", { name: "Menü" });
  await menu.getByRole("link", { name: /^Geräte/ }).click();
  await expect(menu).toBeHidden();
  await expect(page.getByRole("heading", { name: "Geräte", level: 1 })).toBeVisible();
});

test("language, colour scheme, version and logout in the menu are a finger high", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Menü öffnen" }).click();
  const menu = page.getByRole("dialog", { name: "Menü" });
  const targets = [
    ...(await menu.getByRole("group", { name: "Sprache" }).getByRole("button").all()),
    ...(await menu.getByRole("group", { name: "Farbschema" }).getByRole("button").all()),
    menu.getByRole("link", { name: /^Version/ }),
    menu.getByRole("button", { name: "Abmelden" }),
  ];
  expect(targets.length).toBe(7);
  for (const target of targets) {
    const box = await target.boundingBox();
    expect(box?.height, await target.textContent()).toBeGreaterThanOrEqual(44);
  }
});

test("a share's mode is picked from a list and applied from the bar at the bottom", async ({
  page,
}) => {
  await page.goto("/");
  const shares = page.getByRole("list", { name: "Freigabe-Matrix" });
  const photos = shares.getByRole("listitem", { name: "Photos" });
  const mode = photos.getByRole("combobox", { name: "Modus für Photos auf macbook" });
  await expect(mode).toHaveText("Senden");
  // Named by its label and what it shows, as a native select is (WCAG 2.5.3).
  await expect(mode).toHaveAccessibleName("Modus für Photos auf macbook Senden");
  expect((await mode.boundingBox())?.height).toBeGreaterThanOrEqual(44);
  await mode.click();
  const options = page.getByRole("listbox");
  expect(await onScreen(page, options)).toBe(true);
  await expect(page.getByRole("option", { name: "Senden", exact: true })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await page.getByRole("option", { name: "Beides" }).click();
  await expect(mode).toHaveText("Beides");

  const apply = page.getByRole("button", { name: "Anwenden" });
  expect(await onScreen(page, apply)).toBe(true);
  await apply.click();
  await expect(page.getByText("Gespeichert, wird an die Geräte übertragen.")).toBeVisible();
  await expect(apply).toBeHidden();
  await expect(mode).toHaveText("Beides");
});

test("the files behind a percentage open from the folder's list and fit the screen", async ({
  page,
}) => {
  await page.goto("/");
  await page
    .getByRole("link", { name: "73 % – Dateien ansehen: PAW Patrol World auf steamdeck" })
    .click();
  for (const width of [360, 390, 430]) {
    await page.setViewportSize({ width, height: 844 });
    const save = page.getByRole("button", { name: /^GameProgression\.sav/ });
    expect((await save.boundingBox())?.height).toBeGreaterThanOrEqual(44);
    await save.click();
    await page.getByRole("button", { name: "Stand vom Server holen" }).click();
    const yes = page.getByRole("button", { name: "Ja, vom Server holen" });
    await yes.scrollIntoViewIfNeeded();
    expect(await onScreen(page, yes), `${width}`).toBe(true);
    expect(await scrollsSideways(page), `${width}`).toBe(false);
    // The signs stay beside the names, without scrolling the tree sideways.
    const table = page.getByRole("table", { name: "Nicht synchrone Dateien" });
    const fits = await table.evaluate(
      (el) => el.parentElement && el.parentElement.scrollWidth <= el.parentElement.clientWidth,
    );
    expect(fits, `${width}`).toBe(true);
    await save.click();
  }
});

test("a conflict is resolved on a phone", async ({ page }) => {
  await page.goto("/conflicts");
  const card = page.getByRole("region", { name: "Konflikt in haul/src/config.ts" });
  await expect(card.getByText("+ timeoutMs: 30_000,")).toBeVisible();
  await card.getByRole("button", { name: "Beide behalten" }).click();
  await expect(page.getByText("Keine Konflikte. Alles ist eindeutig.")).toBeVisible();
});

test("pairing fits the screen and its close button a finger", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Gerät koppeln" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät koppeln" });
  await expect(dialog.getByTestId("pair-command")).toContainText("K7Q2-MX9P-41TZ");
  expect(await onScreen(page, dialog)).toBe(true);
  const close = dialog.getByRole("button", { name: "Dialog schließen" });
  const box = await close.boundingBox();
  expect(box?.width).toBeGreaterThanOrEqual(44);
  expect(box?.height).toBeGreaterThanOrEqual(44);
  await expect(dialog.getByText("Neues Gerät verbunden")).toBeVisible({ timeout: 10_000 });
  await dialog.getByLabel("Name").fill("workshop");
  await dialog.getByRole("button", { name: "Fertig" }).click();
  await expect(dialog).toBeHidden();
  await expect(
    page.getByRole("list", { name: "Geräteliste" }).getByRole("region", { name: "workshop" }),
  ).toBeVisible();
});

test("a new folder picks its device from a list inside the dialog", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  const dialog = page.getByRole("dialog", { name: "Neuer Ordner" });
  await dialog.getByRole("combobox", { name: "Gerät" }).click();
  const options = page.getByRole("listbox");
  expect(await onScreen(page, options)).toBe(true);
  await page.getByRole("option", { name: "macbook" }).click();
  await expect(dialog.getByRole("combobox", { name: "Gerät" })).toHaveText("macbook");
  await dialog.getByLabel("Name").fill("Notizen");
  await dialog.getByRole("button", { name: "Anlegen" }).click();
  await expect(dialog).toBeHidden();
  const notes = page.getByRole("list", { name: "Freigabe-Matrix" }).getByRole("listitem", {
    name: "Notizen",
  });
  await expect(notes.getByRole("combobox", { name: "Modus für Notizen auf macbook" })).toHaveText(
    "Beides",
  );
});

test("the ID of a waiting phone has the width of the screen, its buttons stand below", async ({
  page,
}) => {
  await page.goto("/devices");
  const waiting = page.getByRole("region", { name: "Wartende Geräte" });
  const id = await waiting.getByText("Geräte-ID", { exact: false }).last().boundingBox();
  const accept = await waiting.getByRole("button", { name: "Galaxy S25 annehmen" }).boundingBox();
  expect(id?.width).toBeGreaterThan(200);
  expect(accept?.y).toBeGreaterThanOrEqual((id?.y ?? 0) + (id?.height ?? 0));
});

test("each of several problem folders on a card can be hit with a finger", async ({ page }) => {
  await page.goto("/devices");
  const link = page.getByRole("link", { name: "Documents: Fehler" });
  await expect(link).toBeVisible();
  // The demo has one such folder per device at most; a second one stands below it.
  const heights = await link.evaluate((first) => {
    const line = first.parentElement as HTMLElement;
    const second = line.appendChild(first.cloneNode(true) as HTMLElement);
    for (const each of [first as HTMLElement, second]) each.style.flexBasis = "100%";
    line.scrollIntoView({ block: "center" });
    return [first, second].map((each) => {
      const { left, top, height } = each.getBoundingClientRect();
      const rows = Array.from({ length: Math.round(height) }, (_, y) => top + y + 0.5);
      return rows.filter((y) => document.elementFromPoint(left + 10, y) === each).length;
    });
  });
  expect(Math.min(...heights)).toBeGreaterThanOrEqual(44);
});

test("device cards stack in one column", async ({ page }) => {
  await page.goto("/devices");
  const cards = page.getByRole("list", { name: "Geräteliste" }).getByRole("region");
  const first = await cards.nth(0).boundingBox();
  const second = await cards.nth(1).boundingBox();
  expect(second?.x).toBe(first?.x);
  expect(second?.y).toBeGreaterThan((first?.y ?? 0) + (first?.height ?? 0));
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the phone layout has no accessibility violations in ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    for (const path of ["/", "/devices", "/folders/projects", "/folders/paw/devices/steamdeck"]) {
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      const { violations } = await new AxeBuilder({ page }).analyze();
      expect(violations.map((v) => `${path} ${v.id}`)).toEqual([]);
    }
    await page.getByRole("button", { name: "Menü öffnen" }).click();
    await expect(page.getByRole("dialog", { name: "Menü" })).toBeVisible();
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map((v) => `menu ${v.id}`)).toEqual([]);
  });
}

test("a long name without a break does not push the draft sideways", async ({ page }) => {
  const name = "Baustelle_Musterstrasse_12_Dokumentation_Bauabschnitt_3_2026";
  await page.goto("/");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  await page.getByLabel("Name", { exact: true }).fill(name);
  await page.getByRole("button", { name: "Anlegen" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  const folder = page.getByRole("listitem", { name });
  await folder.getByRole("button", { name: /ohne diesen Ordner/ }).click();
  await folder.getByRole("combobox").nth(1).click();
  await page.getByRole("option", { name: "Empfangen" }).click();
  const draft = page.getByRole("list", { name: "Das ändert sich" }).locator("xpath=..");
  expect(await draft.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
});
