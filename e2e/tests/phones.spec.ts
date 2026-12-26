import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { pickMode } from "./pick-mode";

// Android-Handys ohne Agent (Syncthing-Fork): koppeln über den QR-Code des Servers, Einladungen
// und Status aus Sicht des Hubs. Die Demo hat pixel-9 und ein klopfendes Galaxy S25.

const card = (page: Page, name: string) =>
  page.getByRole("list", { name: "Geräteliste" }).getByRole("region", { name });

test("a phone scans the server's ID, is accepted and backs up its camera", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Gerät koppeln" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät koppeln" });
  await dialog.getByRole("tab", { name: "Android-Handy" }).click();
  await expect(
    dialog.getByRole("img", { name: "QR-Code mit der Geräte-ID des Servers" }),
  ).toBeVisible();
  await expect(dialog.getByText("7NWEN3C-CKTJNSA-XB6VQ3A", { exact: false })).toBeVisible();
  await expect(dialog.getByText("tcp://nas.local:22001")).toBeVisible();

  const knocked = dialog.getByRole("list", { name: "Handys, die sich gemeldet haben" });
  await expect(knocked.getByText("MFZWI3D-BONSGYC", { exact: true })).toBeVisible();
  await knocked.getByRole("button", { name: "Galaxy S25 annehmen" }).click();

  await expect(dialog.getByText("Handy angenommen")).toBeVisible();
  await expect(dialog.getByRole("checkbox", { name: /Kamera sichern/ })).toBeChecked();
  await dialog.getByRole("button", { name: "Handy mit 1 Ordner einrichten" }).click();
  await expect(dialog.getByText("Jetzt auf dem Handy")).toBeVisible();
  await expect(dialog.getByText("In der App: Ordnertyp „Nur senden“")).toBeVisible();
  await dialog.getByRole("button", { name: "Fertig" }).click();
  await expect(dialog).toBeHidden();

  await expect(card(page, "Galaxy S25")).toContainText("Android · Syncthing-Fork");
  await expect(card(page, "Galaxy S25")).toContainText("ohne Agent");
  await page.getByRole("link", { name: "Übersicht" }).click();
  await expect(
    page.getByRole("button", { name: /^Kamera Galaxy S25 auf Galaxy S25: Senden/ }),
  ).toBeVisible();
});

test("a typed device ID is checked before the phone is added", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Gerät koppeln" }).click();
  const dialog = page.getByRole("dialog", { name: "Gerät koppeln" });
  await dialog.getByRole("tab", { name: "Android-Handy" }).click();
  const field = dialog.getByLabel("Oder die Geräte-ID des Handys einfügen");
  await field.fill("not an id");
  await dialog.getByRole("button", { name: "Hinzufügen" }).click();
  await expect(dialog.getByText("not a Syncthing device ID")).toBeVisible();
  await field.fill("ylxzoxf rbg5xmr jvyr3ru mn3nypj 3zylv2v xhowrsg 6jbsfwv cy3tvaq");
  await dialog.getByRole("button", { name: "Hinzufügen" }).click();
  await expect(dialog.getByText("Handy angenommen")).toBeVisible();
  await expect(dialog.getByText("YLXZOXF-RBG5XMR")).toBeVisible();
});

test("an open invitation shows on the folder and needs someone", async ({ page }) => {
  await page.goto("/");
  const attention = page.getByRole("region", { name: "Braucht dich" });
  await expect(
    attention.getByText("Galaxy S25 wartet auf Freigabe", { exact: false }),
  ).toBeVisible();
  await expect(
    attention.getByText("pixel-9 hat die Einladung zu Documents noch nicht angenommen", {
      exact: false,
    }),
  ).toBeVisible();

  // In der Matrix: Einladung offen, und der Titel sagt, was in der App einzustellen ist.
  const cell = page.getByRole("button", { name: /^Documents auf pixel-9: Empfangen Einladung/ });
  await expect(cell).toHaveAttribute("title", /In der App: Ordnertyp „Nur empfangen“$/);

  await page.getByRole("link", { name: "Documents" }).first().click();
  const path = page.getByLabel("Pfad auf pixel-9");
  await expect(path).toBeDisabled();
  await expect(path).toHaveAttribute("placeholder", "Pfad wählst du in der App");
  await expect(page.getByText("Einladung offen – in der App annehmen")).toBeVisible();
  await expect(page.getByText("In der App: Ordnertyp „Nur empfangen“")).toBeVisible();

  // Den Ordnertyp wählt man auf dem Handy; hier sagt die Auswahl nur, was dort einzustellen ist.
  await page.getByRole("combobox", { name: "Modus für pixel-9" }).click();
  await page.getByRole("option", { name: "Nur senden" }).click();
  await expect(page.getByText("In der App: Ordnertyp „Nur senden“")).toBeVisible();

  await page.goto("/folders/photos");
  await expect(page.getByText("In der App: Ordnertyp „Nur senden“")).toBeVisible();
  await expect(page.getByRole("button", { name: "Ordner auf pixel-9 auswählen" })).toHaveCount(0);
});

