import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parseEnv } from "node:util";
import { pluginReactLynx } from "@lynx-js/react-rsbuild-plugin";
import { defineConfig } from "@lynx-js/rspeedy";

const envFile = fileURLToPath(new URL("../../.env.local", import.meta.url));
const responseKey =
  process.env["PLAUD_RESPONSE_KEY"] ??
  (existsSync(envFile) ? parseEnv(readFileSync(envFile, "utf8"))["PLAUD_RESPONSE_KEY"] : undefined);

export default defineConfig({
  source: {
    entry: "./src/index.tsx",
    define: { __RESPONSE_KEY__: responseKey ? JSON.stringify(responseKey) : "undefined" },
  },
  plugins: [pluginReactLynx({ engineVersion: "4.3" })],
});
