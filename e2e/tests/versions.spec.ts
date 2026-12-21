import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// Die Versionen eines Ordners: Baum mit gelöschten Dateien, Vorschau, Herunterladen, Auswahl.

async function openVersions(page: Page) {
  await page.goto("/folders");
  await page.getByRole("link", { name: /Projects/ }).click();
  await page.getByRole("tab", { name: "Versionen" }).click();
  await expect(page.getByRole("button", { name: "haul", exact: true })).toBeVisible();
}

test("versions are a tree that says how far back they go", async ({ page }) => {
  await openVersions(page);
  await expect(
    page.getByText(/Der Server hebt Versionen 1 Jahr lang auf. Die älteste ist vom/),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "src", exact: true })).toHaveAttribute(
    "aria-expanded",
    "true",
  );
  // Eine Datei zeigt ihre Versionen erst aufgeklappt.
  const config = page.getByRole("button", { name: "config.ts" });
  await expect(page.getByRole("button", { name: /config.ts vom .* wiederherstellen/ })).toHaveCount(
    0,
  );
  await config.click();
  await expect(page.getByRole("button", { name: /config.ts vom .* wiederherstellen/ })).toHaveCount(
    3,
  );

  await page.getByPlaceholder("Datei suchen").fill("readme");
  await expect(page.getByRole("button", { name: "config.ts" })).toBeHidden();
  await expect(
    page.getByRole("button", { name: /README.md vom .* wiederherstellen/ }),
  ).toBeVisible();
  await page.getByPlaceholder("Datei suchen").fill("gibt-es-nicht");
  await expect(page.getByText("Keine Versionen zu dieser Suche.")).toBeVisible();
});

test("a deleted file is found and comes back", async ({ page }) => {
  await openVersions(page);
  await page.getByLabel("Nur gelöschte").check();
  await expect(page.getByRole("button", { name: "README.md" })).toBeHidden();
  // Die Zeile der Datei: ihr Knopf und daneben die Marke.
  const upload = page.getByRole("button", { name: "upload.ts" }).locator("..");
  await expect(upload.getByText("gelöscht")).toBeVisible();

  await page.getByRole("button", { name: /upload.ts vom .* wiederherstellen/ }).click();
  const dialog = page.getByRole("dialog", {
    name: "haul/src/routes/upload.ts auf diese Fassung zurücksetzen?",
  });
  await expect(dialog.getByText(/du kannst also zurück/)).toBeVisible();
  await dialog.getByRole("button", { name: "Wiederherstellen" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("haul/src/routes/upload.ts wiederhergestellt.")).toBeVisible();
  // Die Zeile verschwindet kurz nach dem Dialog; toHaveCount wartet darauf, auch bei mehreren Knöpfen.
  await expect(page.getByRole("button", { name: "upload.ts" })).toHaveCount(0);
});

test("a version is compared with the file now and can be downloaded", async ({ page }) => {
  await openVersions(page);
  await page.getByRole("button", { name: "config.ts" }).click();
  await page
    .getByRole("button", { name: /config.ts vom .* ansehen/ })
    .first()
    .click();
  const dialog = page.getByRole("dialog", { name: /config.ts vom/ });
  await expect(dialog.getByText("+ // Fassung vom")).toBeVisible();
  await expect(dialog.getByText("- // aktuelle Fassung")).toBeVisible();
  const download = dialog.getByRole("link", { name: "Herunterladen" });
  await expect(download).toHaveAttribute("download", "config.ts");

  const [file] = await Promise.all([page.waitForEvent("download"), download.click()]);
  expect(file.suggestedFilename()).toBe("config.ts");

  await dialog.getByRole("button", { name: "Diese Version wiederherstellen" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("haul/src/config.ts wiederhergestellt.")).toBeVisible();
});

test("a whole directory is restored at once", async ({ page }) => {
  await openVersions(page);
  await page.getByLabel("Alles in haul auswählen").check();
  await expect(page.getByLabel("haul/src/config.ts auswählen")).toBeChecked();
  await page.getByLabel("haul/src/config.ts auswählen").uncheck();
  await expect(page.getByLabel("Alles in haul auswählen")).not.toBeChecked();
  await expect(page.getByText("2 Dateien ausgewählt")).toBeVisible();

  await page.getByRole("button", { name: "Neueste Versionen wiederherstellen" }).click();
  const dialog = page.getByRole("dialog", { name: "2 Dateien wiederherstellen?" });
  await expect(dialog.getByText("2 gelöschte Dateien kommen zurück.")).toBeVisible();
  await expect(dialog.getByText(/vorhandene/)).toHaveCount(0);
  await dialog.getByRole("button", { name: "Neueste Versionen wiederherstellen" }).click();
  await expect(page.getByText("2 Dateien wiederhergestellt.")).toBeVisible();
  await expect(page.getByText("gelöscht", { exact: true })).toHaveCount(0);
  await expect(page.getByText(/Dateien ausgewählt/)).toBeHidden();
  // Die Meldung wird angesagt und bekommt den Fokus, da die Leiste weg ist.
  await expect(
    page.getByRole("status").filter({ hasText: "2 Dateien wiederhergestellt." }),
  ).toBeFocused();
});

test("restoring the selection says which files still exist and go back", async ({ page }) => {
  await openVersions(page);
  await page.getByLabel("Alles in haul auswählen").check();
  await page.getByRole("button", { name: "Neueste Versionen wiederherstellen" }).click();
  const dialog = page.getByRole("dialog", { name: "3 Dateien wiederherstellen?" });
  await expect(dialog.getByText("2 gelöschte Dateien kommen zurück.")).toBeVisible();
  await expect(
    dialog.getByText("1 vorhandene Datei geht auf ihre vorige Version zurück."),
  ).toBeVisible();
  await expect(dialog.getByText("haul/src/config.ts")).toBeVisible();
  await dialog.getByRole("button", { name: "Abbrechen" }).click();

  // Ein anderer Filter fängt mit einer leeren Auswahl an: Ausgeblendetes wird nie mitgenommen.
  await page.getByPlaceholder("Datei suchen").fill("readme");
  await expect(page.getByText(/ausgewählt/)).toBeHidden();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`versions with a selection and the preview in ${colorScheme} are accessible`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    await openVersions(page);
    await page.getByLabel("Alles in haul auswählen").check();
    await page.getByRole("button", { name: "config.ts" }).click();
    const axe = async () => (await new AxeBuilder({ page }).analyze()).violations.map((v) => v.id);
    expect(await axe()).toEqual([]);
    await page
      .getByRole("button", { name: /config.ts vom .* ansehen/ })
      .first()
      .click();
    await expect(page.getByRole("dialog")).toBeVisible();
    expect(await axe()).toEqual([]);
  });
}
