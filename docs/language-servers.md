# Code assistance

QIWE uses local language servers to analyze editable project files. Language servers communicate
through the Language Server Protocol (LSP). The application starts each server when a document first
needs it. Servers receive unsaved text from open project documents.

## Project language packages

Open Settings and select Store to install language support. QIWE installs each package once in
application data. The store lists the package requirements. Some packages connect to tools that you
install separately. Others include a signed adapter for a specific framework.

When you open a local file, QIWE checks the catalog for matching language packages. Framework
suggestions also use markers and dependencies from the file's project. A generic `.tmpl` file alone
does not identify a Go project. Select **View package** to review a suggestion in the store. Select
**Choose package** when several packages match. Dismiss the suggestion to keep editing. It stays
hidden until you close and reopen the file.

The editor starts a server when an open document needs its features. Each profile can associate file
extensions with language identifiers. The nearest matching ancestor selects the server's working
directory. A project marker can require a framework dependency in that directory's `package.json`.
Separate subprojects can run independent sessions.

Packages can cooperate on one document. QIWE tries matching routes in descending priority. A
definition-only adapter can return an empty result to let the language server handle the symbol. The
editor combines completion candidates from matching servers. Equivalent suggestions appear once. It
requests deferred edits from each candidate’s original server. The editor also combines diagnostics
from matching servers. Typing cancels an earlier completion request. Changing projects or language
packages stops the old sessions. Each server receives open document snapshots from its matching
route and subproject.

The editor shows a setup notice when the current file needs a specific action. For a missing server,
open its settings directly from the notice. Use **Choose path** to select an existing local server.
For Python, choose a project interpreter when the default environment differs from your project. The
Python profile also detects `.venv` and `venv`. The Vue profile uses the TypeScript SDK from the
project or its workspace.

On Windows, QIWE passes ordinary drive paths to external tools when they refer to the same files.
This lets Vue load the project's TypeScript SDK when the editor uses an extended-length project
path.

Existing local server paths keep their original preference keys. The bundled compatibility profiles
describe the previous file associations and externally installed programs. A matching installed
profile replaces its compatibility route. Disabling that profile also disables that compatibility
route. ENV files continue to use built-in key completion.

The ESLint package uses the project’s ESLint dependency and its nearest flat configuration. Open a
JavaScript file and choose **Apply automatic fixes to this file**. One Undo restores the complete
fix. Problems without an automatic fix remain visible in diagnostics.

