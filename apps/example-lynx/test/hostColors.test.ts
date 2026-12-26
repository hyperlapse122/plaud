import { readFileSync } from "node:fs";
import { expect, test } from "vite-plus/test";
import { palettes } from "../src/ui/colors";

const read = (path: string): string => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test.each([
  ["light", "values"],
  ["dark", "values-night"],
] as const)("the Android host uses the %s colors of the page", (look, folder) => {
  const theme = read(`android/app/src/main/res/${folder}/theme.xml`);
  const { background, accent, danger } = palettes[look];
  const colors = [...theme.matchAll(/<color name="(\w+)">(#\w+)</g)].map(([, name, value]) => [
    name,
    value,
  ]);
  expect(Object.fromEntries(colors)).toEqual({ background, accent, danger });
});

test("the iOS host uses the backgrounds of the page", () => {
  const code = read("ios/PageController.m");
  const colors = [...code.matchAll(/Red:0x(\w\w).*green:0x(\w\w).*blue:0x(\w\w)/g)];
  expect(colors.map(([, ...parts]) => `#${parts.join("")}`)).toEqual([
    palettes.dark.background,
    palettes.light.background,
  ]);
});
