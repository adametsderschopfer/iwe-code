#!/usr/bin/env bash
# Seal both executables before signing the application bundle containing them.
set -euo pipefail

bundle=${1:?Supply the staged application bundle}
executables="$bundle/Contents/MacOS"
flags=(--force --sign -)
if [[ "${IWE_MACOS_SIGNING_ENABLED:-}" == true ]]; then
  flags=(--force --options runtime --timestamp --sign "${IWE_MACOS_SIGNING_IDENTITY:?}")
fi

codesign "${flags[@]}" "$executables/iwe"
if [[ "${IWE_MACOS_SIGNING_ENABLED:-}" == true ]]; then
  flags+=(--entitlements packaging/macos/entitlements.plist)
fi
codesign "${flags[@]}" "$executables/qiwe"
codesign "${flags[@]}" "$bundle"
codesign --verify --strict "$executables/iwe"
codesign --verify --deep --strict "$bundle"
