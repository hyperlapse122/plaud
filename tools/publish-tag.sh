#!/usr/bin/env bash
set -euo pipefail
tag="v$1"
git add Package.swift apple/Sources/{Plaud,PlaudTesting}/Bindings.swift
git config user.name 'github-actions[bot]'
git config user.email '41898282+github-actions[bot]@users.noreply.github.com'
if git rev-parse --verify --quiet "refs/tags/$tag"; then
  test "$(git rev-parse "$tag^")" = "$GITHUB_SHA"
  git diff --cached --exit-code "$tag"
else
  git commit -m "chore(release): bundle Swift bindings for $tag"
  git tag -m "$tag" "$tag"
  git push origin "refs/tags/$tag"
fi

if ! gh release view "$tag" >/dev/null 2>&1; then
  flags=(--prerelease=false)
  if [[ "$tag" == *-* ]]; then flags=(--prerelease); fi
  gh release create "$tag" --verify-tag --draft --title "$tag" --notes-file CHANGELOG.md "${flags[@]}"
fi
for file in target/dist/*FFI.zip; do
  if gh release download "$tag" --pattern "${file##*/}" --output "$RUNNER_TEMP/${file##*/}"; then
    cmp "$file" "$RUNNER_TEMP/${file##*/}"
  else
    gh release upload "$tag" "$file"
  fi
done
python3 tools/publish-android.py
if [[ $(gh release view "$tag" --json isDraft --jq .isDraft) == true ]]; then
  gh release edit "$tag" --draft=false
fi
