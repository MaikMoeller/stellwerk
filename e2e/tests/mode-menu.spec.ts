import { expect, test } from "@playwright/test";

// The menu of a matrix cell is only put on the page once its button is used; with the keyboard and
// for a screen reader it is the same menu as ever.

const CELL = /^Photos auf laptop: /;

for (const key of ["Enter", "Space", "ArrowDown"]) {
  test(`a cell's menu works with the keyboard alone: ${key}`, async ({ page }) => {
    await page.goto("/");
    const cell = page.getByRole("button", { name: CELL });
    await expect(cell).toHaveAttribute("aria-haspopup", "menu");
    await expect(cell).toHaveAttribute("aria-expanded", "false");
    await cell.focus();
    await page.keyboard.press(key);

    const menu = page.getByRole("menu", { name: CELL });
    await expect(menu).toBeVisible();
    // While it is open, the page behind it stays reachable: the menu is not modal.
    await expect(cell).toHaveAttribute("aria-expanded", "true");
    await expect(cell).toHaveAttribute("aria-controls", (await menu.getAttribute("id")) ?? "none");
    await expect(menu).toBeFocused();
    await expect(menu.getByRole("menuitemradio", { name: "Aus" })).toBeChecked();
    await page.keyboard.press("ArrowDown");
    await expect(menu.getByRole("menuitemradio", { name: "Beides" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    // The focus moves a moment after the key; Enter picks what has it.
    await expect(menu.getByRole("menuitemradio", { name: "Senden" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(menu).toBeHidden();
    await expect(page.getByRole("button", { name: /^Photos auf laptop: Senden/ })).toBeFocused();
  });
}

test("Escape closes a cell's menu and goes back to the cell", async ({ page }) => {
  await page.goto("/");
  const cell = page.getByRole("button", { name: CELL });
  await cell.click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
  await expect(cell).toBeFocused();
});

test("a second click closes the menu, and a click on another cell opens that one", async ({
  page,
}) => {
  await page.goto("/");
  const cell = page.getByRole("button", { name: CELL });
  await cell.click();
  await expect(page.getByRole("menu", { name: CELL })).toBeVisible();
  await cell.click();
  await expect(page.getByRole("menu")).toBeHidden();
  await cell.click();
  await page.getByRole("button", { name: /^Music auf laptop: / }).click();
  await expect(page.getByRole("menu", { name: /^Music auf laptop: / })).toBeVisible();
  await expect(page.getByRole("menu")).toHaveCount(1);
});
