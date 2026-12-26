import { expect, test } from "@playwright/test";
import { pickMode } from "./pick-mode";

test("mode and path are set per device", async ({ page }) => {
  await page.goto("/folders");
  await page.getByRole("link", { name: /Photos/ }).click();
  await expect(page.getByRole("heading", { name: "Photos" })).toBeVisible();

  const save = page.getByRole("button", { name: "Speichern" });
  await expect(save).toBeDisabled();
  await page.getByRole("combobox", { name: "Modus für laptop" }).click();
  await page.getByRole("option", { name: "Nur empfangen" }).click();
  await page.getByLabel("Pfad auf laptop").fill("D:\\Pictures");
  await save.click();
  // Disabled also while pending; the stored path after leaving and coming back proves the save.
  await page.getByRole("link", { name: "Ordner", exact: true }).click();
  await page.getByRole("link", { name: /Photos/ }).click();
  await expect(page.getByLabel("Pfad auf laptop")).toHaveValue("D:\\Pictures");

  await page.getByRole("link", { name: "Übersicht" }).click();
  await expect(page.getByRole("button", { name: /^Photos auf laptop: Empfangen/ })).toBeVisible();
});

test("a folder can be renamed and removed, and its copy on the server deleted later", async ({
  page,
}) => {
  page.on("dialog", (dialog) => dialog.accept());
  await page.goto("/folders");
  await page.getByRole("link", { name: /Music/ }).click();
  await page.getByRole("tab", { name: "Einstellungen" }).click();
  await page.getByLabel("Name des Ordners").fill("Hörbücher");
  await page.getByRole("button", { name: "Umbenennen" }).click();
  await expect(page.getByRole("heading", { name: "Hörbücher" })).toBeVisible();

  await page.getByRole("button", { name: "Entfernen …" }).click();
  const remove = page.getByRole("dialog", { name: "„Hörbücher“ entfernen?" });
  await expect(remove.getByRole("checkbox")).not.toBeChecked();
  await remove.getByRole("button", { name: "Ordner entfernen" }).click();
  await expect(page).toHaveURL(/\/folders$/);
  await expect(page.getByRole("link", { name: /Hörbücher/ })).toHaveCount(0);

  // Kept by default, the copy on the server is listed as a leftover until deleted.
  const leftovers = page.getByRole("region", { name: "Reste auf dem Server" });
  const kept = leftovers.getByRole("listitem").filter({ hasNotText: "games-7k2m9" });
  await expect(kept).toHaveCount(1);
  await kept.getByRole("button", { name: /löschen$/ }).click();
  await expect(kept).toHaveCount(0);
});

