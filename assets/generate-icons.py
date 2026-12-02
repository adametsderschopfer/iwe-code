"""Build the platform icons from assets/icon.png on macOS."""

import shutil
import struct
import subprocess
import tempfile
from pathlib import Path


ASSETS = Path(__file__).resolve().parent
MAC_SIZES = (16, 32, 128, 256, 512)
WINDOWS_SIZES = (16, 24, 32, 48, 64, 128, 256)


def build_icons():
    master = ASSETS / "icon.png"
    header = master.read_bytes()[:26]
    if header[12:16] != b"IHDR" or header[16:26] != struct.pack(">IIBB", 1024, 1024, 8, 6):
        raise ValueError("icon.png must be a 1024 × 1024, 8-bit RGBA PNG")

    with tempfile.TemporaryDirectory() as directory:
        temp = Path(directory)
        iconset = temp / "icon.iconset"
        iconset.mkdir()
        sizes = set(WINDOWS_SIZES) | {size * scale for size in MAC_SIZES for scale in (1, 2)}
        images = {}
        for size in sorted(sizes):
            image = temp / f"{size}.png"
            if size == 1024:
                shutil.copyfile(master, image)
            else:
                subprocess.run(
                    ["sips", "-z", str(size), str(size), str(master), "--out", str(image)],
                    check=True, stdout=subprocess.DEVNULL,
                )
            images[size] = image

        for size in MAC_SIZES:
            for scale, suffix in ((1, ""), (2, "@2x")):
                shutil.copyfile(images[size * scale], iconset / f"icon_{size}x{size}{suffix}.png")
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(temp / "icon.icns")], check=True)

        # ICO uses zero for a 256-pixel dimension. Each entry points at a complete PNG.
        entries = bytearray(struct.pack("<HHH", 0, 1, len(WINDOWS_SIZES)))
        data = bytearray()
        offset = 6 + 16 * len(WINDOWS_SIZES)
        for size in WINDOWS_SIZES:
            payload = images[size].read_bytes()
            side = size % 256
            entries += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(payload), offset + len(data))
            data += payload
        (temp / "icon.ico").write_bytes(entries + data)

        for name in ("icon.icns", "icon.ico"):
            shutil.copyfile(temp / name, ASSETS / name)
        shutil.copyfile(images[128], ASSETS / "window-icon.png")
        shutil.copyfile(images[256], ASSETS / "icon-256.png")
        shutil.copytree(iconset, ASSETS / "icon.iconset", dirs_exist_ok=True)


if __name__ == "__main__":
    build_icons()
