"""Check the icon resources shipped by the three desktop packagers."""

import struct
import unittest
from pathlib import Path


ASSETS = Path(__file__).resolve().parents[3] / "assets"


class ApplicationIcons(unittest.TestCase):
    def assert_rgba_png(self, data, size):
        self.assertEqual(data[:16], b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        self.assertEqual(struct.unpack_from(">IIBB", data, 16), (size, size, 8, 6))

    def test_platform_images_match_the_common_iconset(self):
        iconset = ASSETS / "icon.iconset"
        for side in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                with self.subTest(side=side, scale=scale):
                    data = (iconset / f"icon_{side}x{side}{suffix}.png").read_bytes()
                    self.assert_rgba_png(data, side * scale)
        for target, source in (
            ("icon.png", "icon_512x512@2x.png"),
            ("window-icon.png", "icon_128x128.png"),
            ("icon-256.png", "icon_256x256.png"),
        ):
            self.assertEqual((ASSETS / target).read_bytes(), (iconset / source).read_bytes())

    def test_windows_entries_embed_the_expected_sizes(self):
        data = (ASSETS / "icon.ico").read_bytes()
        sizes = (16, 24, 32, 48, 64, 128, 256)
        self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, len(sizes)))
        offset = 6 + 16 * len(sizes)
        for index, size in enumerate(sizes):
            with self.subTest(size=size):
                w, h, _, _, planes, depth, length, start = struct.unpack_from("<BBBBHHII", data, 6 + index * 16)
                self.assertEqual((w or 256, h or 256, planes, depth, start), (size, size, 1, 32, offset))
                image = data[start:start + length]
                self.assertEqual(len(image), length)
                self.assert_rgba_png(image, size)
                if size == 256:
                    self.assertEqual(image, (ASSETS / "icon-256.png").read_bytes())
                offset += length
        self.assertEqual(offset, len(data))

    def test_macos_container_includes_all_desktop_icon_sizes(self):
        data = (ASSETS / "icon.icns").read_bytes()
        self.assertEqual(struct.unpack_from(">4sI", data), (b"icns", len(data)))
        offset = 8
        types = set()
        while offset < len(data):
            kind, size = struct.unpack_from(">4sI", data, offset)
            self.assertGreater(size, 8)
            self.assertLessEqual(offset + size, len(data))
            types.add(kind)
            offset += size
        self.assertTrue(set(b"ic04 ic05 ic07 ic08 ic09 ic10 ic11 ic12 ic13 ic14".split()) <= types)
