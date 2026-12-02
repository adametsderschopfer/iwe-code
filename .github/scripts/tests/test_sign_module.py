"""Verify that release signing requires the current package key."""

import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "sign-module.py"
SPEC = importlib.util.spec_from_file_location("sign_module", SCRIPT)
SIGN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SIGN)


class SigningKeyTests(unittest.TestCase):
    def test_signing_accepts_only_the_current_key(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = root / ".github/scripts/sign-module.py"
            fixture.parent.mkdir(parents=True)
            assets = root / "assets"
            assets.mkdir()
            message = root / "manifest.json"
            message.write_bytes(b'{"id":"sample"}')
            for label, filename in (("current", "module-release-public-key.bin"),
                                    ("legacy", "module-public-key.bin")):
                private = root / f"{label}.pem"
                subprocess.run(["openssl", "genpkey", "-algorithm", "ED25519", "-out", private], check=True)
                public = subprocess.check_output(["openssl", "pkey", "-in", private, "-pubout", "-outform", "DER"])
                (assets / filename).write_bytes(public[-32:])

            with patch.object(SIGN, "__file__", str(fixture)):
                signature = SIGN.sign_manifest(root / "current.pem", message.read_bytes())
                with self.assertRaisesRegex(ValueError, "does not match"):
                    SIGN.sign_manifest(root / "legacy.pem", message.read_bytes())

            signature_file = root / "manifest.sig"
            signature_file.write_bytes(signature)
            subprocess.run(
                ["openssl", "pkeyutl", "-verify", "-rawin", "-inkey", root / "current.pem",
                 "-in", message, "-sigfile", signature_file],
                check=True, capture_output=True,
            )
