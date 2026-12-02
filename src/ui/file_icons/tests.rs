use super::*;

#[test]
fn php_files_share_the_language_package_mark() {
    for name in [
        "index.php",
        ".section.php",
        "article.PHP",
        "page.pHtMl",
        "resources/views/home.blade.php",
    ] {
        assert_eq!(kind(FilePath::new(name)).theme_key(), "file-php", "{name}");
    }
    assert_eq!(extension_kind("php").theme_key(), "file-php");
    assert_eq!(
        kind(FilePath::new("index.php.txt")).theme_key(),
        "file-text"
    );
}
