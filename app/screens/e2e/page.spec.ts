// SPDX-License-Identifier: LicenseRef-Proprietary
// The real page in a real browser, against the real hub: the token in the
// fragment, the session cookie, the stream of views, the nav and the
// screens. The screens' tests draw into happy-dom and cannot see this
// layer; this is the one that says whether the page opens at all.
import { expect, test } from "@playwright/test";
import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

const TOKEN = "an-e2e-page-token-0123456789abcdef";
const ROOT = join(import.meta.dirname, "../../..");
const HUB = join(process.env.CARGO_TARGET_DIR ?? join(ROOT, "target"), "debug/thread-flow-hub");
const SCREENS = join(import.meta.dirname, "../dist");

/** A port nothing is listening on. */
function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      server.close(() => resolve(port));
    });
  });
}

/** Waits until the hub answers the session with a made session. */
async function listening(base: string): Promise<void> {
  const until = Date.now() + 20_000;
  for (;;) {
    try {
      const answer = await fetch(`${base}/session`, {
        method: "POST",
        headers: { "x-token": TOKEN },
        body: "",
      });
      if (answer.status === 204) return;
    } catch {
      // The hub is not up yet.
    }
    if (Date.now() > until) throw new Error("the hub never answered");
    await new Promise((done) => setTimeout(done, 100));
  }
}

let hub: ChildProcess;
let base: string;

test.beforeAll(async () => {
  const scratch = mkdtempSync(join(tmpdir(), "thread-flow-page-"));
  const port = await freePort();
  base = `http://127.0.0.1:${port}`;
  hub = spawn(
    HUB,
    [
      "--data",
      join(scratch, "data"),
      "--folder",
      join(scratch, "work"),
      "--port",
      String(port),
      "--screens",
      SCREENS,
      "--log",
      "info",
    ],
    { env: { ...process.env, THREAD_FLOW_TOKEN: TOKEN }, stdio: "ignore" },
  );
  await listening(base);
});

test.afterAll(() => {
  hub.kill("SIGKILL");
});

test("the page opens on the home screen, with its nav and no alert", async ({ page }) => {
  await page.goto(`${base}/#token=${TOKEN}`);
  await expect(page.locator("#nav")).toContainText("Inbox");
  await expect(page.locator("#main h2")).toHaveText("The one thing first");
  await expect(page.locator("#main")).toContainText("Nothing wants you now.");
  await expect(page.locator("#alert")).toHaveText("");
});

test("Settings shows the built-in providers and templates", async ({ page }) => {
  await page.goto(`${base}/#token=${TOKEN}`);
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Providers" })).toBeVisible();
  await expect(page.locator("#provider-openrouter")).toContainText("Openrouter");
  await expect(page.getByRole("heading", { name: "Character templates" })).toBeVisible();
});

test("the Inbox says when no mailbox is connected", async ({ page }) => {
  await page.goto(`${base}/#token=${TOKEN}`);
  await page.getByRole("link", { name: "Inbox" }).click();
  await expect(page.getByText("No mailbox is connected. Add one in Settings.")).toBeVisible();
});

test("a page that has not shown the token is locked out", async ({ page }) => {
  await page.goto(`${base}/`);
  await expect(page.locator("#alert")).toContainText("This page was not opened by Thread Flow");
});