TypeScript navigation follows `paths` from the importing file’s TypeScript or JavaScript project.
Vite builds can resolve the same alias differently. The
[project tools comparison](frontend-ecosystem-comparison.md#project-tools) lists the tested
configurations and expected targets.

### Package routes

The installer validates each package's `language.json` before activation. Each route maps file
suffixes to server language identifiers. `rootFiles` lists alternative project markers.
`requiresPackages` lists alternative dependencies from the project manifest. A route can limit its
requests with `methods` and specify its order with `priority`.

`server.program` names a locally installed tool. Packages with an included adapter omit this field.
`server.args` supplies separate command arguments. The editor substitutes `${root}`,
`${typescriptSdk}`, and `${pythonInterpreter}` in arguments, initialization options, and settings.
The server receives options in `initialize`. It receives settings through LSP configuration requests
and change notifications.

The `requiresNodeModules` list names dependencies the project must install. QIWE also checks shared
dependencies in parent directories within the workspace.

A package can declare `npmPackage` and a compatible `npmVersion` range under `server`. QIWE checks
the version when it can identify the installed npm package. A standalone wrapper can hide its
version. QIWE still checks its advertised LSP capabilities after initialization.

### Runtime verification

The official packages repository provides projects and expected results for each supported stack.
Prepare its fixtures and install its documented tool versions. Set these environment variables for
the QIWE test process.

| Variable                     | Value                                                 |
| ---------------------------- | ----------------------------------------------------- |
| `IWE_LANGUAGE_PACK_SOURCES`  | Official packages checkout                            |
| `IWE_LANGUAGE_PACK_FIXTURES` | Prepared fixture directory containing project folders |
| `IWE_LANGUAGE_ADAPTER`       | Compiled framework adapter executable                 |

Run these commands from the QIWE checkout.

```sh
cargo test --locked --bin qiwe official_language_pack_scenarios -- --ignored
cargo test --locked --bin qiwe css_module_rename_preview -- --ignored
cargo test --locked --bin qiwe typescript_pack_uses_unsaved_siblings -- --ignored
cargo test --locked --bin qiwe definition_shortcut_opens_component -- --ignored
```

## Editing

Type an identifier or member access to request suggestions. Press Control+Space to request
suggestions explicitly. Use the arrow keys to select a suggestion. Press Enter or Tab to insert it.
Matching preserves the typed letter case: `per` ranks `person` above `Person`, while `Per` reverses
that order. Equally matching candidates retain server priorities and preferred selections. Press
Escape to dismiss suggestions. Insertion and additional import edits form one undo operation. The
application rejects responses for changed document text or cursor positions.

Point at a symbol or press Control+Q to open quick documentation. Configure this command under
Settings, Shortcuts. The editor requests documentation from the active language server. CSS values
can include a separate explanation from the server's matching completion item. The card names the
property when the server supplies only declaration-level help. Custom properties show available
source chains and a color when the definition is unambiguous. Press Escape to close the card. Page
Up and Page Down scroll a card opened from the keyboard. Move the pointer into a card to scroll its
contents with a wheel or trackpad. Scrolling past the first or last line keeps the card open. Code
examples and signatures use the editor's syntax colors and selected code font.

Use Command+B on macOS to open a definition. Use Control+B on Windows and Linux. Change this
shortcut in Settings, Shortcuts. You can also hold Command on macOS or Control on Windows and Linux
and point at a symbol. A link underline and hand cursor appear when QIWE finds its definition. Click
the symbol while holding the key to open the definition. Multiple definitions appear in a selection
list. Code errors have separate underlines. Hover over a diagnostic underline to read its message.
Long messages wrap within the editor. The tooltip opens above or below the underline, depending on
the available space.

For JavaScript, TypeScript and React, use **Go to type definition** to open the symbol's type. Use
**Go to implementation** to find its implementations. On macOS, use Command+Shift+B and
Command+Option+B respectively. On Windows and Linux, use Control+Shift+B and Control+Alt+B. Use
Command+P on macOS or Control+P on other platforms to read a call signature. The card shows the
current parameter and its documentation when the server supplies them. Change these commands in
Settings, Shortcuts.

Accept a project completion to insert the symbol and its import. The symbol and import form one undo
operation.

Vue event navigation follows static component events to local `defineEmits` declarations. With the
Angular package, hover over a CSS property in a component's literal `styles` value. The CSS server
also supplies completion inside those literals.

HTML, Vue and Svelte provide CSS value completion in style elements and literal style attributes.
Vue follows a template's `$style` property to a class in the component's CSS module. It also
resolves SCSS variables inside a scoped style element. For a Svelte style element with
`lang="scss"`, install the SCSS package to follow variables to their declarations.

Use Command+Option+L on macOS to format the current document. Use Control+Alt+L on Windows and
Linux. QIWE first searches for a configured project formatter. It otherwise asks the language server
for document formatting. Formatting forms one undo operation and follows normal autosave behavior.
The application rejects formatting responses after the document changes. Settings, Shortcuts lets
users change the formatting shortcut.

Use Command+D on macOS to duplicate the current line. Use Control+D on Windows and Linux.
Duplication preserves line endings and moves the cursor to the copied line. One undo operation
removes the copied line.

On macOS, Command+Backspace deletes from the cursor to the start of the line. Option+Backspace
deletes the preceding word. Control+Backspace provides word deletion on Windows and Linux. With a
selection, these shortcuts delete the selection. Modified forward deletion uses the corresponding
line or word boundary.

Completion and diagnostic surfaces preserve the editor widget state when they appear or disappear.
The editor keeps keyboard focus and drag selection during these changes.

### Open a local asset

Place the caret on a file name and press Command+B on macOS or Ctrl+B on Windows and Linux. You can
also hold Command or Ctrl and click the path. QIWE opens the file in a workspace tab. Use the
**Back** command to return to the same position.

For example, `import icon from './icons/brand.svg'` opens the SVG beside the importing module. In
`<img srcset="/small.png 1x, /large.png 2x">`, each file name opens its own image. These links work
without a language server in JS, TS, JSX, TSX, HTML, Vue, Svelte, and Astro. Stylesheets also
support local paths inside `url()`.

JavaScript and TypeScript templates can use a string constant declared in the same file. For
example, declare `const ASSETS = '/assets/login'` and use ``src={`${ASSETS}/back.svg`}``. Place the
caret on `back.svg` to open `public/assets/login/back.svg`. Place it on `ASSETS` to use the normal
symbol command.

QIWE resolves relative paths from the current file. A leading slash checks the nearest package's
`public` directory first, then its root directory. Projects without a package use the workspace
root. QIWE also reads local path aliases and `baseUrl` from the nearest `tsconfig.json` or
`jsconfig.json`. Query strings and fragments keep pointing to the underlying file, including SVG
sprite sheets. Missing files leave the current tab open. QIWE previews supported images and uses the
regular file viewer for other formats.

## Editor context menu

Press Command+B on macOS or Ctrl+B on Windows and Linux to follow a symbol to its definition. Repeat
the command on its declaration to list the usages reported by its language service. Each usage shows
the file, line and colored source. A bold highlight marks the referenced symbol. Open drafts supply
the current line text. Use the arrow keys and Enter to open a usage. **Find usages** also opens this
list from a reference.

Use Command+[ and Command+] on macOS to move backward and forward through definition jumps. Use
Control+[ and Control+] on Windows and Linux. Both shortcuts can change in Settings. Arrow keys
select a location when a symbol has several definitions. Enter opens the selected location. Escape
closes the list.

See [frontend editor verification](frontend-editor-verification.md) for the comparison projects and
scenario evidence.

Right-click source text to open the editor menu. Shift+F10 opens it from the focused editor. A click
inside the selection preserves it. A click outside moves the cursor. Up and Down move between
available commands. The menu lists navigation and code actions under separate headings. Enter runs
an action. Escape closes the menu. Read-only source tabs provide copying, selection, search, and
line navigation.

Editable tabs add clipboard commands, undo, redo, and line duplication. **Navigate** offers line
navigation, definitions, and language-server references for supported symbols. **Code actions**
provides formatting and semantic renaming. The editor asks the selected language service for all
affected ranges. For a project rename, the preview lists each file and the number of replacements.
Confirm the preview to update open drafts and closed files. Undo or Redo in a participant applies
the command across the group. Resolve conflicting local edits before retrying the command.

The editor checks document versions supplied by the server, UTF-16 ranges, original text, project
boundaries, and file permissions. It stages replacements and rollback copies before updating files.
A private journal supports recovery after an interruption. QIWE serializes local saves with project
renames. External editors can still write during a filesystem operation. Unexpected external edits
stop rollback and preserve the journal for recovery. Resource operations such as file deletion
require a separate command.

PostCSS language packs can supply CSS custom data for installed project plugins. For example, a
project declaring `postcss-mixins` receives completion for `@define-mixin`. Unknown directives still
produce diagnostics. Each project keeps its own plugin configuration.

## CSS definitions and variable colors

Use the definition shortcut on a local CSS import, resource URL, or custom property inside `var()`.
The default shortcut is Command+B on macOS and Ctrl+B on Windows and Linux. Open **Settings →
Shortcuts** to change **Go to definition**. Hold Command on macOS or Ctrl on Windows and Linux and
click the variable to follow its declaration.

QIWE reads local imports and uses the latest open document snapshots. Multiple declarations include
their selectors. When imports contain no declaration, navigation searches the owning package. That
search respects Git ignore rules and excludes nested packages and dependency directories.

A color marker beside a variable opens its declaration. Use the literal color picker there to change
the shared value. To change one use, open its context menu and choose **Replace this variable use
with its color**. Choose **Edit color** on the resulting literal, select the new color, and choose
**Apply**. Other uses still reference the shared declaration.

Variable documentation shows known source values and intermediate names. QIWE resolves named colors,
HEX, RGB and HSL, including eligible fallback values. It considers declaration order and priority
within the same file and selector. Conflicting selectors, conditional imports, registered
properties, and unrecognized expressions can leave a variable's color unknown. A missing or
inaccessible import also prevents a definitive color preview. These previews describe the inspected
stylesheets. Browsers determine computed values for actual elements.

## Project formatting

QIWE searches from the file's directory toward the project root. The nearest formatter configuration
wins. The formatter reads the unsaved document through standard input. Its output replaces the
document after validation. The formatter invocation never passes an option to rewrite source files.

| Formatter | Detection                                                                          | Executable selection                                                              |
| --------- | ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Prettier  | `.prettierrc.*`, `prettier.config.*`, or the `prettier` property in `package.json` | Nearest installed `node_modules/prettier`, then a system executable on Unix       |
| Biome     | `biome.json` or `biome.jsonc`                                                      | Nearest installed `node_modules/@biomejs/biome`, then a system executable on Unix |
| dprint    | `dprint.json`, `dprint.jsonc`, or their dot-prefixed forms                         | System executable                                                                 |
| Ruff      | `ruff.toml`, `.ruff.toml`, or `[tool.ruff]` in `pyproject.toml`                    | Nearest `.venv` or `venv`, then a system executable                               |
| Black     | `[tool.black]` in `pyproject.toml`                                                 | Nearest `.venv` or `venv`, then a system executable                               |

At one directory level, Biome takes priority over dprint and Prettier. Ruff takes priority over
Black. Without configuration, a local Prettier or Biome package can provide defaults for supported
web documents. PHP and TOML require explicit Prettier configuration for plugins. Biome does not
capture PHP or TOML files. QIWE does not download missing formatters or invoke package-manager
scripts during formatting. A configured formatter failure stops formatting. QIWE does not silently
substitute another tool's rules.

Each formatter resolves its own project options and supported file formats. Prettier also resolves
its plugins and EditorConfig settings. QIWE passes the original document path for this purpose. See
the [Prettier CLI](https://prettier.io/docs/cli), [Biome CLI](https://biomejs.dev/reference/cli/),
[Ruff configuration](https://docs.astral.sh/ruff/configuration/), and
[Black configuration](https://black.readthedocs.io/en/stable/usage_and_configuration/the_basics.html).

Language servers remain the fallback for Go, Rust, PHP, and other supported languages. The fallback
requests the file’s configured indentation. See [text editing](workspace.md#text-editing) for
indentation rules. Go and Rust servers use their language-specific formatting behavior. Pyright does
not provide formatting; Python projects need a configured Ruff or Black installation. ESLint
configuration alone does not enable automatic fixes. Formatting does not run semantic lint fixes or
change imports automatically.

The CSS, SCSS, Less and PostCSS packages enable document formatting in the local VS Code CSS
language server. Tab and Enter use project indentation even when the package is disabled.

Formatter execution has a 25-second limit. QIWE rejects oversized output, unsuccessful processes,
and unexpected empty output. Normal editor autosave can write an accepted formatting result
afterward.

## Language programs

Language servers install separately from QIWE. The application installer does not bundle language
servers or their runtimes. Open **Settings → Language servers** to see the programs available for
configuration. Search by language, program name, or configured path. Select **Custom paths** to show
your overrides. Use **Detect** to search for a program or check the selected executable. Use
**Choose path** to select a local executable. **Automatic** clears a custom path. **Install guide**
opens the server maintainer's instructions or download page. Detection checks the file location.
Startup also requires the server's runtime and project dependencies.

| Documents                        | Program                       | Default arguments |
| -------------------------------- | ----------------------------- | ----------------- |
| Python                           | `pyright-langserver`          | `--stdio`         |
| Go                               | `gopls`                       | `serve`           |
| JavaScript, JSX, TypeScript, TSX | `typescript-language-server`  | `--stdio`         |
| PHP                              | `intelephense`                | `--stdio`         |
| Rust                             | `rust-analyzer`               | none              |
| Markdown                         | `marksman`                    | `server`          |
| JSON, JSONC                      | `vscode-json-language-server` | `--stdio`         |
| YAML                             | `yaml-language-server`        | `--stdio`         |
| TOML                             | `taplo`                       | `lsp stdio`       |
| Shell                            | `bash-language-server`        | `start`           |
| HTML                             | `vscode-html-language-server` | `--stdio`         |
| CSS                              | `vscode-css-language-server`  | `--stdio`         |

Automatic discovery searches PATH first. On macOS it also searches the standard Homebrew folders.
Servers launched from Finder can use Node.js installed by Homebrew and Go installed in
`/usr/local/go/bin`. Discovery then searches the application data directory under
`language-servers/node_modules/.bin` and `language-servers/bin`. It also searches `.cargo/bin` and
`go/bin` under the home directory. Custom executable paths use the arguments listed above. They do
not accept shell commands. Each server requires its own runtime and project dependencies. Go and
Rust servers need compatible language toolchains.

## Styles in components

Install the styled-components or Emotion package for CSS assistance in its tagged templates. The
package uses the CSS and TypeScript packages. Ordinary strings and JavaScript interpolations keep
TypeScript assistance. QIWE recognizes default and named imports, aliases, and typed component
templates. Edit suggestions stay inside the active CSS span. The project must supply the libraries
and their type definitions. The CSS server supplies CSS property and value suggestions. React Native
runtime support determines which declarations a mobile styled component accepts.

The React Native and React Native Unistyles packages use the project's TypeScript declarations.
Define the project's theme and breakpoint types for theme completion. The installed Unistyles
version determines its available API. Expo projects with React Native use the same style navigation
and type checks.

## Configuration files and Markdown

JSON supports schema references through `$schema`. YAML supports schema references through the
language server's schema comment. The language server supplies schema suggestions. These references
can require network access when they name remote schemas.

Markdown code fences select their language from the fence label. Completion requests use a temporary
document identity without writing a file. The application preserves source line numbers. Completion
edits cannot modify text outside the active fence. Standalone examples can provide fewer project
symbols than normal source files. Diagnostics currently refresh the Markdown document itself.

ENV files use local key suggestions without an external server. The application reads keys from the
current document and project templates. Supported templates are `.env.example`, `.env.sample`, and
`.env.template`. Suggestions do not expose template values.

## Scope

Code assistance applies to local editable files. Remote deployment previews and historical
comparisons do not start language servers. Server capabilities determine available suggestions and
definitions. The diagnostics timer runs for supported active documents and when closed documents
need cleanup. QIWE retries failed diagnostics after 30 seconds. Successful program detection
restores the normal 800-millisecond interval. Missing servers currently produce no suggestions. On
Windows, QIWE resolves supported npm packages to their JavaScript entry points. It runs those entry
points through `node.exe` without executing command wrappers. Node must exist beside the wrapper or
in the discovery search paths.

## Sass and Less modules

The SCSS package uses Some Sass for variables, mixins and functions. Go to Definition follows module
namespaces and forwarded members. Place the cursor inside a quoted `@use` or `@forward` path to open
the partial. The Less package also resolves literal relative imports and their exported variables
and parameterized mixins. Open buffers supply the current declaration text.

The Sass package checks indented `.sass` files with Some Sass. The Stylus package checks `.styl`
files with Stylus Language Server. Correcting a syntax error refreshes the diagnostics in the open
file. For indented Sass formatting, configure your project's dprint with the Malva plugin. For
Stylus, the Format command can use the language server's formatter. Both approaches format the
active draft and support Undo. [Malva](https://github.com/g-plane/malva)

The Stylelint pack uses a project's installed Stylelint and its nearest configuration. Choose
**Apply automatic fixes to this file** in the editor context menu to apply available Stylelint
fixes. One Undo restores the complete file edit. A configured browser compatibility rule can report
unsupported properties and values. The `stylelint` example in the official packages includes
different rules in neighboring directories. For formatting, QIWE can use project Prettier settings
in SCSS, Less, PostCSS and Vue. Configure the corresponding Prettier plugin in projects that use
Svelte or Astro. Biome projects can use their installed version for supported SCSS and component
files. See the [frontend verification](frontend-editor-verification.md) for tested versions.

## Navigating large declaration files

Click a name on a page of a local declaration file. Use Go to Definition or Quick Documentation.
QIWE uses the clicked source position and reads the displayed file version for the language server.
The viewer keeps the file paged. The language transport accepts messages up to 16 MiB. Back and
Forward restore the source position and viewport. These commands also work across different pages of
one declaration.

In a pnpm workspace, an import resolves against the dependencies of its importing application. The
two-version fixture opens different `next/script` declarations from the same workspace. See the
installed-package fixture instructions in the official packages repository.
