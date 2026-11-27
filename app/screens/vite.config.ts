// SPDX-License-Identifier: LicenseRef-Proprietary
// Vite serves the screens while developing and builds them into dist/. The
// base is relative, so the built page works from the core's own origin and
// from the Tauri window alike.
import { defineConfig } from "vite";
import { configDefaults } from "vitest/config";

export default defineConfig({
  base: "./",
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2023", outDir: "dist", emptyOutDir: true },
  // The browser's own spec runs under Playwright, not vitest.
  test: { exclude: [...configDefaults.exclude, "e2e/**"] },
});
