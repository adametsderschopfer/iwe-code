# Frontend editor verification

## Reference environment

Native desktop checks ran on macOS on Apple Silicon. The package workspace also passed a Windows x64
GNU type check. Windows and Linux desktop runs remain unverified for these changes.

Run `make check` and `make build` in each checkout. The official package repository also provides
`python3 tools/check_frontend_install.py --editor ../iwe --target macos-aarch64`. This verifies
installation using disposable signatures. The local editor dependency audit completed with ten
warnings. RUSTSEC-2026-0253 affects `lru` 0.16.4 through the existing Iced graphics dependency
`cryoglyph`. The baseline lockfile already contained that version.

The first comparison uses macOS on Apple Silicon. The installed QIWE Code application reports
1.6.10. The editor checkout started at `2bc5dc4`. The official packages checkout started at
`831a9b5`. WebStorm reports 2025.1.1, build 251.25410.117. The attached reference screenshots do not
identify their WebStorm build. JetBrains online help may describe a newer release.

The CSS test project contains two source sheets, a local SVG, and an ignored output directory. Copy
the [package project](https://github.com/qiwe-code/qiwe-code-packages) from `tests/projects/css`.
For the output exclusion check, copy `src/theme.css` under `out/_next/static/`. Set the project
indent to two spaces in `.editorconfig`.

### Repeat the three original examples

1. Open `tests/projects/css/src/globals.css` from the package repository. Point at `box-sizing`,
   then at `border-box`. Press Control+Q on either token. The card explains the selected token.
   Escape closes the card.
2. Press Command+B on `--ui-primary` inside `var()`. The editor opens `src/theme.css`. Repeat on
   `--brand`. Choose the dark theme with Down and Enter. Use Command+[ twice to return. Windows and
   Linux use Ctrl+B and Ctrl+[.
3. Open `tests/projects/next` with its declared dependencies installed. Open
   `components/Resources.tsx`. Follow `next/script`, then its re-export. Read the documentation for
   `Props`. Follow `HTMLScriptElement` and choose its DOM declaration. Three backward jumps restore
   the original import.

Press Enter between the braces in `.card {}` with the same CSS configuration. The editor creates an
indented line and places the closing brace below it. Type one character to confirm the caret
position.

## First delivery at the start of the comparison

| Action                                 | Reference evidence and expected result                                                         | QIWE starting evidence                                                                                           | Follow-up                                                                     |
| -------------------------------------- | ---------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Press Enter in `.card {&#124;}`        | Native WebStorm produced three lines. The caret followed two spaces on the middle line.        | Native QIWE 1.6.10 produced two lines. The next typed character appeared before the closing brace at column one. | Repeat with the development build, including undo and redo.                   |
| Point at `box-sizing`                  | The first screenshot shows property documentation, syntax and values.                          | Code connected ordinary hover to diagnostics. Modified hover looked for definitions.                             | Exercise both hover and keyboard documentation.                               |
| Point at `border-box`                  | The value describes how the specified width includes padding and borders.                      | The installed CSS server returned property documentation for both the property and value.                        | Check contextual value descriptions and keyboard dismissal.                   |
| Open `--ui-primary` from `globals.css` | The second screenshot shows declaration selection. The project source should open at its name. | The installed server returned no definition, even with both sheets open.                                         | Check keyboard and modified click against one and two source declarations.    |
| Open the path in `@import`             | Open the corresponding local stylesheet.                                                       | The server returned a document link and no definition.                                                           | Exercise the existing definition shortcut, then follow `url()` to the SVG.    |
| Display a variable color               | An unconditional source can supply a color. Conditional declarations need context.             | The original picker matched literal color ranges.                                                                | Change an unsaved token in another tab. Inspect chains, fallbacks and cycles. |
| Return from a definition               | Restore the original file, caret and viewport.                                                 | Source inspection found no history command in the shortcut catalog.                                              | Verify repeated jumps, branching, keyboard selection and non-ASCII columns.   |
| Open an external declaration           | The third screenshot shows TypeScript, JSDoc, a deprecation notice and an external link.       | Existing definitions open a local path. Read-only tabs and ignored paths have separate handling.                 | Follow `next/script` to a nested type and back in the actual editor.          |

The server comparison used `vscode-langservers-extracted` 4.10.0 with `vscode-css-languageservice`
6.3.10. A successful protocol request establishes server behavior. Native checks use an isolated
QIWE workspace and disposable project files.

## Language coverage

### Verified development scenarios

- Native macOS input in the development build placed the next character after two spaces. The
  closing brace moved to its own line. In a nested CSS block with an unavailable language server,
  Enter preserved CRLF and inserted two tab characters. With the Russian layout active, Command+Z
  restored the original file bytes. Command+Shift+Z restored the indented block. Autosave wrote all
  three states without a manual save. The setup notice retained editor focus as diagnostics
  refreshed. The Iced regression also checks the restored selection after Undo and the resulting
  caret after Redo.
- Native pointer hover over `border-box` showed a value-specific explanation and syntax. Control+Q
  over `box-sizing` showed the property description, syntax and the MDN link.
- Command+B opened `src/theme.css` from `var(--ui-primary)` in `src/globals.css`. A second jump
  offered both `:root` and `[data-theme="dark"]` for `--brand`. Down and Enter selected the dark
  declaration. Two backward jumps returned to the original variable. The regression test covers
  forward jumps, Unicode positions and history branching.
- The CSS server returned local variable definitions and value completions for CSS, SCSS and Less.
  Astro Language Server 2.17.3 resolved the component and a frontmatter variable in Astro 5.18.2. It
  supplied CSS values inside the component. Tailwind CSS Language Server 0.16.0 supplied the project
  utility in both Tailwind CSS 3.4.17 and 4.3.5.
- Twelve Next.js checks passed through the native adapter or TypeScript server and the QIWE language
  service. They include App Router, Pages Router, aliases and installed package types. The Next.js
  15.3.1 fixture also passed TypeScript compilation and a production build.

### First iteration acceptance

| Goal                                                     | Verified result                                                                                                                                                                                                                                                                                                                                                | Reproducible check                                                                                                                                                           |
| -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 3.1–3.6, 3.8. Read CSS at the pointer or caret           | Property and value cards differed for `box-sizing`, `border-box`, and both uses of `auto`. The same fixture exercises `:focus-visible`, `::before`, `@media`, `outline`, `3px`, `solid`, `var()`, and its custom property. Unknown values kept their original spelling. Page Up, Page Down, Escape and subsequent typing reached the intended editor controls. | [Iced pointer and keyboard tests](../src/app/editor/documentation/tests.rs)                                                                                                  |
| 3.7. Keep documentation current                          | A later pointer target displaced the earlier response. An overlapping diagnostic appeared with the current documentation. Scrolling the target offscreen hid the card. Switching files discarded its response.                                                                                                                                                 | [Iced overlap, scroll and tab test](../src/app/editor/documentation/tests.rs)                                                                                                |
| 4.1–4.3, 4.5, 4.8, 4.10. Navigate and edit shared colors | Configured shortcuts and modified clicks reached the declaration. The chooser distinguished two selectors. Unsaved color changes updated the swatch. Renaming the imported file invalidated its old target. Separate actions edited one use or the shared declaration.                                                                                         | [Editor navigation and color tests](../src/app/editor/tests.rs) and [history tests](../src/app/editor/navigation_history/tests.rs)                                           |
| 4.4–4.7, 4.9. Resolve values and paths                   | Same-selector declarations honored order and `!important`. Checks covered nested fallbacks, cycles, missing tokens, `currentColor`, numeric lengths, package boundaries and excluded output. Local URLs resolved nested paths with literal or encoded spaces and fragments.                                                                                    | [CSS project tests](../src/infrastructure/language_server/css/tests.rs)                                                                                                      |
| 5.1–5.8. Enter and project indentation                   | Language fixtures exercised paired tokens, indentation-only syntax, comments, templates, selections and trailing text. The Iced regression preserved CRLF, the caret, the original selection, Undo and Redo. Tab and Enter use the same indentation settings.                                                                                                  | [Language fixtures](../src/domain/editor/indentation/tests.rs), [EditorConfig tests](../src/infrastructure/editor/tests.rs) and [keyboard tests](../src/app/editor/tests.rs) |

The [CSS editing integration test](../src/app/editor/indent/tests.rs) opened a real CRLF stylesheet
with its CSS package disabled. With the file's EditorConfig settings, Tab inserted one tab. Enter
created a nested line containing two tabs. Ordinary autosave wrote those exact bytes. After enabling
the CSS package, the explicit Format action reformatted another rule in the same file. The CSS,
Less, SCSS fallback and PostCSS profiles request formatting during server initialization.

For goal 5.9, Enter and Tab selected the highlighted completion. Enter in the declaration chooser
opened its selected location. The editor currently requests plain-text completions. Numbered snippet
stops have a separate entry in the editing comparison below.
[Completion tests](../src/app/editor/tests.rs) and
[definition tests](../src/app/editor/navigation_history/tests.rs).

The installed CSS server 4.10.0 used vscode-css-languageservice 6.3.10 during these checks. Both
packages identify their license as MIT. The editor renders their runtime documentation and preserves
its original links. The Iced test followed the rendered MDN link into the application’s URL-opening
command. The target resolves to the
[MDN property reference](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/box-sizing).

### Initial coverage audit

The following table records the initial audit. The action records below contain subsequent results.

| Scope                           | Evidence at the start                                                                                                                                               | Verification planned at the start                                                       |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| CSS, SCSS, Less                 | The existing CSS compatibility profile maps only `.css`. The real server completes `display` values and resolves local variables in all three new package fixtures. | Package activation, cross-file symbols, diagnostics, mixins, keyframes, and formatting. |
| Sass, Stylus, PostCSS           | The official catalog has no dedicated profile for these dialects.                                                                                                   | Indentation-based syntax, imports, mixins and configured directives.                    |
| CSS Modules and embedded styles | The documented embedded projection supports Markdown completion.                                                                                                    | JSX class binding, component styles, UTF-16 mapping and cross-file rename.              |
| Tailwind and CSS in JavaScript  | The catalog lists no Tailwind, styled-components or Emotion package.                                                                                                | Tailwind v3/v4, tagged templates, object styles and TypeScript interpolations.          |
| React Native and Unistyles      | TypeScript can supply project types. No mobile workflow has passed acceptance yet.                                                                                  | Mobile property types, theme navigation, variants, platform files and Expo.             |
| TypeScript and React            | Official fixtures define component, completion, references and diagnostics cases. The React package depends on TypeScript.                                          | Execute the fixtures and verify prop rename, automatic imports and CSS Modules.         |
| Next.js                         | The adapter documents static App Router literals in `app` and `src/app`.                                                                                            | Pages Router, dynamic segments, alias imports, declarations, and back navigation.       |
| Vue and Nuxt                    | Vue fixtures exercise component definitions, suggestions, references and diagnostics. Nuxt has no separate package.                                                 | Template bindings, props, events, scoped styles and Nuxt-generated imports.             |
| Angular                         | The official package targets an external Angular language server. Fixtures cover internal and external templates.                                                   | Inputs, outputs, signals, pipes, diagnostics and template or style navigation.          |
| Svelte and SvelteKit            | Svelte fixtures cover component uses, completion, references and diagnostics.                                                                                       | Runes, template scopes, scoped styles, route data and project aliases.                  |
| Astro                           | The catalog has no Astro profile. WebStorm documents an Astro plugin.                                                                                               | Frontmatter, imports, component props and style blocks.                                 |

Verify package versions separately from installed project dependencies. Package presence alone does
not exercise an editor action. Record each completed scenario with its exact fixture and test or
native result. Keep outstanding operations open until the corresponding verification passes.

## Extended comparison

### Find usages from a declaration

On macOS, Command+B opened a TSX component from its JSX tag. Pressing Command+B again listed three
uses: the import, the JSX tag and the re-export. Enter opened the selected source line. Back
restored the component declaration. The native check used the installed TypeScript and Next.js
profiles and project path aliases.

The opt-in test `declaration_shortcut_finds_python_class_and_svelte_component_uses` exercises the
same keyboard command with Pyright and Svelte Language Server. Pyright returned callers of a Python
class. Svelte Language Server 0.17.27 returned the import and component tag from the Svelte
component's script tag. For an exported prop in the same fixture, this server returned its local
template use. It omitted the attribute in the importing component.

### Framework navigation and diagnostic recovery

In the TypeScript fixture, Command+B on `@/badges` opened `src/badges/index.ts` through the
project's path alias. From the caller, the type-only export, default function and renamed named
export opened their original declarations. The four jumps restored the caller's caret on Back. Four
unknown replacements kept the caller open. Run the navigation test below using TypeScript 5.8.3 and
typescript-language-server 6.1.0.

The macOS Iced simulator sent Command+B to a focused editor. The application opened the real target
file. Command+[ returned to the original file and caret position. A second request used an unknown
name or missing route in the caller's unsaved buffer. Each project kept the caller open. A separate
application test checked the error and its recovery below.

| Project version     | Definition opened from the editor                                                                                                             | Error introduced in the unsaved buffer                                  |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| React 19.1.0        | `<UserCard` opened `src/UserCard.tsx`.                                                                                                        | Supplying a number for `displayName` produced a string type error.      |
| Next.js 15.3.1      | `/home` opened the App Router page. `/archive/new` opened the Pages Router file.                                                              | A numeric `href` produced a type error.                                 |
| Vue 3.5.13          | `@select` opened the declared event in `UserCard.vue`.                                                                                        | Binding a number to the string prop produced a type error.              |
| Nuxt 3.17.5         | `useGreeting()` opened the local composable.                                                                                                  | A Boolean `compatibilityDate` produced a configuration type error.      |
| Angular 19.2.15     | `[rank]` in the external template opened the signal input.                                                                                    | Binding a string to the numeric signal input produced a template error. |
| Svelte 5.28.2       | `bind:value` opened the bindable component prop in `Counter.svelte`.                                                                          | Supplying a number for `displayName` produced a string type error.      |
| SvelteKit 2.20.8    | `/people/ada` opened the dynamic page inside its route group.                                                                                 | Accessing `data.missingField` produced an unknown-property error.       |
| Astro 5.18.2        | The `displayName` attribute opened its declared prop in `Profile.astro`.                                                                      | Supplying a numeric prop produced a string type error.                  |
| React Native 0.81.5 | `styles.title` opened `styles.ts`.                                                                                                            | `float` produced an unsupported mobile style error.                     |
| Expo 54.0.30        | `styles.heading` opened the Expo project's stylesheet.                                                                                        | `fontWeight: 'unknownWeight'` produced a type error.                    |
| Unistyles 3.0.16    | Completion expanded `sma` to `small`. Navigation followed `styles.card` to `theme.colors.surface`. Down and Enter chose the dark declaration. | An unknown theme token produced a type error.                           |
| Unistyles 2.31.0    | `styles.title` opened the stylesheet from a component using `useStyles`.                                                                      | An unknown style key produced a type error.                             |

An unsaved edit moved both Unistyles theme declarations by one line. Repeating the jump located both
updated lines. Two backward jumps returned to the original component.

Undo cleared each diagnostic. The test verified that all twelve source files retained their original
contents on disk. The checks used TypeScript 5.8.3 and typescript-language-server 6.1.0. Framework
servers included Vue 2.2.12, Angular 19.2.4, Svelte 0.17.27 and Astro 2.17.3. The table covers
editor actions and language services on macOS.

Use the official prepared fixtures and environment variables from
[language server verification](language-servers.md). Run both opt-in tests from the QIWE checkout.

```sh
cargo test --locked --bin qiwe -- --ignored --nocapture \
  frontend_keyboard_definitions_return_to_each_caller_and_reject_missing_symbols \
  frontend_diagnostics_follow_unsaved_edits_and_clear_after_undo
```

The [additional library comparison](frontend-ecosystem-comparison.md) covers 17 actions across 11
projects. The QIWE language service completed eight actions. The comparison identifies the missing
result for each remaining action.

Track pair editing, Emmet, snippet stops, parameter hints, definition previews, folding and
structured refactoring. Compare CSS specificity, browser compatibility, applied rules and runtime
computed styles separately. Evaluate UnoCSS, NativeWind, vanilla-extract, Panda CSS, Linaria,
SolidJS, Preact, Lit and MDX with representative projects. Check Vite aliases, lint fixes and
nearest formatter configurations against multiple workspace packages.

The reference descriptions come from [CSS](https://www.jetbrains.com/help/webstorm/css.html),
[Smart Keys](https://www.jetbrains.com/help/webstorm/settings-smart-keys.html),
[documentation lookup](https://www.jetbrains.com/help/webstorm/viewing-inline-documentation.html),
[framework support](https://www.jetbrains.com/help/webstorm/application-development-guidelines.html)
and [language injections](https://www.jetbrains.com/help/webstorm/using-language-injections.html).

## Framework and project-tool checks

### React rename and Tailwind completion

| Fixture and action                                                                                     | Observed result                                                                                                                                            | Verification                                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| React 19. Rename `displayName` from the typed props declaration immediately after opening the project. | The first response updated the declaration, member access, TSX caller and JSX caller across three files. Independent object fields kept their names.       | QIWE service, TypeScript 5.8.3 and typescript-language-server 6.1.0. Run `react_prop_rename_edits_typed_and_javascript_callers_without_touching_unrelated_fields`. |
| Tailwind 3.4.17 and 4.3.5. Open projects with different tokens in one workspace.                       | Completion offered only the local token. Hover described `md:hover:bg-…/50` and `w-[19px]`. Both versions supplied utilities after `@apply`.               | Tailwind CSS Language Server 0.16.0. Use the official `tailwind-v3` and `tailwind-v4` fixtures.                                                                    |
| Tailwind 4.3.5. Complete `@` in CSS with both language packages active. Then disable Tailwind.         | Both providers contributed. The list included one `@layer`, CSS `@media` and Tailwind `@theme`. Disabling Tailwind removed `@theme` and retained `@media`. | QIWE service, vscode-langservers-extracted 4.10.0. Run `tailwind_versions_and_css_completions_share_only_the_active_project`.                                      |

The React measurement started before spawning the language server and ended when each rename
response arrived. Each mode used three fresh processes with the same project. The observer retried
incomplete responses every 50 ms, then issued one warm request. The times below are medians in
milliseconds.

| TypeScript server mode  | Files in first response | First response | First complete response | Warm response |
| ----------------------- | ----------------------: | -------------: | ----------------------: | ------------: |
| Automatic syntax server |                  1 of 3 |            368 |                     686 |             2 |
| Semantic server only    |                  3 of 3 |            645 |                     645 |            16 |

QIWE now uses the semantic server for this provider unless its package explicitly chooses another
mode.

Two servers can return identical `Widget` candidates and assign both the same local cache
identifier. The completion list preserves both when the servers can supply different import edits
after selection. The routing regression checks both owners after sorting. The real CSS and Tailwind
test checks the shared `@layer` keyword.

| Project or file                            | Action                                                                                            | Observed result                                                                                                                                                                | Evidence                                                                                                                        |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------- |
| Next.js 15.3.1, `components/Resources.tsx` | Use Command+B on `next/script`, then on its re-export                                             | Both declarations opened in separate tabs. The source declared `ScriptProps`.                                                                                                  | Native macOS application                                                                                                        |
| Next.js, `dist/client/script.d.ts`         | Press Control+Q on `Props`                                                                        | The card showed its alias and the author's deprecation instruction to use `ScriptProps`.                                                                                       | Native macOS application                                                                                                        |
| Next.js, `dist/client/script.d.ts`         | Press Command+B on `HTMLScriptElement`                                                            | The chooser listed two declarations in `lib.dom.d.ts` and one in React's `global.d.ts`.                                                                                        | Native macOS application                                                                                                        |
| External TypeScript declarations           | Jump across a page boundary, open a PNG and return                                                | The reader restored the external file, source position after a tab and an emoji, and horizontal scroll.                                                                        | `jump_outside_project_to_second_page_then_image_and_restore_both_positions`                                                     |
| Vue, Angular, Svelte                       | Navigate to a component prop, signal input or bindable prop                                       | The official scenarios opened the corresponding declaration. Correcting an invalid prop removed the diagnostic.                                                                | Real language servers through the QIWE service                                                                                  |
| Nuxt                                       | Open an automatic import and a static link                                                        | The component, composable and dynamic page resolved before and after project type generation.                                                                                  | Native adapter and real framework fixture                                                                                       |
| SvelteKit                                  | Follow a grouped route, a `$lib` import and `data.title`                                          | The page, imported component and the page's `load` function resolved.                                                                                                          | Adapter and language server after project preparation                                                                           |
| Astro                                      | Navigate from a component prop and correct its invalid type                                       | The server resolved the declaration and cleared the diagnostic after the correction.                                                                                           | Astro Language Server through the QIWE service                                                                                  |
| React Native and Expo                      | Complete styles, inspect TypeScript errors, follow style and theme declarations                   | Mobile fixtures passed with actual dependencies. Separate fixtures cover Unistyles 2 and 3.                                                                                    | TypeScript and QIWE service                                                                                                     |
| styled-components and Emotion              | Complete CSS in a tagged template and navigate within an interpolation                            | CSS provided suggestions in the template. TypeScript resolved theme fields inside expressions.                                                                                 | CSS and TypeScript servers through the QIWE service                                                                             |
| SCSS and Less                              | Navigate through imported variables and mixins                                                    | The fixtures check SCSS partials, module namespaces and forwards. Less resolves imported declarations and parameterized mixins.                                                | Twelve upstream or adapter scenarios repeated through the QIWE service                                                          |
| Indented Sass and Stylus                   | Navigate to an imported variable and mixin in each dialect                                        | Both Sass uses opened the partial. Both Stylus uses opened the imported file.                                                                                                  | Some Sass 2.3.9 and Stylus Language Server 0.12.0, directly and through the QIWE service                                        |
| PostCSS                                    | Complete a configured plugin directive, introduce an unknown directive, then restore the original | Completion included `@define-mixin`. The unknown directive produced a diagnostic. Restoration removed it.                                                                      | CSS server 4.10.0, PostCSS 8.5.34, postcss-mixins 12.1.2                                                                        |
| CSS Modules                                | Navigate from dot access, bracket access and `composes`. Rename one exported class.               | Three replacements covered two files, including `composes`. Undo and Redo applied together. Global classes, strings, comments and another module kept their names.             | TypeScript 5.8.3, css-modules-kit 1.4.2, `css_module_rename_preview_updates_both_files_and_undoes_the_group`                    |
| HTML, React, Vue and Svelte classes        | Open literal classes and find component usages from CSS                                           | HTML and JSX opened the imported stylesheet. Vue bindings and Svelte directives opened the component's own style. Changing open JSX to a dynamic expression removed its usage. | Eight real adapter requests through the QIWE service, plus `html_jsx_vue_svelte_static_classes_and_keyframes_have_exact_ranges` |
| CSS animations                             | Follow an animation name across an import and find its usage from the keyframe                    | The editor service opened the keyframe and returned the calling stylesheet. A timing keyword produced no definition.                                                           | `style-navigation` project, native adapter, `static_expression_keys_and_utf16_ranges_exclude_conditions_and_class_lookalikes`   |
| Workspace rename recovery                  | Change a closed file during commit and simulate an interrupted transaction                        | A conflict restored earlier files and preserved the external edit. Recovery retained unexpected data and the unresolved journal.                                               | Five isolated Rust filesystem tests in `infrastructure::editor::workspace_edits`                                                |
| Stylelint 16.26.1                          | Change an unsaved color in a root and nested stylesheet                                           | The root required short hex colors. The nested configuration required long colors. Restoring each value cleared its diagnostic.                                                | Stylelint Language Server 1.2.0, upstream and QIWE service                                                                      |
| Project formatters                         | Format SCSS, Less, PostCSS, Vue, Svelte and Astro fixtures                                        | Nested Prettier rules took priority. The project loaded its Astro and Svelte plugins. Root SCSS used Biome. Each request preserved the disk file.                              | Prettier 3.6.2 and Biome 2.6.10 through `installed_frontend_formatters_use_nearest_rules_and_component_plugins`                 |
| Signed language packages                   | Install, deactivate, reload and enable each package                                               | The local catalog accepted 23 test-signed macOS packages. Each project's activation survived registry reload.                                                                  | Catalog plan, signature verification, production installer, profile loader and fresh registry reads                             |

Choosing the first DOM declaration opened `lib.dom.d.ts` at line 13,021 in the native macOS
application. Three backward jumps returned to the import in `Resources.tsx`, line 3, column 26.

The pnpm 9.15.1 workspace installed Next.js 14.2.31 and 15.3.1 in two applications. Each import
opened the declaration from its own installed version. The official package repository contains the
`tests/projects/pnpm-versions` example and reproduction steps in `TOOLS.md`.

Two local packages exported the same TypeScript declaration with a declaration map. Only one package
shipped the mapped source. Go to Definition returned line three of the first package's
`src/index.ts`. The second package returned line one of its readable `dist/index.d.ts`. The
language-service check used typescript-language-server 6.1.0 and declaration maps from TypeScript
6.0.3. Run the opt-in test `typescript_follows_declaration_maps_when_the_package_ships_the_source`
with the official TypeScript profile and server on the executable path.

The native file header showed independent labels for dependency, generated content, Git exclusion
and read-only access. The ignored authored file displayed only its Git status. The ordinary source
file displayed no labels.

### CSS inspection and project rules

Open `tests/projects/css/src/containers.css` from the packages checkout. Inside `@layer components`,
a named `@container` query contains the nested selector `& > .title`. Command+B on `var(--card-gap)`
opened the enclosing `.card` declaration on line 3. Back restored the original position. A missing
token kept the caret in place. Completion offered `grid` for `display` inside the same rule.
Removing its colon produced a diagnostic. Undo restored clean CSS with zero diagnostics.

Use `tests/projects/css/inspection.html` and `src/inspection.css` from the official packages. The
server checks used vscode-css-languageservice 6.3.10. The browser check used Chrome 158.0.8127.91 on
macOS.

| Action                                         | Observed result                                                                                                        | Decision                                                                                                                                                                                          |
| ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Hover over `#panel .sample`                    | The CSS service returned the selector structure and specificity (1, 1, 0).                                             | Expose the server's selector documentation in Quick Documentation. [WebStorm CSS](https://www.jetbrains.com/help/webstorm/css.html)                                                               |
| Inspect `margin: 1px 2px`                      | The server explained the shorthand. Chrome returned `2px` for the right margin.                                        | Evaluate a preview for expanding a shorthand before applying a source edit.                                                                                                                       |
| Inspect competing `.sample` rules              | Chrome returned red. Setting `document.documentElement.dataset.theme = 'dark'` changed the result to white.            | Static navigation can list candidate selectors. A computed-style inspector needs a live element, document and browser state. [CSSOM](https://drafts.csswg.org/cssom/#dom-window-getcomputedstyle) |
| Inspect `--tint`                               | Chrome reported `oklch(0.62 0.16 250 / 0.5)`. The CSS server supplied the literal range.                               | Evaluate using server color ranges and preserving the original color space during editing.                                                                                                        |
| Inspect `--mix`                                | Chrome reported `color(srgb 0.25 0 0.75)`. The server reported the two operands individually.                          | Require a complete expression and known inputs before presenting a single swatch.                                                                                                                 |
| Compare color edits                            | QIWE preserves short HEX and alpha when representable. The current picker serializes edited RGB and HSL values as HEX. | Support format-preserving color presentations before exposing edits for wide-gamut colors.                                                                                                        |
| Check `display: grid` in the Stylelint project | The IE 9 configuration reported `css-grid`. The nested Chrome 125 configuration accepted the same declaration.         | Root warning and recovery passed through QIWE. Both browser targets also passed the project Stylelint CLI comparison.                                                                             |
| Apply automatic file fixes                     | Two replacements followed the nearest Stylelint rule. One Undo restored both.                                          | The real application-state test uses `stylelint_file_fixes_use_the_nearest_configuration_and_undo_in_one_step`.                                                                                   |

### Time observed in the native editor

Both release builds opened the same local TypeScript project on Apple Silicon. Each process used a
fresh workspace directory. Both used the same installed TypeScript server. The observer recorded the
first captured frame showing the requested text. Each build had three launches, three first jumps
and nine repeated jumps. Times are milliseconds.

| Action                                | Installed 1.6.10, median (range)                       | Development build, median (range) |
| ------------------------------------- | ------------------------------------------------------ | --------------------------------- |
| Launch application and display source | 543 (491–567)                                          | 582 (508–1,014)                   |
| Open the first definition             | 298 (297–345)                                          | 305 (292–310)                     |
| Repeat the definition jump            | 302 (289–327)                                          | 314 (288–325)                     |
| Hover over a CSS property             | No documentation within five seconds in three attempts | 615 (610–618)                     |

The first development launch took 1,014 ms. The two interleaved repetitions took 582 ms and 508 ms.
The observer includes frame capture and text recognition intervals. These measurements cannot
resolve small differences between builds.

The native editor also opened an isolated project containing 11,800 TypeScript modules. TypeScript
logged a 2.43-second project update. The tester typed, scrolled and switched tabs during that
interval. The second tab displayed its expected source. Returning restored the scrolled view in the
first tab. Autosave persisted the character typed during indexing.

### Embedded stylesheet checks

| Context    | Action                                                                                                                        | Evidence                                                                                                                       |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| HTML       | Complete `inline-block` in a style element and `flex` in a style attribute. Hover over `display`.                             | All three passed through QIWE and the HTML language server 4.10.0.                                                             |
| Vue        | Repeat the completion and hover checks. Follow a scoped SCSS variable and a template's `$style` class.                        | All five passed with Vue Language Server 2.2.12. Both jumps reached the declaration line.                                      |
| Svelte     | Repeat the completion and hover checks. Open an SCSS variable inside a component's style element.                             | All four passed with Svelte Language Server 0.17.27 and Some Sass 2.3.9. The jump reached the declaration line.                |
| CSS editor | Change the unsaved color and move its declaration. Add a dark theme, choose its declaration, undo, and rename the stylesheet. | The Iced application updated the swatch, offered both selectors, cleared the stale import, and opened the renamed declaration. |

Sass and Stylus each passed eight scenarios through QIWE and the external server. Both completed a
CSS property and an imported variable. Both documented the property and imported mixin. Starting
from the consumer, references included the variable's use inside the imported mixin. Starting from
the declaration, Some Sass 2.3.9 returned no references. Stylus Language Server 0.12.0 returned the
local mixin use but omitted the importing file. These declaration queries used both open files and
canonical project paths.

The Iced editor opened each saved stylesheet and checked an unsaved draft with an unmatched
parenthesis. Both servers reported the error and cleared it after correction.

| File         | Syntax diagnostic                                                     | Explicit Format                                                                       |
| ------------ | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `Check.sass` | Some Sass 2.3.9 reported `) expected`.                                | Project dprint 0.64.3 with Malva 0.16.1 restored two-space indentation.               |
| `Check.styl` | Stylus Language Server 0.12.0 reported `expected ")", got "outdent"`. | The same server restored two-space indentation and preserved colon-free declarations. |

Undo restored each unformatted draft. Both saved files kept their original bytes. See the
[editor regression test](../src/app/editor/tests.rs).

The stylesheet syntax test exercised the editor highlighter for Sass, Stylus, and both PostCSS
suffixes. It found separate highlighted spans within each source sample.

The signed-package check uses a disposable signing key and locally generated archives. Repeat it
when a package changes. Run the following command from the official packages checkout on Apple
Silicon.

```sh
python3 tools/check_frontend_install.py --editor ../iwe --target macos-aarch64
```

The native macOS store also installed published React 0.1.0 with TypeScript 0.1.0 in an isolated
workspace. The review dialog named both packages. The registry and both installed profiles matched
that selection.

## Editing, reading and refactoring comparison

The editing checks used the focused QIWE editor widget on macOS through the Iced simulator. The
paste check supplied the same paste action as the widget. The comparison uses JetBrains
documentation for WebStorm behavior. Individual WebStorm settings can change these results.

### Typing and selection

| Action                                                                     | QIWE result                                                                                          | Next step                                                                                                 |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Type `(` or a double quote in an empty TSX document.                       | The editor inserted one character and positioned the caret after it.                                 | Add language-aware pairing. Check string literals, escaped quotes and comments.                           |
| Type `)` or press Backspace between existing parentheses.                  | Typing produced `())` with two closing parentheses. Backspace left one closing parenthesis.          | Track automatic pairs. Check skipping the closer, paired deletion and undo.                               |
| Select `count` and type `(`.                                               | The editor replaced the selection with `(`.                                                          | Offer selection wrapping. Preserve the selection direction and original text on undo.                     |
| Type `>` after `<article` in HTML. Type `/` after `<article>text<` in TSX. | HTML contained only the opening tag. TSX ended with `</`.                                            | Resolve the enclosing tag. Distinguish void HTML elements, fragments and self-closing components.         |
| Insert `X` in the opening name of `<Card></Card>`.                         | The editor produced `<CardX></Card>`. The TypeScript server supplied both name ranges for a JSX tag. | Connect linked editing to the active buffer revision. Apply both name changes in one undo step.           |
| Type `ul>li*2` in HTML and press Tab.                                      | Tab appended two spaces. An open completion list consumed Tab and accepted the selected item.        | Introduce an Emmet expansion action. Test its priority against completion, snippet stops and indentation. |
| Accept a completion with numbered snippet stops.                           | The client requests plain text. Its edit handler rejects snippet-format items before insertion.      | Support one editable snippet session per buffer. Check forward and backward stops, Escape and undo.       |
| Paste two lines between the braces of an indented CSS rule.                | The editor preserved the two leading spaces from the clipboard's second line.                        | Evaluate optional reindentation. Preserve relative indentation, line endings and a single undo step.      |

WebStorm documents configurable pairs, tag editing, paste behavior, templates and Emmet expansion.
[Smart Keys](https://www.jetbrains.com/help/webstorm/settings-smart-keys.html),
[HTML and CSS](https://www.jetbrains.com/help/webstorm/settings-smart-keys-html-css.html),
[code templates](https://www.jetbrains.com/help/webstorm/generating-code.html) and
[Emmet](https://www.jetbrains.com/help/webstorm/settings-emmet.html).

### Reading source

These probes used the official React fixture, TypeScript 5.8.3 and typescript-language-server 6.1.0.
The inlay probe enabled parameter names and inferred types in server preferences.

| Action                                                                                  | QIWE and server observations                                                                                                                       | Next step                                                                                                              |
| --------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Preview `UserCard` from `App.tsx` without leaving the caller.                           | Go to Definition opens the declaration. Quick Documentation displays symbol documentation. The server supplied the exact target in `UserCard.tsx`. | Reuse that target for an inline source preview. Keep focus, selection and navigation history in the caller.            |
| Read `makeTitle('Ada')` in `Legacy.jsx`.                                                | The server supplied the inline parameter name `name:` and inferred return types. QIWE offers Parameter Info on demand.                             | Add configurable inline hints. Measure text alignment, selection and hit testing around hints.                         |
| Open the outline for `UserCard.tsx`, then locate the enclosing symbol at `displayName`. | The server returned `UserCard` and `UserCardProps`. The latter contained `displayName`. QIWE lacks a symbol outline and symbol breadcrumbs.        | Connect document symbols to a keyboard-accessible outline. Derive breadcrumbs from the same nested ranges.             |
| Fold the four-line JSDoc above `displayName` in the working buffer.                     | The server returned a comment fold for lines 2–5. QIWE folds unchanged ranges in comparisons. The editable file offers no JSDoc fold.              | Map syntax folds onto editable lines. Preserve source offsets, hidden selections and navigation into collapsed blocks. |

WebStorm documents definition previews, inline hints, file structure and navigation through
enclosing symbols.
[Quick Definition](https://www.jetbrains.com/help/webstorm/viewing-definition.html),
[Inlay Hints](https://www.jetbrains.com/help/webstorm/inlay-hints.html),
[source structure](https://www.jetbrains.com/help/webstorm/viewing-structure-and-hierarchy-of-the-source-code.html),
[breadcrumbs](https://www.jetbrains.com/help/webstorm/settings-editor-breadcrumbs.html) and
[code folding](https://www.jetbrains.com/help/webstorm/code-folding-settings.html).

### Refactoring previews and undo

| Action                                                                    | Observed result                                                                                                                       | Next step                                                                                                                    |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Extract `props.displayName` in `UserCard.tsx`.                            | TypeScript offered an enclosing constant and two function extractions. QIWE's automatic fixes request only file-wide fixes.           | Request selection-based refactorings. Resolve the selected edit, preview it and verify grouped undo.                         |
| Extract `<span>{props.displayName}</span>` as a separate React component. | TypeScript offered constant and function extraction. It returned no component extraction for the selected JSX.                        | Add a React-specific operation. Preview inferred props, imports and file creation. Verify undo across both files.            |
| Move `#panel .sample` from `inspection.css` to another stylesheet.        | vscode-langservers-extracted 4.10.0 listed the selector as a document symbol. Its refactor request returned zero actions.             | Build the move from the CSS syntax tree. Preview both files and check rule order, relative URLs and grouped undo.            |
| Rename `UserCard.tsx` to `Badge.tsx` and update imports.                  | TypeScript's file-rename request proposed `./Badge` in `App.tsx` and `Legacy.jsx`. QIWE's file operations do not request these edits. | Combine the file operation with the editor's workspace transaction. Preview import changes. Test conflict rollback and undo. |

The existing rename preview and grouped undo cover symbol renames. The four operations above need
dedicated integration. WebStorm describes extraction and moving source between files.
[JavaScript refactorings](https://www.jetbrains.com/help/webstorm/specific-javascript-refactorings.html)
and [React refactorings](https://www.jetbrains.com/help/webstorm/refactor-react-applications.html).
