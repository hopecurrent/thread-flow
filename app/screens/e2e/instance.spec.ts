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
    await expect(page.locator("#main h2")).toHaveText("The one thing first");
  } finally {
    await second.stop();
  }
});
