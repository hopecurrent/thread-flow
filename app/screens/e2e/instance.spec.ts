// SPDX-License-Identifier: LicenseRef-Proprietary
// The instance a person actually runs: the hub makes its token, keeps it in
// the data folder, and makes a new one at the next start. The page a person
// opens is the one with the token of the run that is up; a link from an
// earlier run is refused.
import { expect, test } from "@playwright/test";
import { buildScreens, start } from "./instance.ts";

test("a restarted hub makes a new token and refuses the old one", async ({ page }) => {
  buildScreens();
  const first = await start();
  const oldToken = first.token;
  const data = first.data;
  await first.stop();

  const second = await start(data);
  try {
    expect(second.token).not.toBe(oldToken);

    const refused = await fetch(`${second.base}/session`, {
      method: "POST",
      headers: { "x-token": oldToken },
      body: "",
    });
    expect(refused.status).toBe(401);

    await page.goto(`${second.base}/#token=${second.token}`);
    await expect(page.locator("#main h1")).toHaveText("What do you want to do?");
  } finally {
    await second.stop();
  }
});

test("a card made from the first question survives a restart", async ({ page }) => {
  buildScreens();
  const first = await start();
  const data = first.data;
  try {
    await page.goto(`${first.base}/#token=${first.token}`);
    await expect(page.locator("#main h1")).toHaveText("What do you want to do?");
    await page.locator("#what").fill("Write the practice note");
    await page.getByRole("button", { name: "Send" }).click();
    await expect(page.locator("#main h1")).toHaveText("Write the practice note");
  } finally {
    await first.stop();
  }

  const second = await start(data);
  try {
    await page.goto(`${second.base}/#token=${second.token}`);
    await expect(page.locator("#main")).toContainText("Write the practice note");
  } finally {
    await second.stop();
  }
});
