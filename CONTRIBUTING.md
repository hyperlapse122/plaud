# Contributing

Use the Rust and Java versions in [mise.toml](mise.toml) and the platform prerequisites in [the build guide](docs/build.md). Keep source, documentation and tests in English. Localized resources and test inputs may use other languages.

Run these checks at the repository root before committing.

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
python3 -m unittest discover -s scripts
python3 tools/check-sdk.py
python3 tools/coverage.py --baseline
python3 scripts/public-check.py --staged
```

To check commit messages locally, review [.gitconfig](.gitconfig) and run the following commands from the repository root with a Git version that supports named hooks. They copy the named hook into this clone's local configuration. Run them again after the hook changes.

```sh
git config --local hook.plaud-commit-message.command "$(git config --file .gitconfig hook.plaud-commit-message.command)"
git config --local hook.plaud-commit-message.event commit-msg
git hook list commit-msg
```

Follow [Conventional Commits](https://www.conventionalcommits.org/). Check a title with `printf '%s\n' 'fix(protocol): read an empty recording list' | python3 scripts/check-commits.py`. CI checks the PR title, text and commit range. Keep the package version in the root Cargo manifest. Regenerate both languages after changing an exported type. Edit the Rust declarations or generation settings, never the generated output.

Contribute only material you have permission to license. Keep manufacturer software, account data, personal recordings, real device identifiers and Bluetooth captures out of Git, CI, issues and pull requests. See [the firmware guide](docs/firmware.md) for private local inputs. Report security concerns through [SECURITY.md](SECURITY.md).

The [public content check](scripts/public-check.py) accepts extra blocked values in the `PUBLIC_CHECK_VALUES` environment variable, one per line. Use `--hash` with standard input for new blocked terms. Review any binary before adding its hash to [the rules](scripts/public-check.json) and record its origin and license in [the notices](THIRD_PARTY_NOTICES.md). Inspect the files yourself as well. The scanner cannot identify arbitrary opaque bytes.

The manual package workflow builds and checks local outputs on main. It has no publication step. See [verification](docs/verification.md) for the model, native applications and separate hardware checks.
