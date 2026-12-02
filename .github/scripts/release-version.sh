#!/usr/bin/env bash
set -euo pipefail

version=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "qiwe") | .version')
if [[ "$RELEASE_TAG" != "v$version" && "$RELEASE_TAG" != "macos-v$version" ]]; then
  echo "Release tag must match the Cargo.toml version with a v or macos-v prefix." >&2
  exit 1
fi
echo "RELEASE_VERSION=$version" >> "$GITHUB_ENV"
