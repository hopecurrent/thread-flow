// SPDX-License-Identifier: LicenseRef-Proprietary
// ESLint over the TypeScript (the spec, C-google-style: Google's TypeScript
// guide, checked by eslint with the recommended rules). The type-aware rules
// read each workspace's tsconfig.
import js from "@eslint/js";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["**/node_modules/", "**/dist/", "src-tauri/", "generated/"] },
  js.configs.recommended,
  ...tseslint.configs.recommendedTypeChecked,
  {
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  {
    files: ["screens/test/**/*.ts", "screens/e2e/**/*.ts"],
    languageOptions: { globals: globals.node },
  },
  {
    files: ["screens/src/**/*.ts"],
    languageOptions: { globals: globals.browser },
  },
  {
    files: ["**/*.ts"],
    rules: {
      // Google's guide: no `any` reaching across a boundary; the rest of the
      // recommended set stands as it is.
      "@typescript-eslint/consistent-type-imports": "error",
      // node:test's `test` schedules the case; its promise is the runner's.
      "@typescript-eslint/no-floating-promises": [
        "error",
        {
          allowForKnownSafeCalls: [
            { from: "package", name: ["test", "describe"], package: "node:test" },
          ],
        },
      ],
    },
  },
  {
    files: ["*.js", "playwright.config.ts", "screens/vite.config.ts"],
    ...tseslint.configs.disableTypeChecked,
  },
);