test("ignore patterns are kept per folder", async ({ page }) => {
  await page.goto("/folders");
  await page.getByRole("link", { name: /Projects/ }).click();
  await page.getByRole("tab", { name: "Einstellungen" }).click();
  const patterns = page.getByLabel("Ein Muster pro Zeile");
  await expect(patterns).toHaveValue(/node_modules\//);
  const save = page.getByRole("button", { name: "Muster speichern" });
  await expect(save).toBeDisabled();
  await patterns.fill("node_modules/\n.cache/");
  await save.click();
  await expect(save).toBeDisabled();
  // The demo API lives in the page, so navigate inside the app instead of reloading.
  await page.getByRole("link", { name: "Ordner", exact: true }).click();
  await page.getByRole("link", { name: /Projects/ }).click();
  await page.getByRole("tab", { name: "Einstellungen" }).click();
  await expect(page.getByLabel("Ein Muster pro Zeile")).toHaveValue("node_modules/\n.cache/");
});

test("a folder that no longer exists says so", async ({ page }) => {
  await page.goto("/folders/gibt-es-nicht");
  await expect(page.getByText("Diesen Ordner gibt es nicht mehr.")).toBeVisible();
  await page.getByRole("link", { name: "Zu den Ordnern" }).click();
  await expect(page.getByRole("heading", { name: "Ordner" })).toBeVisible();
});

test("a new folder starts from a folder picked on a device", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  await expect(page.getByRole("combobox", { name: "Gerät" })).toHaveText("workbench");

  await page.getByRole("button", { name: "Ordner auf workbench auswählen" }).click();
  const picker = page.getByRole("dialog", { name: "Ordner auf workbench" });
  // Not in Pictures or Projects, which are folders of their own there: the server refuses that.
  await picker.getByRole("button", { name: "Pictures" }).click();
  await picker.getByRole("button", { name: "Eine Ebene höher" }).click();
  await picker.getByRole("button", { name: "Downloads" }).click();
  await expect(picker.getByLabel("Pfad", { exact: true })).toHaveValue("/home/demo/Downloads");
  await picker.getByRole("button", { name: "Diesen Ordner wählen" }).click();
  await expect(picker).toBeHidden();

  await expect(page.getByRole("textbox", { name: "Ordner auf workbench" })).toHaveValue(
    "/home/demo/Downloads",
  );
  await expect(page.getByLabel("Name")).toHaveValue("Downloads");
  await page.getByRole("button", { name: "Anlegen" }).click();

  await page.getByRole("link", { name: "Downloads" }).click();
  await expect(page.getByRole("combobox", { name: "Modus für workbench" })).toHaveText(
    "Senden & empfangen",
  );
  await expect(page.getByLabel("Pfad auf workbench")).toHaveValue("/home/demo/Downloads");
});

test("the picker walks a Windows device's drives and is off for offline devices", async ({
  page,
}) => {
  await page.goto("/folders/documents");
  await expect(
    page.getByRole("button", { name: "office-pc ist offline – Pfad von Hand eintragen" }),
  ).toBeDisabled();
  await page.goto("/folders");
  await page.getByRole("link", { name: /Photos/ }).click();
  // Not on the laptop yet: no path and no picker until the folder is.
  await expect(page.getByRole("combobox", { name: "Modus für laptop" })).toHaveText("Aus");
  await expect(page.getByRole("button", { name: "Ordner auf laptop auswählen" })).toHaveCount(0);
  await page.getByRole("combobox", { name: "Modus für laptop" }).click();
  await page.getByRole("option", { name: "Senden & empfangen" }).click();

  await page.getByRole("button", { name: "Ordner auf laptop auswählen" }).click();
  const picker = page.getByRole("dialog", { name: "Ordner auf laptop" });
  await picker.getByRole("button", { name: "Persönlicher Ordner" }).click();
  await expect(picker.getByLabel("Pfad", { exact: true })).toHaveValue("C:\\Users\\demo");
  await picker.getByRole("button", { name: "Eine Ebene höher" }).click();
  await expect(picker.getByLabel("Pfad", { exact: true })).toHaveValue("C:\\Users");
  await picker.getByRole("button", { name: "D:\\" }).click();
  await expect(picker.getByText("Keine Unterordner.")).toBeVisible();
  await picker.getByLabel("Pfad", { exact: true }).fill("C:\\Users\\demo\\Pictures");
  await picker.getByLabel("Pfad", { exact: true }).press("Enter");
  await picker.getByRole("button", { name: "Phone" }).click();
  await picker.getByRole("button", { name: "Diesen Ordner wählen" }).click();

  await expect(page.getByLabel("Pfad auf laptop")).toHaveValue("C:\\Users\\demo\\Pictures\\Phone");
  await page.getByRole("button", { name: "Speichern" }).click();
  await page.getByRole("link", { name: "Ordner", exact: true }).click();
  await page.getByRole("link", { name: /Photos/ }).click();
  await expect(page.getByLabel("Pfad auf laptop")).toHaveValue("C:\\Users\\demo\\Pictures\\Phone");
});

