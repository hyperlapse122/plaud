/** @type {import('jest').Config} */
module.exports = {
  preset: "jest-expo",
  testMatch: ["<rootDir>/test/**/*.test.ts?(x)"],
  moduleNameMapper: { "^@/(.*)$": "<rootDir>/src/$1" },
  // These packages ship ES modules only. The first part skips the folder in which pnpm keeps each package.
  transformIgnorePatterns: [
    "node_modules/(?!\\.pnpm/|((jest-)?react-native|@react-native(-community)?|@noble|standard-navigation|expo|@expo|expo-.*|@expo-.*)(/|$))",
  ],
};
