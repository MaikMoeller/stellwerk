import type { Page } from "@playwright/test";

/** Opens the menu of the matrix cell named `cell` (such as "Photos auf laptop: Aus") and picks a mode. */
export async function pickMode(page: Page, cell: string, mode: string) {
  await page.getByRole("button", { name: new RegExp(`^${cell}`) }).click();
  await page.getByRole("menuitemradio", { name: mode }).click();
}
