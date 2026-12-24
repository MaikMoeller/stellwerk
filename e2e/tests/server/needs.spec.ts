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

test("the limit of inotify is not taken for a full disk", async ({ page }) => {
  await fakeServer(page, "adding watch: no space left on device");
  await page.goto("/");
  await page.getByRole("button", { name: /Braucht dich/ }).click();
  await expect(page.getByText(/no space left on device/)).toBeVisible();
  await expect(page.getByText(/Mach dort Platz/)).toBeHidden();
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 375, height: 812 }, isMobile: true, hasTouch: true });

  test("the way back to deleted files is a finger high", async ({ page }) => {
    await fakeServer(page);
    const event = { id: 1, at: 1, deviceId: "laptop", folderId: "photos", kind: "deletions" };
    await page.route("**/api/events**", (route) =>
      route.fulfill({ json: [{ ...event, text: "40", token: null }] }),
    );
    await page.goto("/");
    const link = page.getByRole("link", { name: "Wiederherstellen" });
    await expect(link).toBeVisible();
    expect((await link.boundingBox())?.height).toBeGreaterThanOrEqual(44);
  });
});
