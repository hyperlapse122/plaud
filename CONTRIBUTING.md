# Contributing

## Setup

The repository pins its tools in [mise.toml](mise.toml). Run `mise install`, or install Node.js 26.15.1 and pnpm 12.31.0 yourself.

```sh
pnpm install
pnpm build:packages
```

| Command             | Description                                                                                          |
| ------------------- | ---------------------------------------------------------------------------------------------------- |
| `pnpm build`        | Build the packages and the example apps.                                                             |
| `pnpm check`        | Check formatting, lint rules and types. Build the packages first, because the apps use their output. |
| `pnpm test`         | Run the tests of each package and app.                                                               |
| `pnpm test:scripts` | Test the commit policy and the public content check.                                                 |
| `pnpm format`       | Format the files.                                                                                    |
| `pnpm public-check` | Check the tracked files for content that must not be public.                                         |

## Commits

Use [Conventional Commits](https://www.conventionalcommits.org/) for each commit message and pull request title, for example `fix(protocol): read an empty recording list`. A hook checks the message at each commit, and CI checks it again.

## Content

Contribute only work that you wrote or that you may license. The following material has no place in this repository, in an issue or in a pull request:

- Apps, firmware or other files of the manufacturer, and text or code taken from them.
- Serial numbers, account ids, tokens, keys, recordings and Bluetooth logs of real devices.

`pnpm public-check` finds a part of such content. It runs at each commit, in CI and before a release. The file `scripts/public-check.json` holds its rules. It stores blocked terms as hashes. To add one, put the output of the following command into the list:

```sh
echo 'the term' | node scripts/public-check.mjs --hash
```

To block values of your own device, set `PUBLIC_CHECK_VALUES` in the file `.env.local`, one value on each line. Git ignores that file.

A binary file needs a review. Add its SHA-256 hash to `allowedBinaries`, and name its source in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Releases

All packages share one version. Run `pnpm changeset` in a pull request that changes a package.

1. Run `pnpm changeset version` on a branch, and merge the result to `main`.
2. Wait for CI, and start the **Release** workflow on `main`.

The workflow packs the packages, checks the archives, and publishes each version that GitHub Packages does not have. For a preview, run `pnpm changeset pre enter next` before the first step.
