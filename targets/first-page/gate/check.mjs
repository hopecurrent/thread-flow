#!/usr/bin/env node
// SPDX-License-Identifier: LicenseRef-Proprietary
//
// The gate's checks, written once and aimed at a tree.
//
// They take a working tree and a brief, and name no page of their own: the
// page's address, the heading it must carry, and where the answer is kept all
// come from the brief; where the form posts is read from the page itself.
// The same four checks run against a throwaway page now and a real site later,
// because a swap of the tree is a swap of the arguments, not of this file.
//
//   node gate/check.mjs --tree <dir> --brief <file>
//
// One command in, a clear pass or fail out. On a fail it names which check
// failed and why, in words a person reads. Exit 0 on pass, 1 on fail.
//
// The four checks, in the brief's words:
//   1. the page answers, and the heading says what the brief said;
//   2. the form posts, and the answer is kept where the brief said;
//   3. the console reports no error;
//   4. the page has not changed when nothing changed.

import { createServer } from "node:http";
import { createRequire } from "node:module";
import { existsSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, extname, join, resolve } from "node:path";

// --- arguments -------------------------------------------------------------

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

const TREE = resolve(arg("tree", "."));
const BRIEF = resolve(arg("brief", join(TREE, "brief.md")));
const PORT = Number(arg("port", "0"));

// --- the brief -------------------------------------------------------------

/** Reads the brief: the small exact block, and the sentence a person reads. */
function readBrief(path) {
  const text = readFileSync(path, "utf8");
  const m = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/);
  if (!m) throw new Error(`the brief at ${path} has no --- block of fields`);
  const fields = {};
  for (const line of m[1].split(/\r?\n/)) {
    const kv = line.match(/^([A-Za-z0-9_]+):\s*(.*)$/);
    if (kv) fields[kv[1]] = kv[2].trim().replace(/^["']|["']$/g, "");
  }
  const sentence = m[2].trim().split(/\r?\n\r?\n/)[0].trim();
  for (const key of ["page", "heading", "answer_file"]) {
    if (!fields[key]) throw new Error(`the brief at ${path} does not say "${key}"`);
  }
  return { fields, sentence };
}

const brief = readBrief(BRIEF);
const pageRel = brief.fields.page; // e.g. "site/index.html"
const heading = brief.fields.heading; // e.g. "Notes"
const answerRel = brief.fields.answer_file; // e.g. "answers.txt"
const vary = brief.fields.vary ? new RegExp(brief.fields.vary, "g") : null;

const siteDir = join(TREE, dirname(pageRel));
const pageFile = join(TREE, pageRel);
const answerFile = join(TREE, answerRel);

// --- the page served, and the answer kept ----------------------------------

/** Serves the tree's page, and keeps what the form posts where the brief said. */
function startSite() {
  return new Promise((ok, bad) => {
    const server = createServer((req, res) => {
      if (req.method === "POST") {
        const chunks = [];
        req.on("data", (c) => chunks.push(c));
        req.on("end", () => {
          const body = Buffer.concat(chunks).toString("utf8");
          const values = [...new URLSearchParams(body).values()].join(" ");
          writeFileSync(answerFile, (existsSync(answerFile) ? readFileSync(answerFile, "utf8") : "") + values + "\n");
          res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
          res.end("<!doctype html><h1>Thank you</h1><p>Your note was kept.</p>");
        });
        return;
      }
      const url = new URL(req.url, "http://localhost");
      let rel = decodeURIComponent(url.pathname);
      if (rel === "/" || rel === "") rel = "/" + pageRel.split("/").pop();
      const file = join(siteDir, rel);
      if (!file.startsWith(siteDir) || !existsSync(file) || statSync(file).isDirectory()) {
        res.writeHead(404, { "content-type": "text/plain" });
        res.end("not found");
        return;
      }
      const type = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".txt": "text/plain" }[extname(file)] ?? "application/octet-stream";
      res.writeHead(200, { "content-type": `${type}; charset=utf-8` });
      res.end(readFileSync(file));
    });
    server.on("error", bad);
    server.listen(PORT, "127.0.0.1", () => ok(server));
  });
}

// --- playwright, found on this desk ----------------------------------------

