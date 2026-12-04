# Code assistance

QIWE uses local language servers to analyze editable project files. Language servers communicate
through the Language Server Protocol (LSP). The application starts each server when a document first
needs it. Servers receive unsaved text from open project documents.

Rust navigation waits for Cargo project analysis when you first open a workspace. If analysis
continues past the waiting period, the editor asks you to try again.

In Go, use **Go to Definition** on a quoted local header in the comment above `import "C"`. The
editor opens the project header. Use **Back** to return to the include directive.

Open **Parameter information** inside a call to see its signature and active parameter. The card
follows the cursor as you move between arguments or type a comma. It also lists other available
signatures.

In **Settings → Code**, choose **Inferred types** and **Parameter names** independently. The editor
places these hints next to declarations and call arguments. Selection and copying use the source
text. For PHP projects, install PHPantom to see supported hints.

Open **Call hierarchy** on a function or method. Use Control+Option+H on macOS or Ctrl+Alt+H on
Windows and Linux. The editor menu and command search also open the hierarchy. Select **Callers** or
**Callees** to choose the direction. The arrow keys move through results. Right explores a function
and Left returns to the previous level. Enter opens the selected declaration. Choose a call site to
open that occurrence. Alt+Enter opens the first call site. Escape closes the list.

TypeScript, JavaScript, Rust, and Go use their regular language servers. For PHP, install the
PHPantom package and select its executable in Settings when it is outside PATH. Open the Composer
project containing the function. [PHPantom](https://github.com/PHPantom-dev/phpantom_lsp).

## Project dependencies

Select a Cargo package to see its build targets. Select a target to open its source file. The list
distinguishes libraries, binaries, examples, integration tests, benchmarks, procedural macros, and
build scripts. Each target shows its Rust edition and required features. Resolved packages show
their active features. Change **Cargo features** in the project's language server settings to
refresh the selection.

Open **Dependencies** from the file sidebar. The shortcut is Command+Option+Shift+D on macOS and
Ctrl+Alt+Shift+D on Windows and Linux. Choose a workspace member to see its direct dependencies.
Select a package to inspect its version, consumers, and a path from the selected member. Use the
search field to find a reachable package by name or version.

Use **Show package for symbol** in the editor to inspect an imported symbol's package. Its default
shortcut is Command+Option+P on macOS and Ctrl+Alt+P on Windows and Linux. The editor asks the
language server for the declaration in the current document. When several packages contain the
returned declarations, choose one in the sidebar. **Open source** opens the installed package. Use
**Back** to restore the caller's cursor.

Install the official Rust, Go, PHP, or TypeScript package for the corresponding project. The
TypeScript package also serves JavaScript. The sidebar reads local package information. Cargo and Go
require their project toolchains. Composer uses the project lockfile and installation metadata. npm
uses the package lock and consumer-specific package directories. The sidebar marks missing installed
sources and shows differences between recorded and installed versions where available.

The Rust profile locates standard library sources supplied by the selected toolchain's `rust-src`
component. The Go profile lists imported standard packages from the active build. The Composer
profile shows the project interpreter’s executable and version. It reads these from Composer when
available. Older Composer versions use PHP on the project search path. With a lockfile, Composer
checks local PHP and extensions against the project requirements. **Open API stub** opens an
extension's declarations from the active Intelephense package.

### Change a project dependency

Choose a workspace member and select **Add dependency**. Enter the package name and an optional
version. To update or remove a package, open it from the member that declares it. The review shows
the exact command, working directory, manifest, and lockfile. Check the command before approving
project scripts. Tab moves between controls. Enter activates the focused control.

QIWE runs the project’s package manager after confirmation. It checks the reviewed files again
before launching the command. Save open changes to these files first. The result lists actual
changes, including writes from a command that failed. Select a filename to inspect it. Close the
result to see the refreshed dependencies of the same workspace member.

Cargo can show a new workspace before it has a lockfile. Installed Yarn Plug'n'Play packages can
store their sources in ZIP archives. **Open source** verifies the archive against the Yarn lockfile.
It opens a read-only copy in the editor’s source cache. Bun text lockfiles and pnpm snapshots
preserve the version selected by each workspace member.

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

In a Cargo project, place the cursor on a macro invocation and choose **Expand macro**. The Rust
package asks rust-analyzer for the expanded code. QIWE displays it in the documentation card with
Rust highlighting. Press Escape to return to the source.

### Project build options

Install the Rust or Go package. Open **Settings → Language servers** for the current project. Enter
comma-separated Cargo feature names or Go build tags in the corresponding server card. Choose
**Apply**. The next navigation request uses the new build conditions. Clearing the field restores
the package defaults. QIWE also uses the selected names for individual tests. Delve uses the
selected Go tags when it builds a debug target. LLDB opens the configured binary.

See the [rust-analyzer settings](https://rust-analyzer.github.io/book/configuration.html) and
[gopls build settings](https://go.dev/gopls/settings#build).

### Project formatting and analysis

To run Clippy on save, install the Clippy component for the project's Rust toolchain. Set the
`check.command` value to `"clippy"` in the project's `rust-analyzer.toml`. Clippy reads lint
settings from the project, including `clippy.toml`. Set `check.command` to `"check"` to use Cargo's
ordinary compiler checks.

The Go package uses gopls for formatting and vet diagnostics. Select project options in
`.qiwe/gopls.json`. For example, `{"analyses":{"shadow":true}}` reports shadowed variables. The
package also accepts boolean values for `analyses.printf`, `analyses.unreachable`, `staticcheck`,
and `gofumpt`. Reopen the project to reload its server settings.
[Go formatting](https://go.dev/gopls/features/transformation) ·
[Go analyzers](https://go.dev/gopls/analyzers).

### Package routes

The installer validates each package's `language.json` before activation. Each route maps file
suffixes to server language identifiers. `rootFiles` lists alternative project markers.
`requiresPackages` lists alternative dependencies from the project manifest. Routes with the
`composer.json` marker read Composer's `require` and `require-dev` sections. Other dependency
selectors read npm package manifests. A route can limit its requests with `methods` and specify its
order with `priority`.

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

Rust, Go, PHP, JavaScript, and TypeScript projects can show separate colors for symbol roles. QIWE
reads the server's token legend and applies ranges to the matching version of the file. Servers that
report document symbols can provide declaration colors. The editor keeps its grammar colors while a
server starts or restarts. See the [language editor verification](language-editor-verification.md)
for the tested ranges.

Open **File structure** to browse declarations in the active document. Type to filter the list. The
second column shows the containing type or function. Open **Project symbols** to find a name in the
active language project. Both searches open the selected declaration and record the return position.
Use the editor menu or Search Everywhere. Change the shortcuts under Settings.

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
list. Code errors have separate underlines. Hover over a diagnostic underline to read its message,
source, and code. Open **Problems** to see the current file’s diagnostics. Select a row to open its
source location. The panel discards results after a change to the open file. Open it from the
sidebar, the editor menu, or command search. Its default shortcut is Command+Shift+M on macOS and
Ctrl+Shift+M on Windows and Linux. Long messages wrap within the editor. The tooltip opens above or
below the underline, depending on the available space.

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
affected ranges. Select a file in the project rename preview to see its original and proposed code.
Underlines mark the changes. Use **Next** to inspect another replacement in that file. Long
replacements have separate pages. The same preview handles file moves and project code actions.
Confirm the preview to update open drafts and closed files. Undo or Redo in a participant applies
the command across the group. Resolve conflicting local edits before retrying the command.

Use **Rename** or **Move** in the project tree to change a source file's path. When the language
server supplies import changes, review the paths and confirm. In TypeScript and JavaScript, the
review includes imports inside the moved file and imports from its consumers. Undo in either file
restores the old path and imports. Redo reapplies them together.

Install the React package and select a complete JSX element made from HTML or SVG tags. Choose
**Extract React component**. QIWE creates a component in the same file. Expressions stay in scope at
the call site. TSX uses typed props. JSX uses JSDoc. Selections containing a custom component,
spread attributes, keys, or refs do not offer this action.

To move a TypeScript function, JavaScript function or React component declaration, choose **Move to
a new file** in **Code actions**. In Go choose **Extract declarations to new file**. Review the
added file and affected callers before applying. One Undo restores the original declarations and
removes the added file. An external change to that file stops Undo.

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

## Cancel a location search

While QIWE searches for a declaration or its usages, press **Escape** or choose **Cancel** to stop
the search. You can keep editing. A new search supersedes the previous request.

## PHP method navigation and rename

Install the PHP and Phpactor packages for a Composer project. The PHP package uses Intelephense. The
Phpactor adds class import fixes, method renaming, and navigation to types and implementations.
Install the Phpactor executable or choose its PHP archive in **Settings → Language Servers**. The
archive uses your PHP interpreter. Review the files before applying a rename. Undo restores the
group. [Phpactor language features](https://phpactor.readthedocs.io/en/master/lsp/support.html).

## PHP project checks

Install PHPStan, PHPCS or PHP-CS-Fixer through Composer and add the corresponding project
configuration. Phpactor runs the installed tools from `vendor/bin`. Open **Problems** to see their
findings for the current draft. **Format** uses the configured PHP-CS-Fixer rules. Undo restores the
previous draft. To disable an individual integration, set its enable option to `false` in
`.phpactor.json`.
[Phpactor settings](https://phpactor.readthedocs.io/en/master/reference/configuration.html).

For Psalm projects, install the Psalm package in QIWE and `vimeo/psalm` through Composer. The
package starts the project's Psalm language server beside `psalm.xml` or `psalm.xml.dist`. Its
diagnostics update as you edit.
[Psalm language server](https://psalm.dev/docs/running_psalm/language_server/).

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

Go to Definition places the declaration on the first visible row. This works within a file and
across tabs. Near the end of a file, the editor scrolls as far as the remaining lines allow. Back
restores the previous cursor and viewport.

Click a name on a page of a local declaration file. Use Go to Definition or Quick Documentation.
QIWE uses the clicked source position and reads the displayed file version for the language server.
The viewer keeps the file paged. The language transport accepts messages up to 16 MiB. Back and
Forward restore the source position and viewport. These commands also work across different pages of
one declaration.

In a pnpm workspace, an import resolves against the dependencies of its importing application. The
two-version fixture opens different `next/script` declarations from the same workspace. **Show
package for symbol** opens the selected application’s pnpm v9 snapshot. **Open locked version**
takes you to that version in `pnpm-lock.yaml`. See the installed-package fixture instructions in the
official packages repository.

## Running an individual test

Place the cursor inside the test. Choose **Run test or target at cursor** from the editor menu or
from project search. Open **Settings → Shortcuts** to change its shortcut. QIWE saves local project
drafts before launching the test. Results appear below the source. Use **Run again** to rerun after
a change.

Rust and Go packages use the project language server to identify the selected test. TypeScript,
JavaScript, and PHP packages read the test declaration and the local project configuration. See the
[verification examples](language-editor-verification.md#run-an-individual-project-test).

In Pest, select a `test` or `it` declaration, including one inside `describe`. To run one static
data set, select its quoted key in `with`. For PHPUnit, select the named `TestWith` attribute on the
test method. Running from the method or case body executes every data set for that declaration.

In Rust, place the cursor inside a fenced documentation test or a Cargo example’s entry point. The
Rust package selects its Cargo target and applies the project’s features. The editor lists matching
documentation tests before running one. This prevents adjacent blocks or another source file with
the same line number from running.

In a Go benchmark, **Run test or target at cursor** displays measurements from the Go tool. After a
test, choose **Run package tests** or **Check for data races**. Select a fuzz target to run its seed
cases. **Fuzz for 10 seconds** generates inputs for a bounded run. **Run again** repeats the
selected mode. **Stop** cancels the running process group.

## Build and run a launch configuration

Open a source file and choose **Build project target** in its menu or command search. Choose **Run
launch configuration** to execute the selected program. **Debug to cursor** uses the same
`.qiwe/launch.json` entry. Each action saves project drafts first. Project commands show elapsed
time, captured output, and completion status. **Stop** terminates the running command and its
children.

Rust builds with Cargo and runs the configured binary. Go builds the project and runs the configured
package, executable, or test. Both use the project's selected build conditions. The TypeScript
package runs the project's npm build script and launches the configured JavaScript file with
Node.js. PHP builds the Composer autoloader and runs the configured script. HTTP listener
configurations start from **Debug to cursor**.

Set `cwd`, `args`, and `env` once per configuration. Values supplied through `env` are masked in
project command output. Override the defaults with an argument array in `buildCommand` or
`runCommand`. The first element names the executable. Each remaining element supplies one argument.
Use `${program}`, `${workspaceFolder}` or `${file}` for project paths. A standalone `${args}`,
`${runtimeArgs}` or `${buildFlags}` inserts the corresponding argument list.

```json
{
  "configurations": [{
    "name": "Web",
    "type": "pwa-node",
    "program": "packages/web/dist/index.js",
    "cwd": "packages/web",
    "buildCommand": ["pnpm", "run", "build"],
    "args": ["--port", "8080"]
  }]
}
```

## Debug a Rust or Go program

Enable the matching language package. Install LLDB with `lldb-dap` for Rust or Delve with `dlv` for
Go. On macOS, QIWE can also find LLDB through Xcode.

1. Open a project source file and place the cursor on an executable line.
2. Choose **Debug to cursor** from the editor menu or command search.
3. On the first run, choose **Edit configuration**. Edit and save `.qiwe/launch.json`.
4. Return to the source line and choose **Debug to cursor** again.
5. Select a configuration if the project contains several for this language.

This example opens a Rust debug build and a Go package in the same workspace.

```json
{
  "configurations": [
    { "name": "Rust app", "type": "lldb", "program": "target/debug/app", "cwd": "." },
    { "name": "Go app", "type": "go", "program": "./cmd/app", "cwd": ".", "mode": "debug" }
  ]
}
```

Build the Rust program with debug information before launching it. For an existing Go binary, set
`mode` to `exec`. Build that binary with `go build -gcflags="all=-N -l"`. To debug a Go test
package, select it as `program` and set `mode` to `test`. Pass `-test.run` and a slash-separated
test filter in `args` to select a named subtest. Choose a Go toolchain supported by your Delve
version. Set `args` to an array of program arguments. Set `env` to an object of environment variable
names and values. Relative paths start at the workspace directory. The `program` and `cwd` fields
also accept `${workspaceFolder}` and `${file}`. You can use forward slashes in these fields on
Windows. QIWE sends local paths to the debugger with Windows separators.

The panel distinguishes pending and active breakpoints. A stop opens the source line and lists call
frames and local variables. Select a frame to inspect its variables. Enter an expression and press
Enter to watch its value through subsequent steps. Choose **Step over**, **Step into**, **Step
out**, or **Continue**. Closing the debugger stops its launched program.

### Debug PHP scripts and web requests

Enable the PHP package and install PHP with Xdebug. Install the
[PHP Debug adapter](https://github.com/xdebug/vscode-php-debug/releases). QIWE can run
`php-debug-adapter` from your executable search path. Alternatively, extract the published VSIX
under `debuggers/php-debug` in the QIWE data directory. Keep `extension/out/phpDebug.js` and the
extension dependencies together. This installation uses Node.js to run the adapter.

For CLI debugging, use a configuration like this.

```json
{ "configurations": [{ "name": "PHP script", "type": "php", "program": "${file}" }] }
```

Use `runtimeExecutable` to select a PHP interpreter. Use `runtimeArgs` for additional interpreter
options. The adapter selects a free local port and starts the script with Xdebug enabled.

For a web request, add a listening configuration. This example maps the server directory to the
workspace.

```json
{
  "configurations": [
    {
      "name": "Web request",
      "type": "php",
      "listen": true,
      "port": 9003,
      "pathMappings": { "/app": "${workspaceFolder}" }
    }
  ]
}
```

Configure web PHP to connect to that port. Forward the connection to the local listener when using a
container. Choose **Debug to cursor** and send the request to your application. Stopping the
debugger leaves the web server running.

### Debug JavaScript and compiled TypeScript

Enable the TypeScript package for both languages. Install Node.js and the
[standalone JavaScript debug adapter](https://github.com/microsoft/vscode-js-debug/releases). Use
`js-debug-adapter` from your executable search path or extract the standalone archive under the QIWE
data directory's `debuggers` folder. Keep the archive's `js-debug/src/dapDebugServer.js` path and
its runtime files together.

For JavaScript, set the configuration type to `pwa-node` and the program to your entry script. For
TypeScript, compile the project with source maps. Select the generated JavaScript entry script and
identify the generated files.

```json
{
  "configurations": [
    {
      "name": "Node app",
      "type": "pwa-node",
      "program": "dist/index.js",
      "outFiles": ["dist/**/*.js"],
      "cwd": "."
    }
  ]
}
```

Open the TypeScript source and choose **Debug to cursor** on an executable line. QIWE opens the
mapped source when the program stops. Watches and stepping use the paused Node.js process.

### Apply a code action

Press **Alt+Enter** on a symbol or selection. Choose an action by its title and language server. In
**Problems**, choose **Show fixes** for a diagnostic. QIWE also checks related locations reported by
that server. For example, a Rust ownership error can suggest editing the earlier move.

An edit to the current file updates the open document. Use **Undo** to restore the original text.
Review changes to other files before applying them. QIWE checks the affected text again before
applying the changes.
