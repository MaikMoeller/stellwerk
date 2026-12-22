import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// Every page of the app, checked by axe. `checks pages` (checks.json) compares this list with the
// router's route tree, so a new page cannot be left out.
const PAGES = [
  "/",
  "/folders",
  "/folders/projects",
  "/folders/paw/devices/steamdeck",
  "/devices",
  "/devices/steamdeck",
  "/conflicts",
  "/tokens",
  "/login",
];

async function violations(page: Page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  return violations.map(({ id, nodes }) => ({
    id,
    targets: nodes.map((node) => node.target.join(" ")),
  }));
}

for (const path of PAGES) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`${path} in ${colorScheme} has no accessibility violations`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.goto(path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      expect(await violations(page)).toEqual([]);
    });
  }
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`the unfolded "Needs you" in ${colorScheme} has no accessibility violations`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/");
    await page.getByRole("button", { name: /^Braucht dich/ }).click();
    await expect(page.getByRole("link", { name: "Lösen" })).toBeVisible();
    expect(await violations(page)).toEqual([]);
  });
}
