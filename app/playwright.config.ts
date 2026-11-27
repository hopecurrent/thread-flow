// SPDX-License-Identifier: LicenseRef-Proprietary
// A browser's own page, against a hub this test starts: the one layer the
// screens' tests cannot reach. Run with `npm run e2e`.
import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./screens/e2e",
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  use: { headless: true },
});
