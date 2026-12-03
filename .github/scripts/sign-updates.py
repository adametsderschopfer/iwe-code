#!/usr/bin/env python3
"""Sign the shared update manifest without exposing the private key."""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def write_manifest(prefix, basename, version, macos_only):
    assets = []
    platforms = ["macos-arm64", "macos-x64"]
    if not macos_only:
        platforms.extend(["windows-x64", "windows-x86", "linux-x64", "linux-x86"])
    for platform in platforms:
        name = f"{prefix}-{version}-{platform}-update.tar.gz"
        path = Path("dist") / name
        if not 0 < path.stat().st_size <= 512 * 1024 * 1024:
            raise ValueError("Invalid update package size")
        with path.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        assets.append({"name": name, "size": path.stat().st_size, "sha256": digest})
    manifest = Path("dist") / f"{basename}.json"
    manifest.write_text(json.dumps({"application": "qiwe-code", "version": version, "assets": assets}, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"Prepared {len(assets)} update packages for {manifest.name}")
    return manifest


def main():
    match = re.fullmatch(r"(macos-)?v([0-9]+\.[0-9]+\.[0-9]+)", os.environ["RELEASE_TAG"])
    if not match:
        raise ValueError("Update manifests require a tag in the form vMAJOR.MINOR.PATCH or macos-vMAJOR.MINOR.PATCH")
    version = match.group(2)
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory) / "private.pem"
        key.touch(mode=0o600)
        key.write_text(os.environ["IWE_UPDATE_SIGNING_KEY"], encoding="ascii")
        public_der = subprocess.check_output(["openssl", "pkey", "-in", str(key), "-pubout", "-outform", "DER"])
        if public_der[-32:] != Path("assets/update-public-key.bin").read_bytes():
            raise ValueError("Signing key does not match the embedded verification key")
        for prefix, basename in [("qiwe-code", "qiwe-updates"), ("iwe", "updates")]:
            manifest = write_manifest(prefix, basename, version, match.group(1) is not None)
            signature = manifest.with_suffix(".sig")
            subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", str(key), "-in", str(manifest), "-out", str(signature)], check=True)


if __name__ == "__main__":
    main()