// The tab row draws its base line as a shadow in a token of @firsttris/design; a name the
// package does not define would drop the line without an error.
test("the folder's tab row keeps its base line", async ({ page }) => {
  await page.goto("/folders/projects");
  const tabs = page.getByRole("tablist");
  await expect(tabs).toBeVisible();
  const shadow = await tabs.evaluate((el) => getComputedStyle(el).boxShadow);
  expect(shadow).not.toBe("none");
});

test("unsaved rows outlive leaving the page and follow what is saved elsewhere", async ({
  page,
}) => {
  await page.goto("/folders");
  await page.getByRole("link", { name: /Projects/ }).click();
  const path = page.getByLabel("Pfad auf laptop");
  await expect(path).not.toHaveValue("");
  const before = await path.inputValue();
  await path.fill("D:\\Code");

  // The matrix changes the mode meanwhile: only the path is still unsaved.
  await page.getByRole("link", { name: "Übersicht" }).click();
  await pickMode(page, "Projects auf laptop: Beides", "Senden");
  await page.getByRole("button", { name: "Anwenden" }).click();
  await expect(page.getByText("Gespeichert, wird an die Geräte übertragen.")).toBeVisible();
  await page.getByRole("link", { name: "Projects", exact: true }).click();
  await expect(path).toHaveValue("D:\\Code");
  await expect(page.getByRole("combobox", { name: "Modus für laptop" })).toHaveText(/Nur senden/);

  await page.getByRole("button", { name: "Verwerfen" }).click();
  await expect(path).toHaveValue(before);
  await expect(page.getByRole("button", { name: "Speichern" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Verwerfen" })).toHaveCount(0);
});

test("saved rows show what the server made of them", async ({ page }) => {
  await page.goto("/folders");
  await page.getByRole("link", { name: /Projects/ }).click();
  const path = page.getByLabel("Pfad auf laptop");
  await expect(path).not.toHaveValue("");
  const before = await path.inputValue();
  // Without a path the share keeps the one it has.
  await path.fill("");
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(path).toHaveValue(before);
  await expect(page.getByRole("button", { name: "Verwerfen" })).toHaveCount(0);
});

test("the tabs are switched with the arrow keys and name their panel", async ({ page }) => {
  await page.goto("/folders/projects");
  await page.getByRole("tab", { name: "Geräte" }).focus();
  await page.keyboard.press("ArrowRight");
  const versions = page.getByRole("tab", { name: "Versionen" });
  await expect(versions).toBeFocused();
  await expect(versions).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tabpanel", { name: "Versionen" })).toBeVisible();
  await expect(page).toHaveURL(/tab=versions/);
  await page.keyboard.press("End");
  await expect(page.getByRole("tabpanel", { name: "Einstellungen" })).toBeVisible();
});

test("a new folder starts with the chosen templates, and the settings offer the others", async ({
  page,
}) => {
  await page.goto("/folders");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  const dialog = page.getByRole("dialog", { name: "Neuer Ordner" });
  await dialog.getByLabel("Name").fill("Hades");
  await dialog.getByRole("checkbox", { name: "Spiel (Proton)" }).check();
  await dialog.getByRole("button", { name: "Anlegen" }).click();
  await expect(dialog).toBeHidden();

  await page.getByRole("link", { name: /Hades/ }).click();
  await page.getByRole("tab", { name: "Einstellungen" }).click();
  const patterns = page.getByLabel(/^Ein Muster pro Zeile/);
  await expect(patterns).toHaveValue("prefix\npfx");
  const templates = page.getByRole("region", { name: "Vorlagen" });
  await expect(templates.getByRole("listitem", { name: "Spiel (Proton)" })).toContainText(
    "Übernommen",
  );
  await templates.getByRole("button", { name: "Vorlage „Entwicklung“ übernehmen" }).click();
  await expect(patterns).toHaveValue(/^prefix\npfx\nnode_modules\n/);
  await page.getByRole("button", { name: "Muster speichern" }).click();
  await expect(page.getByRole("button", { name: "Muster speichern" })).toBeDisabled();
});
