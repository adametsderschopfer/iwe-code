# Additional frontend libraries

QIWE completed 8 of 17 editor operations across 11 isolated projects on macOS on December 3, 2026.
The checks invoked the language service used by the editor. Nine operations exposed gaps.

Each project had its own manifest, TypeScript configuration and source files. The projects shared
pinned external tools. The run used Node.js 24.15.0, TypeScript 5.8.3 and TypeScript Language Server
6.1.0. The WebStorm column uses JetBrains documentation and the named plugin documentation. The
installed WebStorm version was 2025.1.1. This comparison used documentation for these operations.
The first delivery's desktop checks appear in the
[frontend verification record](frontend-editor-verification.md).

## Styling libraries

| Project and operation                                                                                         | Observed QIWE result                                                                                                                                     | WebStorm evidence and next decision                                                                                                                                                                                                                                                                                                                                                                                |
| ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **UnoCSS 66.13.0**. Hover over `qiwe-card` in JSX. The project shortcut expands to `p-4 rounded`.             | UnoCSS generated `padding:1rem`. QIWE showed no CSS description for the shortcut.                                                                        | UnoCSS documents a community JetBrains plugin with class completion and hover. Evaluate a separate UnoCSS provider using the project's configuration and presets. [UnoCSS JetBrains integration](https://unocss.dev/integrations/jetbrains)                                                                                                                                                                        |
| **NativeWind 4.2.7**. Complete `bg-brand` in a React Native `View` with `className`.                          | The installed Tailwind package suggested the custom class. Tailwind 3.4.17 generated its CSS using the NativeWind preset.                                | JetBrains documents Tailwind completion. NativeWind documents extra configuration for custom component attributes. Reuse the Tailwind package for standard `className`. Evaluate custom attributes with an actual `cssInterop` project. [WebStorm Tailwind](https://www.jetbrains.com/help/webstorm/tailwind-css.html) and [NativeWind editor setup](https://www.nativewind.dev/docs/getting-started/editor-setup) |
| **vanilla-extract 1.21.3**. Open `vars.color.brand` and the generated custom property.                        | TypeScript opened `theme.css.ts`. The library generated `--color-brand__16taw0g0`. Navigation from a CSS consumer returned zero locations for that name. | JetBrains documents TypeScript symbol assistance. This establishes the TypeScript baseline. Keep contract navigation. Investigate build metadata connecting generated CSS names to source declarations. [WebStorm TypeScript](https://www.jetbrains.com/help/webstorm/typescript-support.html) and [vanilla-extract contracts](https://vanilla-extract.style/documentation/api/create-theme-contract/)             |
| **Panda CSS 2.6.0**. Complete the generated token inside `token('colors.brand')` and `css({color: 'brand'})`. | After `panda codegen`, QIWE suggested `colors.brand` in the token call. The object property returned 174 color suggestions and omitted `brand`.          | WebStorm documents TypeScript completion. Panda generates the system's declaration files. Support the typed token call today. Compare generated utility types before adding Panda-specific completion. [WebStorm TypeScript](https://www.jetbrains.com/help/webstorm/typescript-support.html) and [Panda's generated system](https://panda-css.com/docs/reference/styled-system)                                   |
| **Linaria 8.4.0**. Hover over `background-color` inside a template tagged with Linaria's imported `css`.      | The project passed TypeScript checking. QIWE returned no CSS documentation in the tag.                                                                   | WebStorm supports configurable language injection for JavaScript tags. Automatic Linaria recognition needs direct verification. Extend QIWE's import-aware projection with the Linaria package and validate interpolations first. [WebStorm tagged-literal injection](https://www.jetbrains.com/help/webstorm/language-injection-settings-dialog-js-tagged-literal-injection.html)                                 |
| **Less Modules**. Open `styles.card` from TypeScript in `card.module.less`.                                   | Less 4.9.1 compiled the class. CSS Modules Kit 1.4.2 returned zero definitions. The ordinary Less package covers symbols inside Less.                    | JetBrains documents CSS Modules symbol handling and Less editing. The exact cross-language jump still needs a WebStorm check. Evaluate a Less-aware class index with source positions and nested selectors. [WebStorm CSS Modules](https://blog.jetbrains.com/webstorm/2019/03/webstorm-2019-1/) and [Less support](https://www.jetbrains.com/help/webstorm/transpiling-sass-less-and-scss-to-css.html)            |
| **Sass Modules**. Open `styles.card` from TypeScript in `card.module.scss`.                                   | Dart Sass 1.108.2 compiled the class. CSS Modules Kit 1.4.2 returned zero definitions. SCSS module symbols have their own language package.              | JetBrains documents CSS Modules and SCSS editing. The precise selector target needs a WebStorm check. Evaluate source maps for nested selectors, then test a renamed class across TSX and SCSS. [WebStorm CSS Modules](https://blog.jetbrains.com/webstorm/2019/03/webstorm-2019-1/) and [Sass support](https://www.jetbrains.com/help/webstorm/transpiling-sass-less-and-scss-to-css.html)                        |

## Component frameworks and documents

| Project and operation                                                                                                 | Observed QIWE result                                                                                                                              | WebStorm evidence and next decision                                                                                                                                                                                                                                                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **SolidJS 2.0.4**. Open the signal accessor `count()` inside JSX and inspect its type.                                | QIWE opened the local declaration and displayed the accessor's numeric type. TypeScript accepted JSX with `@solidjs/web` 2.0.4.                   | JetBrains explicitly includes Solid in its JSX support. Reuse the TypeScript package for these actions. A reactive dependency graph would require a separate runtime or compiler integration. [WebStorm JSX support](https://www.jetbrains.com/webstorm/whatsnew/2024-1/)                                                                                                                                      |
| **Preact 11.2.0**. Complete the typed `tone` prop on `Badge` and open the component.                                  | Both actions passed with `jsxImportSource: preact`. QIWE opened the local `Badge.tsx`.                                                            | JetBrains explicitly includes Preact in its JSX support. Retain the TypeScript package for typed props and local component navigation. [WebStorm JSX support](https://www.jetbrains.com/webstorm/whatsnew/2024-1/)                                                                                                                                                                                             |
| **Lit 3.3.3**. Inspect a CSS property and an HTML attribute inside tagged templates. Open a TypeScript interpolation. | Both documentation requests lacked the requested CSS or HTML information. QIWE opened the declaration of `this.caption` inside the interpolation. | WebStorm documents language injection rules for JavaScript tags. Test Lit's `html` and `css` imports separately. Map edits around interpolations and handle property and event bindings. [WebStorm tagged-literal injection](https://www.jetbrains.com/help/webstorm/language-injection-settings-dialog-js-tagged-literal-injection.html) and [Lit development tools](https://lit.dev/docs/tools/development/) |
| **MDX 3.1.1**. Open `Badge.tsx` from an embedded component in `Doc.mdx`.                                              | The MDX compiler preserved the component. The QIWE service reported an unsupported definition request for the MDX document.                       | JetBrains documents MDX plugin support for JSX completion and auto-import. Evaluate an MDX-aware service with Markdown, ESM and JSX source mapping. [JetBrains MDX guide](https://www.jetbrains.com/guide/javascript/tips/mdx-plugin/) and [MDX language tools](https://github.com/mdx-js/mdx-analyzer)                                                                                                        |

## Reproduce the comparison

Use the matching development checkouts of QIWE and its official packages. The package repository
holds the fixture sources and expected targets. Its preparation tool installs exact top-level
versions in a new workspace. It also generates Panda's declarations. Use a new destination path with
a writable parent.

Run these commands from the editor checkout on macOS or Linux. The example assumes sibling checkouts
and an available Node.js runtime.

```sh
packages="$(cd ../iwe-code-packages && pwd)"
comparison="$(mktemp -d)/comparison"
python3 "$packages/tools/prepare_ecosystem.py" "$comparison"
cargo build --locked --manifest-path "$packages/Cargo.toml" -p iwe-framework-navigation
PATH="$comparison/tools/node_modules/.bin:$PATH" \
IWE_LANGUAGE_PACK_SOURCES="$comparison" \
IWE_LANGUAGE_PACK_FIXTURES="$comparison/projects" \
IWE_LANGUAGE_ADAPTER="$packages/target/debug/iwe-framework-navigation" \
cargo test --locked --bin qiwe official_language_pack_scenarios -- --ignored --nocapture
```

The runner prints an outcome for every operation. It reports a failing test while any requested
result remains unavailable. Read the marker, expected result and returned items in the failure
output. Open the corresponding project from `comparison/projects` to repeat an operation manually.
Windows and Linux desktop verification remains open for this comparison.

## Project tools

These checks ran on macOS with Vite 7.2.2, TypeScript 5.8.3, TypeScript Language Server 6.1.0,
ESLint 9.39.1 and vscode-langservers-extracted 4.10.0. JetBrains documents Vite alias discovery per
module and ESLint diagnostics and fixes. The WebStorm column below uses that documentation.
[WebStorm Vite](https://www.jetbrains.com/help/webstorm/vite.html) and
[WebStorm ESLint](https://www.jetbrains.com/help/webstorm/eslint.html).

| Operation                                           | Observed QIWE or build result                                                                                               | Decision                                                                                                  |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Follow `@shared/token` from `vite-aliases/entry.ts` | QIWE opened `typed/token.ts`. Vite emitted `TYPE_ALIAS`.                                                                    | Use the existing TypeScript provider when both configurations agree.                                      |
| Follow the same import from `nested/app.js`         | The nested `jsconfig.json` selected `runtime/token.ts`.                                                                     | Preserve the importing file's nearest TypeScript or JavaScript project.                                   |
| Follow `@collision/token` from `entry.ts`           | TypeScript opened `typed/token.ts`. The compiled Vite output used `runtime/token.ts`.                                       | Document which resolver owns the action. Evaluate a separate build-target action for conflicting aliases. |
| Inspect `@only/token` from `entry.ts`               | Vite built the import. QIWE reported the missing module because only Vite declared this alias.                              | Keep this P2 gap open. Evaluate Vite's resolved configuration for each module and its declared plugins.   |
| Fix an unsaved JavaScript file                      | The root ESLint configuration inserted two semicolons. The nested configuration removed both. One Undo restored both edits. | Use the ESLint package and project dependency. Keep file fixes in the editor's existing edit history.     |
| Fix `debugger` under `no-debugger`                  | The command made no change. Diagnostics continued to identify `debugger`. The saved file kept its initial bytes.            | Show the diagnostics after applying all available fixes.                                                  |

The `official_language_pack_scenarios` run covered three definition targets and two unsaved ESLint
diagnostics. The direct protocol run also removed each diagnostic after correcting the buffer. The
`eslint_file_fixes_use_the_nearest_configuration_and_keep_unfixable_problems` test invoked **Apply
automatic fixes to this file** through the editor menu. The
`missing_server_and_restarted_service_use_the_same_unsaved_snapshot` test checked the missing
executable notice and subsequent diagnostic recovery. It also checked the dirty flag, cursor, disk
contents and Undo after replacing the service. On macOS the test stopped its isolated TypeScript
process. The next editor requests started a different process and recovered diagnostics from the
same unsaved text. The fixture and preparation commands appear in the official package repository's
`TOOLS.md`.
