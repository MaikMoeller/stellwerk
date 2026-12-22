import { expect, test } from "@playwright/test";
import { fakeServer } from "./fake-server";

// Not in the demo: a device pairs there after two seconds.
test("the systems to pair can be walked through with the arrow keys", async ({ page }) => {
  await fakeServer(page);
  await page.goto("/devices");
  await page.getByRole("button", { name: "Gerät koppeln" }).first().click();
  await page.getByRole("tab", { name: "Linux" }).focus();
  for (const name of ["Windows", "macOS", /Android/, "Linux"]) {
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name })).toBeFocused();
    await expect(page.getByRole("tab", { name })).toHaveAttribute("aria-selected", "true");
  }
});
