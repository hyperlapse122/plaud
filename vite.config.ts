import { defineConfig } from "vite-plus";

const generated = [
  "**/dist/**",
  "**/coverage/**",
  "apps/*/android/**/build/**",
  "apps/example-react-native/{android,ios,.expo}/**",
  "**/expo-env.d.ts",
];

export default defineConfig({
  fmt: {
    ignorePatterns: [...generated, "pnpm-lock.yaml"],
  },
  lint: {
    ignorePatterns: generated,
    overrides: [
      {
        // `node:test` awaits its tests by itself.
        files: ["scripts/*.test.mjs"],
        rules: { "typescript/no-floating-promises": "off" },
      },
      {
        // Components take functions out of their props, which need no `this`.
        files: ["apps/**/*.tsx"],
        rules: { "typescript/unbound-method": "off" },
      },
      {
        // These files also run in React Native and in browsers.
        files: ["packages/emulator/src/{client,wire}.ts"],
        rules: {
          "no-restricted-imports": [
            "error",
            {
              patterns: [{ group: ["node:*", "ws"], message: "Not in browsers and React Native." }],
            },
          ],
        },
      },
    ],
    options: {
      typeAware: true,
      typeCheck: true,
    },
  },
  run: {
    cache: false,
  },
});