test("a phone gets a folder in the matrix without being asked for a path", async ({ page }) => {
  await page.goto("/");
  await pickMode(page, "Music auf pixel-9: Aus", "Beides");
  await expect(page.getByText("Wo soll es auf dem Gerät liegen?")).toBeHidden();
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText("Gespeichert, wird an die Geräte übertragen.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Music auf pixel-9: Beides/ })).toBeVisible();
});

test("a phone that knocked can be turned away", async ({ page }) => {
  await page.goto("/devices");
  const waiting = page.getByRole("region", { name: "Wartende Geräte" });
  await expect(waiting.getByText("von 192.168.1.42:51820", { exact: false })).toBeVisible();
  await waiting.getByRole("button", { name: "Galaxy S25 ablehnen" }).click();
  await expect(waiting.getByText("Galaxy S25")).toHaveCount(0);
  await expect(card(page, "Galaxy S25")).toHaveCount(0);
});

test("a phone's card says the invitation is open and leads to the folder", async ({ page }) => {
  await page.goto("/devices");
  const pixel = card(page, "pixel-9");
  await expect(pixel).toContainText("Einladung offen");
  await expect(pixel).toContainText("1 Einladung offen – in der App annehmen");
  await expect(pixel).toContainText("Documents: Einladung offen");
  await expect(pixel).toContainText("Android · Syncthing-Fork");
  await expect(pixel).toContainText("ohne Agent");
  await expect(pixel).not.toContainText("Agent 0.");
  // Vor den Geräten, mit denen alles in Ordnung ist: Jemand muss in der App annehmen.
  const names = await page
    .getByRole("list", { name: "Geräteliste" })
    .getByRole("heading", { level: 2 })
    .allTextContents();
  expect(names.indexOf("pixel-9")).toBeLessThan(names.indexOf("office-pc"));
  await pixel.getByRole("link", { name: "Documents: Einladung offen" }).click();
  await expect(page.getByRole("heading", { name: "Documents", level: 1 })).toBeVisible();
  await expect(page.getByText("Einladung offen – in der App annehmen")).toBeVisible();
});

test("the list and the device page mark a phone without the agent", async ({ page }) => {
  await page.goto("/devices");
  await page.getByRole("button", { name: "Liste" }).click();
  const row = page.getByRole("list", { name: "Geräteliste" }).getByRole("listitem", {
    name: "pixel-9",
  });
  await expect(row).toContainText("Android · Syncthing-Fork · ohne Agent");
  await expect(row).toContainText("Einladung offen");

  await page.goto("/devices/pixel");
  await expect(page.getByRole("heading", { name: "pixel-9", level: 1 })).toBeVisible();
  await expect(page.getByText("Android · Syncthing-Fork · ohne Agent")).toBeVisible();
  await expect(
    page.getByText("Auf diesem Handy läuft Syncthing-Fork ohne Stellwerk-Agent", { exact: false }),
  ).toBeVisible();
  await expect(page.getByText("Update verfügbar")).toHaveCount(0);
  const folders = page.getByRole("region", { name: "Ordner" });
  await expect(folders.getByRole("listitem").filter({ hasText: "Documents" })).toContainText(
    "In der App: Ordnertyp „Nur empfangen“",
  );
  await expect(folders.getByText("Einladung offen – in der App annehmen")).toBeVisible();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`a phone's device page in ${colorScheme} has no accessibility violations`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/devices/pixel");
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map((v) => v.id)).toEqual([]);
  });
}

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  test("the matrix cards mark the invitation and name the folder type for the app", async ({
    page,
  }) => {
    await page.goto("/");
    const documents = page
      .getByRole("list", { name: "Freigabe-Matrix" })
      .getByRole("listitem", { name: "Documents" });
    const pixel = documents.getByRole("listitem").filter({ hasText: "pixel-9" });
    await expect(pixel).toContainText("Einladung");
    await expect(pixel).toContainText("In der App: Ordnertyp „Nur empfangen“");
    // Ein Gerät mit Agent übernimmt Ordner selbst: keine Einladung, kein Ordnertyp für die App.
    const macbook = documents.getByRole("listitem").filter({ hasText: "macbook" });
    await expect(macbook).not.toContainText("Einladung");
    await expect(macbook).not.toContainText("In der App");
  });
});
