import { expect, test } from "@playwright/test";

// Our own select (web/src/components/ui/select.tsx): a list in the app's look instead of the
// system's, with the keyboard, inside dialogs and in the dark theme.

test("the select works with the keyboard and marks the chosen entry", async ({ page }) => {
  await page.goto("/tokens");
  const scope = page.getByRole("combobox", { name: "Umfang" });
  await expect(scope).toHaveText("Verwalten");
  await scope.focus();
  await page.keyboard.press("Enter");
  const list = page.getByRole("listbox");
  await expect(list).toBeVisible();
  const chosen = page.getByRole("option", { name: "Verwalten" });
  await expect(chosen).toHaveAttribute("aria-selected", "true");
  // Radix moves the focus into the list and onto the chosen entry over a few frames after it
  // opens; under load a key can land before that and the focus be set back. So each step waits
  // for the focus it leads to.
  await expect(chosen).toBeFocused();
  await expect(async () => {
    if (await chosen.evaluate((el) => el === document.activeElement))
      await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("option", { name: "Lesen" })).toBeFocused({ timeout: 500 });
  }).toPass();
  await page.keyboard.press("Enter");
  await expect(list).toBeHidden();
  await expect(scope).toHaveText("Lesen");
  await expect(scope).toBeFocused();
  await expect(page.getByText("Ändert nichts.", { exact: false })).toBeVisible();

  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(list).toBeHidden();
  await expect(scope).toHaveText("Lesen");
});

test("the list opens above a dialog, below its field", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Neuer Ordner" }).click();
  const device = page.getByRole("dialog").getByRole("combobox", { name: "Gerät" });
  // Before opening: the open list hides the rest of the page from assistive technology.
  const field = await device.boundingBox();
  await device.click();
  const list = page.getByRole("listbox");
  const box = await list.boundingBox();
  expect(box?.y).toBeGreaterThanOrEqual((field?.y ?? 0) + (field?.height ?? 0));
  // "Server only" is a choice of its own, stored as the empty value.
  await page.getByRole("option", { name: "Erst nur auf dem Server" }).click();
  await expect(page.getByRole("combobox", { name: "Gerät" })).toHaveText("Erst nur auf dem Server");
  await expect(page.getByRole("textbox", { name: /^Ordner auf/ })).toHaveCount(0);
});

test("the open list follows the dark theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/tokens");
  await page.getByRole("combobox", { name: "Umfang" }).click();
  const background = await page
    .getByRole("listbox")
    .evaluate((el) => getComputedStyle(el).backgroundColor);
  // --surface of @firsttris/design in the dark theme (`background` in styles.css): #15181b
  expect(background).toBe("rgb(21, 24, 27)");
});
