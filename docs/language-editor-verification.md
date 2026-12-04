# Language editor verification

Use the same workspace, project configuration, server version, and theme for each comparison. Record
server results separately from application behavior.

## Reference environment

The initial editor checkout was `271d5e7`. The official packages checkout was `fbcdef2`. The macOS
reference applications report WebStorm 2025.1.1, RustRover 2025.2.3, GoLand 2023.3.4, and PhpStorm
2025.2.3. These are installed versions. The online guides can cover later versions. The
[frontend editor checks](frontend-editor-verification.md) record earlier native WebStorm and QIWE
comparisons.

### Comparison by developer action

The reference actions come from the JetBrains navigation and code information guides. The native
screenshots in the frontend verification cover WebStorm. The other guides describe expected
behavior. The installed IDE versions appear above.
[WebStorm](https://www.jetbrains.com/help/webstorm/navigating-through-the-source-code.html) ·
[RustRover](https://www.jetbrains.com/help/rust/viewing-reference-information.html) ·
[GoLand](https://www.jetbrains.com/help/go/navigating-through-the-source-code.html) ·
[PhpStorm](https://www.jetbrains.com/help/phpstorm/navigating-through-the-source-code.html)

| Action and priority                          | Project and starting position                                                             | Expected outcome                                                          | QIWE result and verification                                                                                                       |
| -------------------------------------------- | ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Open a project · essential                   | Open a source file from each language fixture.                                            | Identify its language and load the enabled package.                       | The macOS application rendered five installed-package samples in two themes. The store check disabled and re-enabled each package. |
| Complete a member · frequent                 | TS and JS string expressions, Rust `String`, Go `fmt.Pr`, PHP `$person->`.                | Offer the matching member from the active project.                        | Service tests returned the expected members. The editor also accepted a local completion and undid it in each language.            |
| Read documentation · frequent                | Open external `next/script` and hover its types. Expand `twice!(21)` in Rust.             | Read a symbol signature or the generated Rust code at the call.           | Editor tests displayed local documentation in all five languages. Separate checks cover package documentation and Rust expansion.  |
| Go to a declaration · essential              | In TSX, use `Login`. In JS, select an imported symbol.                                    | Open the symbol in its source or installed declarations.                  | The frontend keyboard suite checks destinations and Back. The Next.js version check distinguishes two installations.               |
| Go to a declaration · essential              | In Rust or Go, call the conditional library function. In PHP, call `$formatter->label`.   | Open the declaration selected by the current project configuration.       | The Rust and Go editor checks select both alternatives. The PHP editor opens the interface.                                        |
| Find usages · essential                      | Put the caret on the exported TSX `Login` declaration. Repeat Go to Definition.           | List the import, JSX use, and barrel re-export with their source lines.   | The editor fixture opens each location. The independent frontend guide records the original example.                               |
| Find implementations and callers · essential | In the Composer fixture, select the interface method.                                     | List two implementing classes and return to the calling method.           | The editor opens each implementation and restores the original caret.                                                              |
| Rename and undo · essential                  | Rename the declaration in `label.ts`, `label.js`, `label.rs`, `label.go`, or `Label.php`. | Preview two files. Apply, undo, and redo them together.                   | The editor checks open buffers and disk contents for all five languages. PHP uses the optional Phpactor package.                   |
| Inspect dependencies · essential             | Start at a package import in each fixture. Also select `std::io`, `embed`, or `PDO`.      | Identify the dependency and open its source or API declaration.           | The package command, source button, and Back pass for all five languages. The PDO entry identifies the extension stub.             |
| Run one test · essential                     | Select an assertion or a named case in the five test projects.                            | Run only the chosen test. Change it, rerun, and open the failure.         | Cargo, Go, PHPUnit, Vitest, and Node.js editor checks pass. Each fixture includes a separate failing test.                         |
| Inspect running code · essential             | Select a line inside `label` in each debugger fixture.                                    | Stop at the original source, inspect the stack, and watch a value change. | The macOS editor checks pass for all five languages. Linux also exercised JavaScript, TypeScript, and PHP.                         |

The sections below cover call hierarchies, React component extraction, declaration moves, and
framework navigation.

### Acceptance projects

Each acceptance check connects the required actions inside one workspace on macOS.

| Project                   | Actions verified in QIWE                                                                                                                                       | End-to-end acceptance status                                                                                                     |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| TypeScript and JavaScript | A 303-line TSX file, barrel, JSX page, SVG, two installed Next.js versions and a separate JavaScript file with JSDoc.                                          | Passed on macOS with the installed TypeScript package. The rename preview updates three files. A single undo restores all three. |
| Rust                      | Follow a re-exported method, its implementation, callers, feature branches, a standard type, and a macro. Diagnose and fix a moved value.                      | Passed on macOS with the installed Rust package. Cargo ran one test. LLDB stepped from the application into its library.         |
| Go                        | The editor follows both interface implementations, opens a local replacement and a standard package, runs and debugs a named subtest, and switches build tags. | Passed on macOS in the same two-module workspace with the installed Go package and Delve.                                        |
| PHP                       | The editor opened an interface, implementations, callers, installed Composer sources and a PDO stub. It renamed four files and ran one PHPUnit test.           | Passed on macOS with installed PHP and Phpactor packages. Xdebug stopped inside the selected test and exposed its local value.   |

The four acceptance projects passed on macOS. Additional checks cover seven package managers and
editor timings in a small project and a monorepo. The macOS store installed 33 locally signed
language packages in a clean profile. Project-level activation and restart checks passed for each
package.

Pest and PHPUnit checks cover the selected test and named data sets. The desktop platform section
records operating system checks. Release verification uses the public editor and package downloads.

### Read inferred types and parameter names

Install the TypeScript, Rust, Go, PHP, and PHPantom packages in a fresh profile. Open the
corresponding project and find a call with two literal arguments. On macOS, the editor received the
following hints from the installed packages.

| Project                                       | Parameter hint                     | Type hint                                    |
| --------------------------------------------- | ---------------------------------- | -------------------------------------------- |
| TypeScript and JavaScript, checked separately | `count:` beside the first argument | Inferred `number` beside the result variable |
| Rust                                          | `count:` beside the first argument | Inferred `i64` beside the result variable    |
| Go                                            | `count:` beside the first argument | Inferred `int` beside the result variable    |
| PHP with PHPantom                             | `count:` beside the first argument | Inferred `int` beside the closure parameter  |

The editor test selects and replaces the first argument, undoes the edit, and copies all source
text. It also toggles both hint categories independently. On Linux, a physical pointer click
selected the displayed argument after two hints. Replacing the selection saved `scale_by(7, 2)`.
Undo and save restored `scale_by(41, 2)`. Copying the selected argument returned exactly `41`
through the X11 clipboard.

```sh
cargo test --locked --bin qiwe installed_packages_show_inline_types_and_parameter_names_on_source_positions -- --ignored
```

### Fix a diagnostic or change a selection

These macOS checks use installed language packages. Each check selects an action by its title. The
editor applies each single-file change to the open draft.

| Language                  | Action in the editor                                                                                               | Result                                                                                                                                             |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rust                      | Choose the clone suggestion for E0382 in Problems. Then remove an unused import and extract a selected expression. | The first fix edits the earlier move. The server supplies the import edit after selection. Cargo accepts the result. Undo restores the expression. |
| TypeScript and JavaScript | Press Alt+Enter on an unresolved function and import it from the neighboring file.                                 | The TypeScript server completes its follow-up command. Both projects pass the TypeScript checker. Undo removes the import.                         |
| Go                        | Press Alt+Enter on unresolved `fmt` and select the standard library import.                                        | The program runs with the new import. Undo removes it.                                                                                             |
| PHP                       | Open a Composer project and request a class import from the Phpactor package.                                      | The server requests three insertions at the same position. The saved program returns the imported class. Undo and redo restore both versions.      |

```sh
cargo test --locked --bin qiwe installed_rust_actions_fix -- --ignored
cargo test --locked --bin qiwe keyboard_code_actions_add -- --ignored
cargo test --locked --bin qiwe phpactor_import_command_updates -- --ignored
```

On the Linux desktop, Alt+Enter opened the Rust action list. Selecting **Inline variable** changed
the selected use. The saved program printed `3`. A separate two-file editor test verifies that a
server-requested edit waits for confirmation. Cancel keeps both original files. Apply updates both
files, and one undo restores both.

### Compare Rust and Go findings with project tools

A Cargo project selected Clippy in `rust-analyzer.toml` and prohibited a name in `clippy.toml`. On
macOS, saving a Rust draft reported the named binding on line two. The Clippy CLI flagged that
binding. The Go project used an incorrect `fmt.Sprintf` argument. QIWE and `go vet` identified line
three. Enabling the shadow analyzer in `.qiwe/gopls.json` also reported the inner declaration on
line six. **Format** produced the same bytes as `gofmt`. Undo restored the original source.

```sh
cargo test --locked --bin qiwe navigation_history::tests::project_tools -- --ignored --nocapture
```

### Implement an interface and complete a pattern

On macOS, the installed Rust package offered **Implement missing members**, **Fill match arms** and
the standard library import for `HashMap`. The editor applied all three actions and Cargo accepted
the resulting library. In Go, **Declare missing methods of Label** added the interface method to the
receiver. **Fill Badge** inserted the structure fields. The Go tool accepted the resulting package.

```sh
cargo test --locked --bin qiwe rust_and_go_actions_implement -- --ignored
```

### Change a function and its callers

In TypeScript, place the cursor on a function and choose **Convert parameters to destructured
object**. In Go, place the cursor on a parameter and choose **Move parameter right**. Select an
unused parameter and choose **Remove unused parameter**. Each action updates the function and the
call in a second file. The open preview shows both files. Applying confirms the changes. One Undo
restores both files. The macOS editor test uses the installed TypeScript and Go packages with their
real language servers.

```sh
cargo test --locked --bin qiwe signature_refactor_reviews_the_declaration_and_callers_and_undoes_together -- --ignored
```

### Extract a React component from JSX

Select the complete button inside a component. Open **Code actions** and choose **Extract React
component**. The button reads a local label twice and uses a contextually typed event handler. The
macOS editor exercised TSX and checked JSX with the installed React and TypeScript packages.
TypeScript 5.8.3 checked the original and extracted sources. React 19.1.0 rendered identical HTML
before and after extraction. One Undo restored the source. The editor selected the action by its
English, Russian and Spanish labels. On the Linux desktop, clicking the action returned focus to the
source. Ctrl+S saved the component. Ctrl+Z and Ctrl+S restored the original file without another
click.

Set `IWE_TEST_REACT_PROJECT` to a temporary project containing React, React DOM, the React types and
TypeScript. Run the following check with the two installed packages.

```sh
cargo test --locked --bin qiwe extracting_react_markup -- --ignored
```

### TypeScript and JavaScript acceptance

Install the TypeScript package in a test profile. Prepare the packages in the official
`pnpm-versions` fixture and set `IWE_LANGUAGE_PACK_FIXTURES` to its parent directory. Run `cargo
test --locked --bin qiwe
installed_typescript_workspace_checks_long_tsx_rename_assets_versions_and_jsdoc -- --ignored
--nocapture`. The test creates temporary source files inside the first workspace member. It opens
lines 152 and 303, follows JSX into the component, then checks the import, JSX use, and re-export.
An unrelated component with the same name stays outside the usage list and the rename.

The preview originally kept the old export name in the barrel. The TypeScript package now asks the
server to propagate the rename through same-name re-exports. The check applies the preview, verifies
the three files, and undoes the entire change. It follows an SVG and returns to the same cursor. In
the same session, the two importers open Next.js 14.2.31 and 15.3.1 respectively. Plain JavaScript
shows the parameter type from JSDoc. Renaming its function preserves an explicit local import alias.

### Rust acceptance

Install the Rust package in an isolated editor profile. Install rust-analyzer, rust-src and lldb-dap
for the selected Rust toolchain. Set `IWE_LANGUAGE_PACK_SOURCES` to the packages checkout. The check
copies the official Cargo workspace to a temporary directory and builds the application.

```sh
cargo test --locked --bin qiwe installed_cargo_workspace_checks_features_ownership_tests_and_library_stepping -- --ignored --nocapture
```

Follow `badge.label()` from the application to the library. Open the trait implementation and check
callers in both workspace members. Follow `io::Result` into the standard library and expand
`twice!(3)`. Select `badges/accent` and compare the function selected before and after the change.

Insert `drop(badge);` before the method call and save. The original editor missed the compiler
error. Rust-analyzer published it separately from its empty response to the diagnostic request. QIWE
now notifies subscribed servers after saving and combines current published and requested
diagnostics. The documentation card shows `rustc [E0382]` on the moved value. Open **Problems** and
select its primary diagnostic. The cursor lands on the borrow. Restoring the valid source clears the
error. A click from the earlier report no longer moves the cursor. Run `formats_number` and verify
that Cargo filters out its sibling. Start LLDB on the application’s method call. Step into the
library and inspect the application’s caller frame.

### PHP acceptance

The editor follows the call in `BadgePreview.php` to the interface and lists two implementations.
From the installed `Badge` declaration, the dependency panel opens the application’s selected
package version and its source. A method call on PDO opens the extension’s stub. The initial check
read the package’s own manifest and missed the application lockfile. The reader now finds the
consuming project from Composer’s installed package records. It respects custom vendor directories
and the open workspace boundary.

The rename preview lists the interface, both implementations, and the caller. The test applies the
rename and runs only `testShortLabel` against the changed files. Xdebug stops on its assertion and
shows the local value `Ada`. One undo restores all four original sources.

Install PHP and Phpactor into a new test profile. Use PHP with Xdebug and configure the PHP Debug
adapter in that profile. Set `IWE_LANGUAGE_PACK_SOURCES` to the packages checkout and
`IWE_TEST_PHPUNIT_PHAR` to the PHPUnit 12 PHAR. The test copies the Composer fixture to a temporary
directory. Composer installs its dependency from a local repository. Run `cargo test --locked --bin
qiwe installed_composer_workspace_renames_the_contract_runs_one_test_and_stops_in_xdebug --
--ignored --nocapture`.

### Compare Composer requirements with the project interpreter

Open the official `php-platform` fixture with the installed PHP package. The fixture uses Composer
platform overrides to lock its requirements. Its PHP version exceeds the installed interpreter. The
project also requires PDO and a deliberately unavailable extension. On macOS and Linux, the editor
showed the real interpreter's executable and version, the incompatible PHP requirement, the missing
extension and the compatible PDO extension. The check executes the reported interpreter to verify
its version. English, Russian and Spanish rendered all three statuses.

```sh
cargo test --locked --bin qiwe composer_panel_distinguishes -- --ignored
```

### Check PHP drafts with project tools

Copy the official `tests/projects/php-quality` and `tests/projects/psalm` fixtures. Run `composer
install --no-scripts --no-plugins` in each copy. Use an isolated profile with PHP, Phpactor and
Psalm installed. Set `QIWE_TEST_PHP_QUALITY_PROJECT` and `QIWE_TEST_PSALM_PROJECT` to the respective
copies.

```sh
cargo test --locked --bin qiwe php_project_tools_check_the_draft_and_format_it_with_the_project_rules -- --ignored
cargo test --locked --bin qiwe psalm_checks_each_unsaved_revision_with_the_projects_installed_analyzer -- --ignored
```

On macOS, PHPStan reported an incorrect return type at its exact line in the edited draft. PHPCS and
PHP-CS-Fixer reported the configured style issues. Formatting fixed the spacing and preserved the
expression. Undo restored the draft. A separate project used its own Psalm installation. The editor
reported the return error on two different lines after successive edits and cleared it after
correction. Both checks verified the original file contents on disk.

### Follow Laravel views and routes

Install the Laravel and PHP packages. Open the directory containing `artisan`. In the macOS editor
check, **Go to Definition** opens the included Blade partial from `@include('shop.price')`. From
`route('shop.show')`, the same command opens the named route. Back restores each starting position.
The route's `view('shop.detail')` call reopens the template.

```sh
cargo test --locked --bin qiwe installed_laravel_opens_blade_includes_and_named_routes_from_the_editor -- --ignored
```

### Follow Symfony services, templates and routes

Install the PHP and Symfony packages. Open `tests/projects/symfony` from the official package
repository. In `ShopController.php`, follow `shop.badge` to its declaration in the imported service
configuration. Follow `shop/detail.html.twig` to the template. Its parent, namespaced include and
two routes each open a distinct declaration. The attribute route combines the import prefix, class
prefix and method name. Back restores the starting file and cursor after each jump.

Use the fixture path as `QIWE_TEST_SYMFONY_PROJECT`. Run `cargo test --locked --bin qiwe
installed_symfony_opens_templates_services_and_routes_from_the_editor -- --ignored` with the
verified packages installed. To compare against the framework, install TwigBundle in a Symfony 7.4
skeleton. Copy the fixture's `config`, `src`, `templates` and `design` directories over the
skeleton. Request `/shop` from the kernel. The response includes the badge and a link to `/offers`.
The macOS and Linux editor checks opened all six declarations. The Linux desktop also opened the
namespaced template through Control+B. The package resolves source declarations with local YAML
configuration. Dynamic loaders and generated names require runtime information.

### Call hierarchy

The macOS editor opened the caller of `bridge` in TypeScript, JavaScript, Rust, Go, and PHP.
Exploring the caller showed an empty list. Returning to `bridge` and switching direction showed both
calls to `leaf` in another file. Opening the second call placed the cursor after a Unicode comment.
Back restored the original function. The check used installed packages and the focused editor
shortcut. PHPantom 1.1.0 provided PHP call hierarchy. The tested Intelephense and Phpactor sessions
did not advertise that operation.

Use a checkout that meets the package's minimum editor version. From the packages checkout, create a
new test profile with `tools/check_frontend_install.py --editor EDITOR --target TARGET --packages
rust go typescript php phpantom --profile PROFILE`. Set `IWE_DATA_DIR` to that profile in the editor
checkout. Put the five language servers and project toolchains on PATH. Run `cargo test --locked
--bin qiwe installed_packages_browse_callers_callees_and_open_the_second_call -- --ignored
--nocapture`.

## Highlighting

| Language   | Fixture and action                                                | Starting evidence                                                                           | Development check                                                                                               |
| ---------- | ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| Rust       | Read a trait, a structure, a lifetime, and a macro call.          | The grammar identified the trait and structure. The palette had no matching type roles.     | The editor worker assigns separate ranges to the type, lifetime, parameter, and macro call.                     |
| PHP        | Read a namespace, interface, and method after an opening PHP tag. | The lexical grammar classified names incorrectly when declarations shared the opening line. | The PHP parse tree supplies their roles. The server's document symbols identify the class declaration.          |
| Go         | Read a type, interface method, field, and receiver declaration.   | The palette assigned the function color to a type name.                                     | The editor worker distinguishes type, function, and field ranges. The Go profile enables gopls semantic tokens. |
| TypeScript | Open a class declaration in a project with `tsconfig.json`.       | Earlier checks covered editable TSX, navigation, and highlighted documentation.             | The TypeScript service identifies the class name at its source range.                                           |
| JavaScript | Open the same declaration with `jsconfig.json`.                   | Earlier frontend checks covered JavaScript with JSDoc.                                      | The TypeScript service identifies the class name in the JavaScript document.                                    |

The server integration test uses installed executables and loads the official package profiles. Run
it with a disposable QIWE data directory and the official package checkout. Set
`IWE_LANGUAGE_PACK_SOURCES` to the checkout and run these commands from the editor repository.

```sh
cargo test --locked --bin qiwe rust_php_and_go_declarations_keep_distinct_roles_in_the_editable_buffer
cargo test --locked --bin qiwe official_servers_highlight_types_in_open_buffers -- --ignored --nocapture
cargo test --locked --bin qiwe installed_servers_complete_project_documents -- --ignored --nocapture
```

On macOS, all five server integrations returned the expected type range. Intelephense did not
advertise semantic tokens. Its document symbols returned the PHP class name. The tests checked the
editable widget's spans separately from the language servers.

The macOS application rendered standalone Rust, PHP, Go, TypeScript, and JavaScript samples in both
QIWE themes. Each run used a separate temporary profile. The snapshots show grammar colors before
any optional language package activates.

The store installation test signed local copies of the four official profiles with a temporary test
key. It installed the packages and verified project disable, re-enable, and registry reload. The
macOS editor also rendered samples using these installed profiles. The Rust outline displayed the
trait method below its trait and the implementation method below its implementation.

Open **Settings → Code** and select a language under **Syntax highlighting**. The sample uses the
current code font, size, line height, and theme. Changing the language leaves the editor tab and
project preferences intact. The unresolved call has an underline in both appearance variants. The
TypeScript and JavaScript grammars identify methods, class fields, and component names before the
server starts. Lowercase intrinsic JSX tags keep their markup styling. Tagged CSS from Emotion and
styled-components uses stylesheet colors. Expressions inside interpolations keep their host language
colors. A test removes the library import and checks that the template returns to ordinary string
styling.

```sh
cargo test --locked --bin qiwe every_language_uses_the_active_palette_and_marks_the_exact_error
cargo test --locked --bin qiwe typescript_separates_type_and_value_positions_before_the_server_starts
cargo test --locked --bin qiwe javascript_keeps_methods_private_fields_and_jsx_components_distinct
```

### Contrast on source selections and changed words

The original dark QIWE palette gave comments a 2.09:1 contrast ratio on selected rows. Comments
reached only 1.61:1 on highlighted additions. The updated palette raises those two ratios above
4.5:1. The automated test blends each word highlight with its row background. It checks every syntax
role against each result. The lowest ratio across those surfaces and both bundled themes is 4.53:1.

```sh
cargo test --locked --bin qiwe syntax_colors_remain_readable_on_source_selections_and_diff_rows
```

### Names with different roles

The Go project check follows `fmt` through a nested block. A local variable shadows the package
inside the block. After the block, the same name again has the namespace color. The Rust check
follows a mutable binding through declaration, assignment, and read. Its enum variant retains the
constant role.

In TypeScript and JavaScript, the server reports methods as `member` and fields as `property`. The
project check distinguishes both from a parameter with the same name. It also checks a read-only
variable. The PHP grammar check distinguishes a property, a method parameter, a named argument, and
unrelated local variables in other scopes.

```sh
cargo test --locked --bin qiwe project_servers_distinguish_shadowing_and_member_roles -- --ignored
cargo test --locked --bin qiwe identical_php_names_follow_their_source_range_and_function_scope
```

### Symbol navigation

Open a call and use Go to Definition. Check the first visible row in the same file and another tab.
The row should show the complete declaration. Near the end of a file, check that the last
declaration stays visible. Back should restore the row and cursor from before the jump.

On macOS, Command+B on the call in `caller.ts` opened `declaration.ts`. Its first visible row showed
the complete `showBadge` declaration on line 74.

```sh
cargo test --locked --bin qiwe declaration_jumps_align_at_the_top_and_history_restores_the_previous_viewport
```

The installed language servers returned a file outline and a project symbol for each sample. The
server integration test checks both ends of the name `Badge`. The PHP and TypeScript project indexes
returned the entire class. QIWE requests the target file's outline to locate its name. The
JavaScript project required the same refinement.

The focused editor test opens the TypeScript outline with the configured shortcut. It filters to the
method `draw` and selects it with Enter. Project search opens `Badge` in a closed file. Back
restores the cursor to `draw`. Run the test with the official TypeScript profile and server.

```sh
cargo test --locked --bin qiwe file_structure_and_project_symbol_search_open_the_exact_declaration -- --ignored
```

### First visible Rust block

The benchmark opens 6,000 generated Rust lines with 3,000 structures and 3,000 implementations. It
measures the first 16 lines returned by the editable widget's worker. The first sample includes
grammar initialization. The remaining twenty samples reuse the loaded grammar.

| Worker arrangement                  | Cold     | Median   | 95th percentile |
| ----------------------------------- | -------- | -------- | --------------- |
| Parse all declarations before lines | 273.2 ms | 182.3 ms | 188.9 ms        |
| Parse declarations independently    | 70.0 ms  | 1.5 ms   | 1.6 ms          |

Run this test alone in the macOS debug profile to reproduce the measurement. The benchmark excludes
window creation, screen presentation, and language server startup.

```sh
cargo test --locked --bin qiwe measure_first_visible_highlight_on_large_rust_buffer -- --ignored --nocapture
```

### Editor action timings

Run the ignored `measure_typescript_workspace_editor_actions` test with an isolated profile
containing the TypeScript package. The test creates a small project and a 32-package workspace. The
larger workspace has 1,026 TypeScript files. Both projects use the same declaration and caller. Each
run starts a new editor state and language server. Operating system file caches can stay warm.

Build the test binary with `cargo test --locked --bin qiwe --no-run`. Copy both test binaries into
the same small directory. Pass each copied path to the sampler on macOS or Linux. On macOS, initial
font setup can scan the executable directory while loading the system locale.

```sh
python3 .github/scripts/measure-language-editor.py /path/to/qiwe-test-binary measurements.json
```

The sampler runs each project twenty times. Each run opens the file and follows the first
declaration. It then exercises five rounds of editing, completion, documentation, navigation, and
find usages. The first round warms each action. The other four rounds contribute eighty samples per
project. Each action checks its actual result.

Cold file time includes project selection, package activation, and opening the editable document.
Cold semantic time also includes the first successful cross-file declaration request. Input time
measures updating the editable buffer. Display presentation and time spent typing are outside the
measurement. The sampler records resident memory and process counts every 100 milliseconds. It
counts the editor test process and its descendants. Shared pages can count once per process.

The comparison used macOS 27.2, Apple M1 Max, 64 GiB of system memory, and Rust 1.90.0 debug builds.
Both binaries used the same installed TypeScript package 0.1.0, Node.js 24.15.0, and
typescript-language-server 6.1.0. The reference build came from `271d5e7`.

Values below show the median and 95th percentile. Times use milliseconds. Memory uses MiB. The
sampler counts the test process and its language server descendants.

| Action                            | Small reference | Small candidate | Monorepo reference | Monorepo candidate |
| --------------------------------- | --------------- | --------------- | ------------------ | ------------------ |
| Open editor and file              | 77.36 / 78.44   | 75.38 / 77.41   | 74.09 / 74.62      | 73.83 / 74.90      |
| Open and follow first declaration | 423.71 / 431.87 | 418.54 / 425.72 | 593.04 / 646.42    | 591.82 / 596.35    |
| Input                             | 0.03 / 0.06     | 0.03 / 0.07     | 0.06 / 0.06        | 0.06 / 0.07        |
| Completion                        | 2.12 / 2.54     | 2.00 / 2.65     | 2.42 / 2.86        | 2.43 / 2.83        |
| Documentation                     | 0.88 / 1.18     | 0.75 / 1.08     | 0.86 / 1.25        | 0.87 / 1.05        |
| Go to declaration                 | 0.94 / 1.18     | 0.86 / 1.11     | 0.91 / 1.19        | 0.92 / 1.09        |
| Find usages                       | 5.61 / 6.21     | 5.73 / 6.50     | 420.58 / 442.13    | 419.85 / 443.42    |
| Sampled peak memory               | 502.52 / 504.48 | 505.75 / 509.11 | 777.80 / 781.81    | 784.62 / 787.56    |

The highest sampled memory totals were 510 MiB for the small project and 788 MiB for the monorepo.
Both builds reached four processes. The limits were set from the reference measurements before
testing the candidate. Each time limit includes 25% headroom or a minimum allowance for scheduling
variation. The memory allowance uses 25% or 32 MiB. The process limit equals the reference maximum.
Run the sampler with `--limits docs/language-performance-limits.json` to check these limits. The
[limits file](language-performance-limits.json) uses microseconds and KiB.

The Linux editor also opened a Rust workspace with 12,000 calls in a sibling module. Ctrl+B on the
declaration showed the search status. Escape cancelled the search. The editor accepted keyboard
input immediately afterward and saved the new line without another click.

## Project and tool checks

| Project                   | Action                                                                                 | Evidence                                                                                                              |
| ------------------------- | -------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Rust                      | Open `app/src/main.rs` in the official Cargo workspace. Follow `Badge` to the library. | The real server opened `badges/src/badge.rs` through the library's re-export. The `formats_number` Cargo test passed. |
| Go                        | Complete `fmt.Pr` and select `Println`.                                                | The existing compatibility test failed with system Go 1.22.0. It passed with Go 1.27.4 and gopls 0.24.0.              |
| PHP                       | Complete an instance method in an open PHP file.                                       | The existing service integration returned `greet`.                                                                    |
| TypeScript and JavaScript | Complete a string method in each file.                                                 | Both real server requests returned `toUpperCase`.                                                                     |

The completion check also covers Rust's `String::len`. These checks exercise the service through
QIWE. The checks below exercise the dependency browser separately.

### Complete a project symbol and read its documentation

In the TypeScript fixture, open **Parameter information** after the first argument of `badge(1)`.
Type a comma. The card identifies the second parameter. Move back across the comma to restore the
first parameter. Scroll the editor and check that the same card stays open. Move past the call to
close it. The macOS and Linux editor tests exercise these actions on unsaved text.

```sh
cargo test --locked --bin qiwe parameter_card_tracks_comma_and_cursor_motion_with_unsaved_arguments -- --ignored
```

The five-language editor test starts with a partially typed project method or function. Open the
completion list, accept the matching project symbol, and open its documentation at the use site. The
card must include the declaration's comment. Close it and undo the completion. One undo must restore
the exact original file. This check uses separate JavaScript and TypeScript projects.

```sh
cargo test --locked --bin qiwe editor_completes_and_documents_a_project_symbol_in_each_language -- --ignored
```

Rust can initially offer local names while rust-analyzer still loads the workspace. QIWE waits for
its project status before requesting documentation. PHP retries an empty hover when the server
finishes its first index.

### Dependency navigation

The Cargo reader test creates a workspace with seven target kinds. It compares each displayed entry
point with the source path reported by Cargo. A feature-gated example stays visible with either
feature selection. The macOS editor check changes the project's Cargo features while browsing a
dependency. It verifies the active feature and opens the library from its localized target button.

```sh
cargo test --locked --bin qiwe dependency_panel_follows_resolved_cargo_source -- --ignored
```

The macOS editor test invokes **Show package for symbol** with the cursor on each import. It clicks
**Open source** and uses Back to restore the caller's file and exact cursor. Each row uses the real
language server and project reader.

| Import in the fixture                        | Selected package       | Source opened by the editor                                   |
| -------------------------------------------- | ---------------------- | ------------------------------------------------------------- |
| Rust `Badge` in `app/src/main.rs`            | `badges`               | Cargo library target                                          |
| PHP `BadgeKit\Badge` in `src/ShortLabel.php` | `fixture/badges`       | Installed Composer library                                    |
| Go `example.test/profile` in `cmd/main.go`   | `example.test/profile` | Go workspace module                                           |
| TypeScript `badge` in `app.ts`               | `fixture-badge`        | Installed JavaScript implementation                           |
| JavaScript `badge` in `app.js`               | `fixture-badge`        | Installed JavaScript implementation                           |
| Rust `std::io` in `app/src/main.rs`          | `std`                  | Standard library from the selected Rust toolchain             |
| Go `embed` in `cmd/assets.go`                | `embed`                | Standard package from the selected Go toolchain               |
| PHP `PDO` in `src/Storage.php`               | `ext-pdo`              | PDO API stub supplied by the active Intelephense installation |

Rust initially returned no declaration during workspace loading. QIWE now listens for its
[project status notifications](https://rust-analyzer.github.io/book/contributing/lsp-extensions.html#server-status).
Intelephense initially returned an empty result before starting its index. After indexing, it
identified both the local Composer path repository and the installed copy. Both locations belong to
the same package.

Set `IWE_LANGUAGE_PACK_FIXTURES` to the prepared project directory. Set `IWE_LANGUAGE_ADAPTER` to
the built navigation executable. The dependency tests also use `IWE_LANGUAGE_PACK_SOURCES`.

```sh
cargo test --locked --bin qiwe symbol_package_shortcut_uses_the_definition_in_the_consuming_module -- --ignored
cargo test --locked --bin qiwe dependency_panel_follows_resolved_cargo_source_and_returns_to_its_caller -- --ignored
```

The Cargo panel test opens the specific package entry in `Cargo.lock`. The Composer reader test
compares the installed and locked versions in a minified lockfile containing Unicode. The Go reader
test checks local replacements in workspace and single-module mode. The npm reader test resolves two
versions from different consumers. It also checks a missing optional peer dependency. The store test
verified installation, disable, re-enable, and reload for all four signed packages.

### Add, update, and remove a package

The macOS editor tests used locally signed Rust, Go, PHP, and TypeScript packages installed through
the store. Each test chose a workspace member, opened **Add dependency** from the keyboard, and
cancelled the first review. It then approved the addition, selected another version, and removed the
package. After each command, the check inspected the changed files and the refreshed graph.

| Project manager             | Verified behavior                                                                                                          |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Cargo                       | Opened a new workspace without creating its lockfile. Added itoa, selected 1.0.18, and removed it from the first member.   |
| Go                          | Added a local replacement at v1.0.0. Updated the explicit indirect requirement to v1.1.0 and removed it.                   |
| Composer                    | Resolved a local metapackage, selected another allowed version, and removed the requirement.                               |
| npm, pnpm 9.15.1, Bun 1.4.5 | Changed the dependency of one application twice. The other application kept its original manifest.                         |
| Yarn 4.9.1 with Plug'n'Play | Opened the installed ZIP package's JavaScript source read-only. Reported Yarn's formatting change in the sibling manifest. |

Prepare a fresh test profile with the official packaging repository’s
`tools/check_frontend_install.py`. Select the four packages named above. Put their package managers
on PATH. Cargo needs access to itoa 1.0.18 and 1.0.19. The other tests create local dependencies.

```sh
cargo test --locked --bin qiwe app::dependencies::management::tests::installed_ -- --ignored --nocapture --test-threads=1
```

A Linux desktop run opened a new Cargo project and selected **Dependencies**. Tab and Enter opened
the form, reviewed `cargo add itoa@1.0.19`, and confirmed the command. The application displayed the
manifest and lockfile changes. Closing the result showed itoa 1.0.19 under direct dependencies. A
separate regression check changes a lockfile after review and verifies preservation of that change.

### Rename a symbol in two files

The editor test opens one declaration. The second file contains a call and stays closed. It invokes
Rename from the editor, inspects the preview, applies the change, and checks both files on disk. One
Undo restores both originals. Redo changes both files again.

Select the caller in the file list to read the original call and the proposed replacement. For
TypeScript and JavaScript, select **Next** to inspect the call after reviewing its import. The
preview shows line numbers, syntax colors, and an underline for each changed range.

On Linux, the native window showed three files for **Move to a new file**. Selecting the consumer
showed the import before and after the move. Applying changed the import and created the target. One
Undo restored the original import and removed the new file.

| Source          | Declaration            | Project tools                               |
| --------------- | ---------------------- | ------------------------------------------- |
| `label.ts`      | `describeBadge`        | TypeScript Language Server                  |
| `label.js`      | `describeBadge`        | TypeScript Language Server with `checkJs`   |
| `src/label.rs`  | `describe_badge`       | rust-analyzer in a Cargo library            |
| `label.go`      | `DescribeBadge`        | gopls in a Go module                        |
| `src/Label.php` | `Label::describeBadge` | Phpactor 2026.11.22.0 in a Composer project |

The first Rust attempt reached the server while it was loading the crate. QIWE now waits for the
project before requesting a rename. gopls and Phpactor returned version zero for the closed caller.
QIWE checks open versions and validates the previous spelling and disk snapshot of closed files.

The PHP navigation check opens `BadgePreview.php`. Go to Definition on `$formatter->label` opens the
interface. Go to Implementation lists `ShortLabel.php` and `LongLabel.php`. Choosing either and
going back returns to the interface. The definition shortcut there lists the original call.

```sh
cargo test --locked --bin qiwe language_project_rename_previews_applies_undoes_and_redoes_both_files -- --ignored
cargo test --locked --bin qiwe composer_method_call_opens_its_contract_implementations_and_call_site -- --ignored
```

### Move a source file and update its imports

In separate TypeScript and JavaScript projects, move `core/badge` to `src/label`. The module imports
a sibling named `unit`. A page under `src` imports the original module. Cancel the preview and
confirm that both files keep their original contents. Repeat the move. The editor updates the moved
module's import to `../core/unit` and the page import to `./label`. Undo from the moved tab restores
the path and both imports. Redo reapplies the complete change.

The Rust check renames `src/badge.rs` to `src/label.rs` in the same directory. After Cargo analysis,
rust-analyzer supplies edits for the module declaration and the qualified call. The transactional
editor test checks cancellation, application, undo, and redo in all three projects.

On Linux, the **Rename** command in the project tree renamed `badge.ts` to `label.ts`. The visible
page imported `./label`. Physical Ctrl+Z and Ctrl+Shift+Z restored both states from the importing
page. Storage tests also interrupt the move and create conflicting files.

```sh
cargo test --locked --bin qiwe moving_a_source_file_updates_its_imports_and_consumers_and_undoes_both -- --ignored
```

### Move a declaration into a new file

Open a TypeScript function, JavaScript function or React component declaration in a TSX source. From
**Code actions**, choose **Move to a new file**. In Go, choose **Extract declarations to new file**.
The preview identifies the added file. Cancel and confirm that the directory and consumers keep
their original contents. Repeat and apply. TypeScript updates consumers, including a JSX component
use. Go keeps callers in the same package. Open the added file and select Undo. The editor closes
the added file and restores the original declarations. Redo from the original file restores the
complete edit.

On macOS and Linux all four projects passed their compiler or Go tests after the move. The Linux
desktop preview listed the added TypeScript file and two edited files. Applying updated the import.
Control+Z restored it. Separate storage tests exercise collisions, partial writes, interruption
recovery, and undo after an external edit.

```sh
cargo test --locked --bin qiwe moving_declarations_creates_files_only_after_review_and_undo_removes_them -- --ignored
```

### Two Next.js versions in a pnpm workspace

Install the packages in the official `pnpm-versions` fixture with pnpm 9.15.1. In each application,
select `next/script` inside its import. Run **Show package for symbol** and open the lock entry. The
first application opened Next.js 14.2.31 at line 694. The second opened Next.js 15.3.1 at line 719.
Back returned to the corresponding TypeScript import. An adapter test checks both versions after
removing the installation.

```sh
cargo test --locked --bin qiwe dependency_panel_opens_the_pnpm_snapshot_of_each_next_import -- --ignored
```

### Embedded resources

The Rust server returned no definition for the fixture's `include_str!` and `include_bytes!`
arguments. QIWE now checks the macro syntax and opens the existing file relative to its source. Raw
string paths retain spaces, Unicode, and literal fragment characters.

The Go server returned the first file for `//go:embed assets/*.txt`. QIWE asks the project's Go
toolchain for every file in the selected pattern. The query uses a temporary filesystem overlay. The
original package stays on disk throughout the query. The normal definition chooser lists the
results. A quoted path containing a space opens directly.

The cgo fixture compiles a call to C from Go. On the quoted header path, gopls reported no
definition. QIWE opens the matching project header from a preamble attached to the C import. The
shortcut check opens the header and returns to the same character in the Go file. On Linux, Ctrl+B
opened the header and Ctrl+[ restored the Go caller in the running editor. See the
[Go cgo preamble rules](https://pkg.go.dev/cmd/cgo#hdr-Using_cgo_with_the_go_command).

The focused editor test invokes the definition shortcut on a Rust SVG path and a Go glob. It checks
both Go choices, opens the second file, and returns to the original cursor.

```sh
cargo test --locked --bin qiwe definition_shortcut_opens_rust_includes_and_selects_go_embed_files -- --ignored
```

### TypeScript calls a native Node.js addon

Copy the official `tests/projects/native-node` fixture under `IWE_LANGUAGE_PACK_FIXTURES`. Install
its dependencies in that copy with `npm install --ignore-scripts`. Run `node_modules/.bin/tsc` and
`node image.mts` with Node.js 24. The example creates a two-pixel PNG. It reads the image dimensions
and checks that Node loaded sharp's native binary.

With the TypeScript package installed, open `image.mts` and place the cursor on `metadata()`. Read
the documentation, open the method declaration in sharp's types, and return to the caller. **Show
package for symbol** identifies sharp 0.34.5. Run the editor check with the same profile.

```sh
cargo test --locked --bin qiwe installed_typescript_opens_a_native_addons_typed_boundary -- --ignored
```

### Run an individual project test

Open a test body in a local project with its language package enabled. Open the editor menu and
choose **Run test or target at cursor**. You can also search for this action or use the shortcut
under **Settings → Shortcuts**. The editor saves open project drafts, runs the selected test, and
shows its duration and output. Choose **Run again** after changing an assertion. **Open failing
line** returns to the assertion when the tool provides a source location.

The integration check creates a second failing test alongside the selected test. The first run must
pass. The second run changes the selected test and must fail at the edited line.

```sh
cargo test --locked --bin qiwe editor_runs_one_test_saves_drafts_and_reruns_failures -- --ignored
```

For the Rust and Go integration, set `IWE_LANGUAGE_PACK_SOURCES` to the official packages checkout.
Set `IWE_LANGUAGE_ADAPTER` to its built navigation executable.

Rust supplies the test target, qualified name, toolchain, and arguments through
[rust-analyzer runnables](https://rust-analyzer.github.io/book/contributing/lsp-extensions.html).
The Go package enables [gopls test code lenses](https://go.dev/gopls/codelenses). The Go fixture
selects a named subtest with spaces and punctuation. Its similarly named sibling fails if selected.

For TypeScript, JavaScript, and PHP, copy the official packages’ `tests/runners` directory to a
temporary directory. Run `pnpm install` under `node` and `composer install` under `php`. Set
`IWE_TEST_RUNNER_PROJECTS` to the copied directory. Run the editor check below.

```sh
cargo test --locked --bin qiwe command_search_runs_individual_typescript_javascript_and_php_tests -- --ignored
cargo test --locked --bin qiwe stopping_a_test_also_stops_the_test_executable -- --ignored
```

| File                  | Test tool | Selected test                                                |
| --------------------- | --------- | ------------------------------------------------------------ |
| `badge.test.ts`       | Vitest    | The nested case on its declaration line                      |
| `badge.test.mjs`      | Node.js   | The named case in the selected file                          |
| `tests/BadgeTest.php` | PHPUnit   | `testLabel`, alongside a separate `testLabelExtended` method |

The editor reads the tool’s report to confirm a selected test ran. A command that succeeds after
selecting zero tests has a separate result. Closing or stopping an active run cancels its process
group. The Cargo cancellation test verifies that the child test executable stops too.

### Run a Pest case or one named PHP data set

Copy `tests/projects/pest` from the official packages. Run `composer install --no-scripts` inside
the copy. Set `QIWE_TEST_PEST_PROJECT` to the copy. Use an isolated profile with the signed PHP
package installed. Run **Run test or target at cursor** inside `it('keeps a label', ...)`. Both data
sets pass. Place the cursor on the `long.+[x]` key and repeat. Only the selected case runs. In
`UnitLabelTest.php`, select the same key inside the PHPUnit `TestWith` attribute. The macOS editor
verified the exact names and counts in Pest 4 and PHPUnit 12. Both files have an independently
failing sibling case.

```sh
cargo test --locked --bin qiwe php_editor_runs_the_selected_pest_case_and_named_phpunit_or_pest_data_set -- --ignored
```

### Run a Rust documentation test and a Cargo example

Open the official `rust-targets` fixture. Enable the Cargo feature `bright`. Use **Run test or
target at cursor** inside the first documentation block. The selected block passes and the sibling
block deliberately fails when selected. A third block verifies an expected compiler error. Running
`examples/badge.rs` prints `Badge bright`. These checks passed in the macOS and Linux editors with
the installed Rust package and rust-analyzer.

```sh
cargo test --locked --bin qiwe cargo_runs_the_selected_documentation_block -- --ignored
```

### Run Go benchmarks, package tests, the race detector and fuzzing

Open `tests/projects/go-modes/modes_test.go` with the signed Go package. Run `BenchmarkLabel` at the
cursor and read its measured time per operation. Run `TestLabel`. Its log reports the race
detector's state. Choose **Check for data races**. The build tag confirms the detector is active.
**Run again** repeats that mode. Choose **Run package tests** and find the sibling test's output.
Run `FuzzLabel` to execute its seeds. Choose **Fuzz for 10 seconds** to generate additional inputs.
The macOS and Linux editors completed all four checks with Go 1.27.4.

Set `QIWE_TEST_GO_MODES_PROJECT` to the fixture directory. Make Go, gopls and the platform's C
compiler available.

```sh
cargo test --locked --bin qiwe go_editor_runs_benchmarks_package_fuzz_and_race_checks -- --ignored
```

### Debug to a Rust or Go source line

The editor test compiles two local programs with debug information. Each program calls a function
with a local variable. It opens the source and chooses **Debug to cursor** from the editor menu. It
checks the confirmed breakpoint, source location, call stack, local variable, watch expression,
step, and normal exit.

Set `IWE_LANGUAGE_PACK_SOURCES` to the packages checkout. Make `rustc`, `go`, `dlv`, and `lldb-dap`
available. On macOS, QIWE also checks Xcode for LLDB.

```sh
cargo test --locked --bin qiwe project_debugger_stops_inspects_steps_and_finishes_from_the_editor -- --ignored
cargo test --locked --bin qiwe debugger_stops_in_the_selected_go_subtest_goroutine -- --ignored
```

The Rust run uses the standard input and output of the
[LLDB adapter](https://lldb.llvm.org/use/lldbdap.html). The Go run opens the local port reported by
[Delve](https://github.com/go-delve/delve/blob/master/Documentation/usage/dlv_dap.md).

### Build and run the selected configuration

On macOS and Linux, the four installed language packages built and ran five projects from their
source menus. Each project used a working folder containing a space, one argument containing a
space, and an environment variable. Each program read a file relative to its working folder. QIWE
masked the configured environment value in captured output.

| Project    | Build result                                    | Run result                                              |
| ---------- | ----------------------------------------------- | ------------------------------------------------------- |
| Rust       | Cargo built a binary requiring a named feature. | The configured binary read its argument and input file. |
| Go         | Go built the package with a selected build tag. | The selected package ran with the same tag.             |
| PHP        | Composer generated the project autoloader.      | PHP ran the configured script.                          |
| JavaScript | The npm build script generated a runnable file. | Node.js ran the generated JavaScript.                   |
| TypeScript | The npm build script compiled TypeScript.       | Node.js ran the emitted JavaScript.                     |

The debugger checks also ran each CLI configuration before debugging it. These checks covered all
five languages on macOS, including a named Go subtest and compiled TypeScript with source maps.

```sh
cargo test --locked --bin qiwe signed_profiles_build_and_run -- --ignored --nocapture
```

### Debug a PHP script and a web request

The PHP editor check uses the published PHP Debug adapter and a real Xdebug extension. It exercises
two launches. The CLI launch runs the selected script. The web launch sends an HTTP request to a
local PHP server using a separate source directory. The editor maps the server file to the workspace
and stops on the selected line. Both checks inspect local variables and follow a watch expression as
its value changes.

Configure the adapter as described in the
[language guide](language-servers.md#debug-php-scripts-and-web-requests). Set `IWE_XDEBUG_EXTENSION`
when the test interpreter requires an explicit extension path.

```sh
cargo test --locked --bin qiwe editor_steps_through_php_cli_and_a_mapped_web_request -- --ignored
```

### Debug separate JavaScript and compiled TypeScript projects

The Node.js editor check runs a JavaScript file directly. It compiles a separate TypeScript project
with source maps. Each launch stops before an increment and watches the value change from five to
six. The TypeScript check also verifies the original file and line returned by the debugger. Install
the standalone adapter as described in the
[language guide](language-servers.md#debug-javascript-and-compiled-typescript). Set `IWE_TEST_TSC`
to the TypeScript package's `bin/tsc` script.

```sh
cargo test --locked --bin qiwe editor_steps_through_javascript_and_compiled_typescript_source_maps -- --ignored
```

### Expand a Rust macro

Open a Cargo library containing a local `macro_rules!` declaration. Choose **Expand macro** on an
invocation. The card shows the expansion at that call. Move the cursor to an ordinary function name
and repeat. QIWE reports that the cursor needs a macro call.

```sh
cargo test --locked --bin qiwe editor_expands_a_workspace_macro_with_the_installed_rust_package -- --ignored
```

### Navigate between conditional implementations

The Rust fixture contains two workspace members. A feature selects the implementation behind a
public re-export. The Go fixture uses a two-module workspace with a local module replacement.
Opposite build tags select one of two files. Follow the same call before changing the selection,
after applying it, and after clearing it. Check the file opened by each jump.

On the emulated Linux guest, the first Rust definition was empty at eight seconds. The server
reported readiness at 12.7 seconds. QIWE now waits for the readiness notification and reports
pending analysis if the time limit expires. The complete Rust and Go switch test passed on Linux.

```sh
cargo test --locked --bin qiwe project_build_selections_switch_the_declaration_used_by_the_editor -- --ignored
cargo test --locked --bin qiwe cold_rust_project_reports_pending_and_can_resume_after_cancellation -- --ignored
```

### Go workspace acceptance

Copy the official `tests/projects/go` workspace into a temporary fixtures directory. Enable the Go
package in an isolated editor profile. Set `IWE_LANGUAGE_PACK_FIXTURES` to the fixtures directory.
Put the selected Go SDK, gopls, and Delve on the process search path.

Open `cmd/labels.go`. From `label.Text()`, visit the interface and choose its pointer-receiver
implementation. Return to the caller. Open both the local module import and the standard `strings`
package. In `profile/label_test.go`, run the short label subtest. Debug the same case and inspect
its local value in the selected goroutine. From `activeStyle`, follow `profile.Style` before
enabling the `expanded` build tag, after enabling it, and after clearing it.

```sh
cargo test --locked --bin qiwe go_workspace_navigation_subtest_debugger_and_build_tags_share_one_project -- --ignored
```

### Desktop platform checks

The macOS host ran the editor and the source-level debugger scenarios listed below. A Debian 12
x86_64 guest ran the Linux editor under Xvfb using the Vulkan backend. It opened `src/main.rs` and
displayed the Rust source. The Windows x86 and x64 jobs installed the editor, opened its native
window, and verified a second launch. Both jobs passed the debugger path regression tests.
[Installer and unit checks](https://github.com/qiwe-code/qiwe-code/actions/runs/47424852186)

Native Windows and Linux runners exercised definition shortcuts, the language server scenarios, and
project build and run actions using installed packages. These checks included conditional Node.js
exports, Rust traits, Go method sets, and PHPDoc declarations.
[Editor scenarios](https://github.com/qiwe-code/qiwe-code-packages/actions/runs/47424885504)

The Linux guest used x86 emulation on an ARM host. Cargo and Go ran the selected tests and opened
their failure locations. JavaScript, source-mapped TypeScript, and PHP stopped on their source
lines. PHP also stopped during an HTTP request. Rust macro expansion returned the selected call's
expansion. All five languages completed a project symbol and displayed its documentation. Undo
restored the original text in each project.

The emulated guest could not verify native Rust and Go breakpoints. Standalone LLDB 19 resolved the
Rust source breakpoint, then ran through it. The Delve subtest also finished without a stop.

### macOS debugger results

Each editor test opens a local source file and invokes the source menu. The following checks used
the official language profiles. The original Rust, Go, and PHP probes also exercised their debugger
protocols outside QIWE.

| Source     | Runtime and adapter                                                | Verified in QIWE                                                                      |
| ---------- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| Rust       | rustc 1.90.0 and Apple LLDB 2103.0.34.407                          | Stop at the source line, inspect frames and locals, step, and finish.                 |
| Go         | Go 1.27.4 and Delve 1.27.2                                         | Stop inside a function and watch its local variable change after a step.              |
| PHP        | PHP 8.4.7, Xdebug 3.5.3, and PHP Debug 1.40.2                      | Inspect CLI execution and a real web request with a separate server source directory. |
| JavaScript | Node.js 24.15.0 and JavaScript Debugger 1.140.1                    | Stop in the target Node.js process and follow its variable through a step.            |
| TypeScript | TypeScript 5.9.3, Node.js 24.15.0, and JavaScript Debugger 1.140.1 | Stop and step in the original TypeScript file using emitted source maps.              |
