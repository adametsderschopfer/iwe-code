"""Check both release signing modes and verify the finished macOS bundle."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SIGN = Path(__file__).resolve().parents[1] / "sign-macos.sh"


class MacSigning(unittest.TestCase):
    def test_signs_the_launcher_and_editor_before_sealing_the_bundle(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder)
            log = directory / "calls"
            tool = directory / "codesign"
            tool.write_text(
                "#!/usr/bin/env python3\n"
                "import json, os, sys\n"
                "with open(os.environ['SIGNING_LOG'], 'a') as log:\n"
                "    print(json.dumps(sys.argv[1:]), file=log)\n",
                encoding="utf-8",
            )
            tool.chmod(0o755)
            bundle = directory / "QIWE Code.app"
            launcher = str(bundle / "Contents/MacOS/iwe")
            editor = str(bundle / "Contents/MacOS/qiwe")
            for enabled, identity in (("false", "-"), ("true", "Developer ID Application: Example")):
                with self.subTest(enabled=enabled):
                    env = {
                        **os.environ,
                        "PATH": str(directory) + os.pathsep + os.environ["PATH"],
                        "SIGNING_LOG": str(log),
                        "IWE_MACOS_SIGNING_ENABLED": enabled,
                        "IWE_MACOS_SIGNING_IDENTITY": identity,
                    }
                    log.write_text("")
                    subprocess.run(["bash", str(SIGN), str(bundle)], env=env, check=True)
                    calls = [json.loads(line) for line in log.read_text().splitlines()]
                    self.assertEqual([call[-1] for call in calls[:3]], [launcher, editor, str(bundle)])
                    for args in calls[:3]:
                        self.assertEqual(args[args.index("--sign") + 1], identity)
                        self.assertEqual("--timestamp" in args, enabled == "true")
                    self.assertNotIn("--entitlements", calls[0])
                    self.assertEqual("--entitlements" in calls[1], enabled == "true")
                    self.assertEqual("--entitlements" in calls[2], enabled == "true")
                    self.assertEqual(calls[3:], [
                        ["--verify", "--strict", launcher],
                        ["--verify", "--deep", "--strict", str(bundle)],
                    ])