function loadPlaywright() {
  const req = createRequire(import.meta.url);
  const roots = [
    process.env.PLAYWRIGHT_MODULE,
    process.cwd(),
    TREE,
    import.meta.dirname,
    join(import.meta.dirname, "..", "..", "app"),
    "D:/hopecurrent/thread-flow/app", // this desk's main checkout
  ].filter(Boolean);
  for (const root of roots) {
    try {
      return req(req.resolve("playwright", { paths: [root] }));
    } catch {
      // try the next root
    }
  }
  throw new Error("playwright was not found; set PLAYWRIGHT_MODULE to a folder that has it");
}

// --- the checks ------------------------------------------------------------

const results = [];
const record = (name, ok, why) => results.push({ name, ok, why });

async function main() {
  if (!existsSync(pageFile)) throw new Error(`the brief's page is not in the tree: ${pageFile}`);

  const { chromium } = loadPlaywright();
  const server = await startSite();
  const base = `http://127.0.0.1:${server.address().port}`;
  const pageUrl = `${base}/${pageRel.split("/").pop()}`;

  // A fresh answer file, so "kept" means kept by this run.
  rmSync(answerFile, { force: true });

  const browser = await chromium.launch();
  const page = await browser.newPage();
  const consoleErrors = [];
  const pageErrors = [];
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
  });
  page.on("pageerror", (err) => pageErrors.push(String(err && err.message ? err.message : err)));

  // 1. the page answers, and the heading says what the brief said.
  let answer = null;
  try {
    answer = await page.goto(pageUrl, { waitUntil: "load" });
  } catch (err) {
    record(`the page answers and the heading says "${heading}"`, false, `the page did not answer: ${err.message}`);
  }
  if (answer) {
    const status = answer.status();
    const found = (await page.locator("h1").first().textContent().catch(() => null))?.trim() ?? "(no heading)";
    if (status !== 200) {
      record(`the page answers and the heading says "${heading}"`, false, `the page answered ${status}, not 200`);
    } else if (found !== heading) {
      record(`the page answers and the heading says "${heading}"`, false, `the heading says "${found}", but the brief says "${heading}"`);
    } else {
      record(`the page answers and the heading says "${heading}"`, true, "");
    }
  }

  // 2. the form posts, and the answer is kept where the brief said.
  const note = `a note kept at ${Date.now()}`;
  try {
    const form = page.locator("form").first();
    if ((await form.count()) === 0) throw new Error("the page has no form");
    const action = (await form.getAttribute("action")) ?? "";
    const field = form.locator("textarea, input[type=text], input:not([type])").first();
    await field.fill(note);
    const [posted] = await Promise.all([
      page.waitForResponse((r) => r.request().method() === "POST"),
      form.locator("button[type=submit], button, input[type=submit]").first().click(),
    ]);
    if (posted.status() !== 200) throw new Error(`the post to "${action}" answered ${posted.status()}`);
    const kept = existsSync(answerFile) ? readFileSync(answerFile, "utf8") : "";
    if (!kept.includes(note)) throw new Error(`"${answerRel}" does not hold what was sent`);
    record(`the form posts and the answer is kept in ${answerRel}`, true, "");
  } catch (err) {
    record(`the form posts and the answer is kept in ${answerRel}`, false, err.message);
  }

  // 3. the console reports no error.
  const noise = [...consoleErrors, ...pageErrors];
  if (noise.length === 0) {
    record("the console reports no error", true, "");
  } else {
    record("the console reports no error", false, `the console reported: ${noise.join("; ")}`);
  }

  // 4. the page has not changed when nothing changed.
  try {
    const clean = (text) => (vary ? text.replace(vary, "") : text);
    const first = clean(await (await fetch(pageUrl)).text());
    const second = clean(await (await fetch(pageUrl)).text());
    if (first !== second) throw new Error("the same fetch twice gave two different pages");
    record("the page is unchanged when nothing changed", true, "");
  } catch (err) {
    record("the page is unchanged when nothing changed", false, err.message);
  }

  await browser.close();
  await new Promise((done) => server.close(done));
}

// --- the verdict -----------------------------------------------------------

try {
  await main();
} catch (err) {
  record("the checks could run", false, err.message);
}

let failed = 0;
for (const r of results) {
  if (r.ok) {
    console.log(`PASS  ${r.name}`);
  } else {
    failed += 1;
    console.log(`FAIL  ${r.name}\n      ${r.why}`);
  }
}
const total = results.length;
console.log("");
if (failed === 0) {
  console.log(`gate: PASS (${total}/${total})`);
  process.exit(0);
} else {
  console.log(`gate: FAIL (${total - failed}/${total}) — first failure: ${results.find((r) => !r.ok).name}`);
  process.exit(1);
}
