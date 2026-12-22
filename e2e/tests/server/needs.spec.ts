import { expect, test } from "@playwright/test";
import { fakeServer } from "./fake-server";

// lib/fs/basicfs_watch.go: the address at the end has no place to break.
const INOTIFY =
  "failed to set up inotify handler. Please increase inotify limits, see https://docs.syncthing.net/users/faq.html#inotify-limits";

test("a folder that is not watched says why, also on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await fakeServer(page, INOTIFY);
  await page.goto("/");
  await page.getByRole("button", { name: /Braucht dich/ }).click();
  await expect(page.getByText(/bemerkt Änderungen erst/)).toBeVisible();
  await expect(page.getByRole("link", { name: "Was hilft?" })).toBeVisible();
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(375);
});
