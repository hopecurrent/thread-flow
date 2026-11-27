// SPDX-License-Identifier: LicenseRef-Proprietary
// The real page in a real browser, against the real hub: the token the hub
// wrote, the session cookie, the stream of views, the nav, and the screens.
// The screens' tests draw into happy-dom and cannot see this layer; this is
// the one that says whether the page opens at all.
import { expect, test, type Page } from "@playwright/test";
import { buildScreens, start, type Instance } from "./instance.ts";

let app: Instance;

test.beforeAll(async () => {
  buildScreens();
  app = await start();
});

test.afterAll(async () => {
  await app.stop();
});

/** The page opened with the token the hub wrote, as a person would open it. */
async function open(page: Page): Promise<void> {
  await page.goto(`${app.base}/#token=${app.token}`);
}

test("the page opens on the home screen, with its nav and no alert", async ({ page }) => {
  await open(page);
  await expect(page.locator("#nav")).toContainText("Inbox");
  await expect(page.locator("#main h2")).toHaveText("The one thing first");
  await expect(page.locator("#main")).toContainText("Nothing wants you now.");
  await expect(page.locator("#alert")).toHaveText("");
});

test("Settings shows the built-in providers and templates", async ({ page }) => {
  await open(page);
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Providers" })).toBeVisible();
  await expect(page.locator("#provider-openrouter")).toContainText("Openrouter");
  await expect(page.getByRole("heading", { name: "Character templates" })).toBeVisible();
});

test("the Inbox says when no mailbox is connected", async ({ page }) => {
  await open(page);
  await page.getByRole("link", { name: "Inbox" }).click();
  await expect(page.getByText("No mailbox is connected. Add one in Settings.")).toBeVisible();
});

test("a page that has not shown the token is locked out", async ({ page }) => {
  await page.goto(`${app.base}/`);
  await expect(page.locator("#alert")).toContainText("This page was not opened by Thread Flow");
});
