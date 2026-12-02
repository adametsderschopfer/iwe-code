# Application icon

QIWE Code uses an orange kiwi with a code prompt. The transparent 1024 × 1024 RGBA master is
`icon.png`. The repository README, Windows installer and Linux archive use this master.

Run `python3 assets/generate-icons.py` on macOS after replacing the master. The script uses the
system tools `sips` and `iconutil` to build the platform images.

| File                 | Consumer                                                                    |
| -------------------- | --------------------------------------------------------------------------- |
| `icon.iconset/*.png` | macOS standard and Retina icons from 16 to 1024 pixels                      |
| `icon.icns`          | macOS application bundle                                                    |
| `icon.ico`           | Windows executable and installer, at 16, 24, 32, 48, 64, 128 and 256 pixels |
| `window-icon.png`    | Windows and X11 window icons at 128 pixels                                  |
| `icon-256.png`       | Linux Debian and AppImage desktop icons at 256 pixels                       |

The Linux desktop entry uses the icon name `qiwe`. Linux packages retain the `iwe.png` alias.

`update-public-key.bin` contains the Ed25519 public key for application updates. The private key
remains outside the repository. See [release signing](../docs/updates.md#release-signing).

## Bundled editor fonts

`fonts/JetBrainsMono-Regular.ttf` comes from JetBrains Mono v2.304. `fonts/FiraCode-Regular.ttf`
comes from Fira Code 6.2. Both fonts use the SIL Open Font License. Their license files accompany
the fonts. The application embeds these fonts for editor and terminal preferences on every supported
platform.

Sources: <https://github.com/JetBrains/JetBrainsMono/tree/v2.304> and
<https://github.com/tonsky/FiraCode/releases/tag/6.2>.
