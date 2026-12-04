use super::*;

#[test]
fn native_resource_paths_follow_macro_and_directive_ownership() {
    use native::Resource;
    let cases = [
        (
            Language::Rust,
            "const S: &str = include_str!(\"assets/target\\x20file\",);",
            Some("assets/target file"),
        ),
        (
            Language::Rust,
            "const S: &[u8] = std::include_bytes![r##\"../target#1.svg\"##];",
            Some("../target#1.svg"),
        ),
        (
            Language::Rust,
            "include!(\n  \"target.rs\"\n);",
            Some("target.rs"),
        ),
        (Language::Rust, "// include_str!(\"target\")", None),
        (Language::Rust, "special::include_str!(\"target\");", None),
        (
            Language::Rust,
            "include_str!(concat!(\"target\", \".svg\"));",
            None,
        ),
        (Language::Rust, "include!(\"target\", other);", None),
        (
            Language::Go,
            "package p\n  //go:embed first.txt \"a target.txt\" more.txt",
            Some("\"a target.txt\""),
        ),
        (
            Language::Go,
            "package p\n//go:embed first.txt target/* third",
            Some("target/*"),
        ),
        (
            Language::Go,
            "package p\n//go:embed `a target.txt`",
            Some("`a target.txt`"),
        ),
        (
            Language::Go,
            "package p\nvar s = `\n//go:embed target\n`",
            None,
        ),
        (
            Language::Go,
            "package p\n/*\n//go:embed target.txt\n*/",
            None,
        ),
        (Language::Go, "package p\n//go:embedx target", None),
        (
            Language::Go,
            "package p\n// # include \"native/target.h\"\n// more\nimport \"C\"",
            Some("native/target.h"),
        ),
        (
            Language::Go,
            "package p\n/*\n#include \"target.h\"\n*/\nimport \"C\"",
            Some("target.h"),
        ),
        (
            Language::Go,
            "package p\nimport (\n// #include \"target.h\"\n\"C\"\n\"fmt\"\n)",
            Some("target.h"),
        ),
        (
            Language::Go,
            "package p\n// #include \"target.h\"\n\nimport \"C\"",
            None,
        ),
        (
            Language::Go,
            "package p\n// #include \"target.h\"\nimport \"fmt\"",
            None,
        ),
        (
            Language::Go,
            "package p\nvar s = `\n#include \"target.h\"\n`",
            None,
        ),
        (
            Language::Go,
            "package p\n// #include <target.h>\nimport \"C\"",
            None,
        ),
    ];
    for (language, source, expected) in cases {
        let prefix = &source[..source.find("target").unwrap()];
        let position = Position {
            line: prefix.matches('\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        };
        let actual = native::at(language, source, position).map(|resource| match resource {
            Resource::Include(value) | Resource::Embed(value) | Resource::Header(value) => value,
        });
        assert_eq!(actual.as_deref(), expected, "{source}");
    }
}

fn selected(file: &str, source: &str, needle: &str) -> Option<String> {
    let prefix = &source[..source.find(needle).unwrap()];
    let position = Position {
        line: prefix.bytes().filter(|&b| b == b'\n').count() as u32,
        character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
    };
    at(Path::new(file), source, position).map(Cow::into_owned)
}

#[test]
fn finds_local_assets_in_script_module_and_jsx_contexts() {
    let source = r#"
import logo from '@assets/brand.svg?react';
const emoji = '🪁'; const picture = "./icons/my icon.png";
const font = new URL('../fonts/ui.woff2', import.meta.url);
const animation = require('./intro.lottie');
const cover = `/cover.webp`;
const hero = <Image src={'/hero.avif'} poster="/background.jpg" />;
"#;
    for (needle, expected) in [
        ("brand", "@assets/brand.svg?react"),
        ("icon.png", "./icons/my icon.png"),
        ("ui.woff", "../fonts/ui.woff2"),
        ("intro", "./intro.lottie"),
        ("cover.webp", "/cover.webp"),
        ("hero.avif", "/hero.avif"),
        ("background", "/background.jpg"),
    ] {
        assert_eq!(
            selected("page.tsx", source, needle).as_deref(),
            Some(expected),
            "{needle}"
        );
    }
}

#[test]
fn reads_markup_resources_and_only_the_selected_srcset_url() {
    let source = r#"<img src="my icon.svg" alt="story.png" srcset="data:image/png,base64,ABC 1x, /large.webp?v=2 2x">
<video poster=/posters/winter.jpg></video><a href="guide.pdf#intro">PDF</a>"#;
    for ext in ["html", "vue", "astro", "svelte"] {
        let file = format!("index.{ext}");
        for (needle, expected) in [
            ("icon.svg", "my icon.svg"),
            ("large.webp", "/large.webp?v=2"),
            ("winter", "/posters/winter.jpg"),
            ("intro", "guide.pdf#intro"),
        ] {
            assert_eq!(
                selected(&file, source, needle).as_deref(),
                Some(expected),
                "{ext}: {needle}"
            );
        }
        for needle in ["story", "2x", "data:image"] {
            assert_eq!(selected(&file, source, needle), None);
        }
    }
}

#[test]
fn follows_static_framework_bindings_and_embedded_languages() {
    for (file, source, needle, expected) in [
        (
            "page.vue",
            r#"<img :src="'/user pic.jpg'">"#,
            "pic.jpg",
            "/user pic.jpg",
        ),
        (
            "page.svelte",
            "<img src={'/user pic.jpg'} />",
            "pic.jpg",
            "/user pic.jpg",
        ),
        (
            "page.astro",
            "<Avatar src={'@assets/sky.svg'} />",
            "sky",
            "@assets/sky.svg",
        ),
        (
            "page.astro",
            "---\r\nimport sun from './sun.svg'\r\n---\r\n",
            "sun.svg",
            "./sun.svg",
        ),
        (
            "page.vue",
            "<script setup lang='ts'>import sky from './sky.png'</script>",
            "sky.png",
            "./sky.png",
        ),
        (
            "page.vue",
            "<style>.logo {background:url(../logos/color.png)}</style>",
            "color",
            "../logos/color.png",
        ),
    ] {
        assert_eq!(
            selected(file, source, needle).as_deref(),
            Some(expected),
            "{source}"
        );
    }
}

#[test]
fn skips_prose_comments_remote_dynamic_and_script_dependencies() {
    for (file, source, needle) in [
        ("x.ts", "// import a from './fake.svg'", "fake"),
        ("x.ts", "import a from './icon.ts'", "icon"),
        ("x.ts", "import d from 'lodash.debounce'", "lodash"),
        ("x.ts", "import './style.scss'", "style"),
        ("x.ts", "const path = './icons/small.png' + theme", "small"),
        ("x.ts", "const path = `./icons/${theme}.png`", "icons"),
        ("x.tsx", "const img = <img alt='label.png' />", "label"),
        ("x.ts", "console.info('Please edit logo.svg')", "logo"),
        ("x.vue", r#"<img :src="'./old.png' + version" />"#, "old"),
        ("x.svelte", r#"<img src="/pics/{name}.png" />"#, "pics"),
        ("x.html", "<!-- <img src='local.png'> -->", "local"),
        ("x.html", "<p>See 'photo.png' here.</p>", "photo"),
        ("x.html", "<img src='//cdn.test/logo.svg'>", "logo"),
        ("x.html", "<img src='https://cdn.test/logo.svg'>", "logo"),
        (
            "x.html",
            "<img src='data:image/png;base64,logo.svg'>",
            "logo",
        ),
        ("x.ts", "const ref = 'logo.png';", "ref"),
    ] {
        assert_eq!(selected(file, source, needle), None, "{source}");
    }
}

#[test]
fn suggests_underlines_in_local_path_coordinates() {
    for (line, needle, expected) in [
        (
            "🪁 <img src='/brand logo.svg?v=123#part'>",
            "123",
            "/brand logo.svg?v=123#part",
        ),
        (
            "background:url(../icons/brand.svg?v=1);",
            "brand",
            "../icons/brand.svg?v=1",
        ),
        ("<img src=logo.png?v=2>", "2", "logo.png?v=2"),
        ("<img srcset='sm.png 1x, lg.png 2x'>", "lg", "lg.png"),
        (
            "<Image src={`${ASSETS}/brand.svg`} />",
            "brand",
            "/brand.svg",
        ),
    ] {
        assert_eq!(
            candidate(line, line.find(needle).unwrap()).map(|r| &line[r]),
            Some(expected)
        );
    }
    assert!(supports(Path::new("component.TSX")));
    assert!(!supports(Path::new("README.md")));
    assert_eq!(candidate("🪁", 1), None);
    assert_eq!(candidate("Math.sqrt(x)", 6), None);
    assert_eq!(candidate("obj.child.value", 7), None);
}

#[test]
fn resolves_constant_asset_directories_only_on_literal_text() {
    let source =
        "const ASSETS = '/assets/login';\nconst icon = <Image src={`${ASSETS}/brand.svg`} />;";
    assert_eq!(
        selected("login.tsx", source, "brand").as_deref(),
        Some("/assets/login/brand.svg")
    );
    assert_eq!(selected("login.tsx", source, "ASSETS}"), None);
    assert_eq!(selected("login.tsx", source, "ASSETS ="), None);
    assert_eq!(
        selected(
            "login.tsx",
            "const icon = <img src={`${getDir()}/logo.svg`} />",
            "logo"
        ),
        None
    );
}

#[test]
fn allows_explicit_extensionless_urls_and_leaves_code_imports_to_the_provider() {
    for (file, text, needle, expected) in [
        (
            "x.html",
            "<a href='/download'>file</a>",
            "download",
            "/download",
        ),
        (
            "x.html",
            "<img src=../covers/today>",
            "today",
            "../covers/today",
        ),
        (
            "x.tsx",
            "const item = <Icon src={'/icon'} />",
            "icon",
            "/icon",
        ),
        (
            "x.ts",
            "new URL('./license', import.meta.url)",
            "license",
            "./license",
        ),
        (
            "x.vue",
            "<img srcset=\"first.svg 1x,\n  wide.svg 2x\">",
            "wide",
            "wide.svg",
        ),
    ] {
        assert_eq!(
            selected(file, text, needle).as_deref(),
            Some(expected),
            "{text}"
        );
    }
    let import = "import { login } from './use-login'";
    assert_eq!(selected("page.ts", import, "use-login"), None);
    assert_eq!(candidate(import, import.find("use-login").unwrap()), None);
}
