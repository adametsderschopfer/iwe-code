# Themes

Open **Settings → General** and choose a theme. Use **Appearance** to switch between its dark and
light variants. The application keeps your theme and appearance choices after restart.

**Syntax highlighting** previews the current theme and code font. Open **General** or **Code** in
Settings. The example initially follows the active file's language. Choose Rust, PHP, Go,
TypeScript, or JavaScript to inspect another sample. An underline marks the unresolved function in
each sample.

QIWE is the default theme. Islands adds a cooler palette, rounded controls, and JetBrains Mono. Its
two variants draw inspiration from WebStorm's default Islands themes.
[WebStorm themes](https://www.jetbrains.com/help/webstorm/user-interface-themes.html).

Darcula uses the classic WebStorm 2025.1.1 palette for the workspace, source editor, and terminal.
Its light appearance pairs IntelliJ Light interface colors with the classic light editor scheme.
Both appearances use JetBrains Mono for code and the terminal.

Use the [package store](package-store.md) to find and install published themes. Choose **Import
theme** to install a local JSON file. The application copies the file and applies the theme
immediately. You can move or delete the source file after import. Import a file with the same theme
ID to update an installed theme. Choose **QIWE** to return to the default theme.

QIWE keeps imported files under `themes/` and store packages under `store/packages/` in its
configuration directory. Each external theme has one installation source. Use that source for
updates. If an installed file is missing or invalid, the application uses QIWE.

The bundled palettes keep syntax text readable on the source background, selected rows, and colored
differences. Their minimum tested contrast ratio is 4.5:1.

## File format

Each file declares version `1`, an `id`, a display `name`, and both appearance variants. IDs start
with a lowercase letter. Use lowercase letters, digits, and hyphens. The bundled themes use `iwe`,
`iwe-islands`, and `qiwe-darcula`.

Each variant inherits omitted values from the matching QIWE variant. Colors use opaque `#RRGGBB`
values. Windows stay opaque. Each file can occupy up to 256 KiB. You can install up to 24 external
themes.

Use `syntax-type`, `syntax-type-parameter`, `syntax-method`, and `syntax-variable` for names. Other
roles include `syntax-namespace`, `syntax-constant`, `syntax-lifetime`, and `syntax-macro`. Rust,
PHP, Go, TypeScript, and JavaScript recognize declarations before the language server starts.
Project analysis can refine the colors of references.

Use `syntax-mutable-variable` for variables that the project server marks as mutable. Read-only
variable bindings use `syntax-constant`. Read-only properties retain their field color.

QIWE strikes through deprecated names when a language server provides their ranges. The editor
preserves the name's syntax color and draws diagnostic underlines separately.

```json
{
  "version": 1,
  "id": "ocean",
  "name": "Ocean",
  "dark": {
    "colors": {
      "background": "#202632",
      "sidebar": "#171d28",
      "text": "#f1f4f8",
      "blue": "#8cc7ff",
      "syntax-keyword": "#d5a4ff",
      "ansi-green": "#85d19c"
    },
    "fonts": {
      "interface": "sans-serif",
      "editor": "JetBrains Mono",
      "terminal": "monospace"
    },
    "icons": {
      "settings": { "path": "M 10 2 L 18 10 L 10 18 L 2 10 Z" },
      "file-rust": { "path": "M 4 4 H 16 V 16 H 4 Z", "fill": true }
    },
    "metrics": { "control-radius": 7, "icon-stroke": 1.75 }
  },
  "light": {
    "colors": {
      "background": "#f6f8fc",
      "sidebar": "#e7edf6",
      "text": "#232c3c",
      "blue": "#18568e"
    }
  }
}
```

[The QIWE theme file](../assets/themes/iwe.json) lists every color role and metric. Color roles
cover the workspace, editor, Markdown, Git changes, pipelines, file icons, and terminal colors. The
shell can also send explicit colors to the terminal.

Themes can override `editor-gutter`, `editor-line-number`, and `active-tab` independently. These
roles otherwise follow `code-background`, `muted`, and `background`, respectively.

Use an installed font family name, a font bundled with QIWE, or a generic family such as
`sans-serif`, `serif`, or `monospace`. A font can also declare a `default` family with optional
`macos`, `windows`, and `linux` alternatives. Select **Theme default** in Code or Terminal to use
that area's theme font.

An icon uses SVG path data on a 20 × 20 grid. The application draws each icon in its assigned
interface color. Set `fill` to `true` for a filled shape. The
[interface icon names](../src/ui/icons.rs) and [file icon names](../src/ui/file_icons.rs) identify
the available replacements.

The `control-radius` and `dialog-radius` metrics accept 0 to 24. The `icon-stroke` metric accepts
0.5 to 4. The `backdrop-opacity` and `diff-opacity` metrics accept 0 to 1.
