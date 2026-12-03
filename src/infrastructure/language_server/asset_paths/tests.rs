use super::*;
use std::fs;
use tempfile::tempdir;

fn file(root: &Path, name: &str, text: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    dunce::canonicalize(path).unwrap()
}

#[test]
fn local_urls_keep_spaces_unicode_and_encoded_fragment_characters() {
    let project = tempdir().unwrap();
    let root = project.path();
    let source = file(root, "src/form/index.tsx", "");
    let icon = file(root, "src/два слова#1.svg", "");
    for path in ["../два слова%231.svg", "../два%20слова%231.svg?url#circle"] {
        assert_eq!(resolve(root, &source, path), Some(icon.clone()));
    }
    assert_eq!(resolve(root, &source, "два слова%231.svg"), None);
    assert_eq!(resolve(root, &source, "../"), None);
    assert_eq!(resolve(root, &source, "../два слова%231.svg/"), None);
}

#[test]
fn public_paths_belong_to_the_source_package() {
    let project = tempdir().unwrap();
    let root = project.path();
    file(root, "package.json", "{}");
    file(root, "public/logo.svg", "");
    file(root, "public/other.svg", "");
    file(root, "apps/shop/package.json", "{}");
    file(root, "apps/shop/logo.svg", "");
    let icon = file(root, "apps/shop/public/logo.svg", "");
    let plain = file(root, "apps/shop/docs/guide.pdf", "");
    let source = file(root, "apps/shop/src/pages/page.tsx", "");
    assert_eq!(resolve(root, &source, "/logo.svg"), Some(icon));
    assert_eq!(resolve(root, &source, "/docs/guide.pdf"), Some(plain));
    assert_eq!(resolve(root, &source, "/other.svg"), None);
    assert_eq!(resolve(root, &source, "/../package.json"), None);
}

#[test]
fn aliases_use_the_nearest_config_exact_match_longest_prefix_and_ordered_targets() {
    let project = tempdir().unwrap();
    let root = project.path();
    file(
        root,
        "tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":"."}}"#,
    );
    file(
        root,
        "shared/config/base.json",
        r#"{
        // Paths belong to this configuration.
        "compilerOptions": {
            "baseUrl": "../../apps/web",
            "paths": {
                "@*": ["unused/*"],
                "@ui/*": ["missing/*", "ui/*", "unused/*"],
                "@ui/logo.svg": ["images/special.svg"],
                "theme/*.svg": ["images/*.svg"],
                "tied/*.svg": ["images/*.svg"],
                "tied/*": ["ui/*"],
            },
        },
    }"#,
    );
    file(
        root,
        "apps/web/jsconfig.json",
        r#"{"extends":"../../shared/config/base"}"#,
    );
    let source = file(root, "apps/web/src/page.tsx", "");
    let special = file(root, "apps/web/images/special.svg", "");
    let icon = file(root, "apps/web/ui/icon.svg", "");
    file(root, "apps/web/unused/icon.svg", "");
    assert_eq!(
        resolve(root, &source, "@ui/logo.svg"),
        Some(special.clone())
    );
    assert_eq!(resolve(root, &source, "@ui/icon.svg?url"), Some(icon));
    assert_eq!(
        resolve(root, &source, "theme/special.svg"),
        Some(special.clone())
    );
    assert_eq!(resolve(root, &source, "images/special.svg"), Some(special));
    file(root, "apps/web/ui/special.svg", "");
    assert_eq!(
        resolve(root, &source, "tied/special.svg"),
        resolve(root, &source, "theme/special.svg")
    );
}

#[test]
fn inherited_paths_without_base_url_resolve_from_their_own_config() {
    let project = tempdir().unwrap();
    let root = project.path();
    file(
        root,
        "cfg/tsconfig.json",
        r#"{"compilerOptions":{"paths":{"@/*":["../assets/*"]}}}"#,
    );
    file(
        root,
        "apps/site/tsconfig.json",
        r#"{"extends":"../../cfg/tsconfig.json"}"#,
    );
    let image = file(root, "assets/site.webp", "");
    let source = file(root, "apps/site/src/home.tsx", "");
    assert_eq!(resolve(root, &source, "@/site.webp"), Some(image));
    assert_eq!(resolve_url(root, &source, "@/site.webp"), None);
}

#[test]
fn remote_paths_fragment_only_directories_cycles_and_outside_files_are_ignored() {
    let outer = tempdir().unwrap();
    let root = outer.path().join("project");
    let source = file(&root, "src/page.tsx", "");
    file(&root, "tsconfig.json", r#"{"extends":"./tsconfig.json"}"#);
    file(outer.path(), "outside.svg", "");
    for specifier in [
        "https://example.com/img.svg",
        "//example.com/img.svg",
        "data:image/svg+xml,hi",
        "file:///tmp/logo.svg",
        "C:/other/foo.svg",
        "%2F%2Fhost/x.svg",
        "%5c%5chost/foo.svg",
        "#shape",
        "?url",
        "../../outside.svg",
        "%2e%2e/%2e%2e/outside.svg",
        "missing.svg",
    ] {
        assert_eq!(resolve(&root, &source, specifier), None, "{specifier}");
    }
    assert_eq!(resolve(&root, &source, "@/loop.svg"), None);
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_expose_a_file_or_configuration_outside_the_workspace() {
    use std::os::unix::fs::symlink;
    let outer = tempdir().unwrap();
    let root = outer.path().join("workspace");
    let outside = file(outer.path(), "outside.svg", "");
    let source = file(&root, "page.tsx", "");
    symlink(outside, root.join("link.svg")).unwrap();
    let config = file(
        outer.path(),
        "aliases.json",
        r#"{"compilerOptions":{"paths":{"@logo":["icon.svg"]}}}"#,
    );
    symlink(config, root.join("tsconfig.json")).unwrap();
    let icon = file(&root, "icon.svg", "");
    symlink(&icon, root.join("inside.svg")).unwrap();
    assert_eq!(resolve(&root, &source, "./link.svg"), None);
    assert_eq!(resolve(&root, &source, "@logo"), None);
    assert_eq!(resolve(&root, &source, "./inside.svg"), Some(icon));
}
