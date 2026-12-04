use super::*;

#[test]
fn npm_launch_uses_node_and_preserves_script_paths_as_one_argument() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp
        .path()
        .canonicalize()
        .unwrap()
        .join("tools with spaces & symbols");
    let package = directory.join("node_modules/pyright");
    std::fs::create_dir_all(package.join("dist")).unwrap();
    std::fs::write(directory.join("node.exe"), "").unwrap();
    std::fs::write(package.join("dist/server.js"), "").unwrap();
    std::fs::write(
        package.join("package.json"),
        r#"{"bin":{"pyright-langserver":"./dist/server.js"}}"#,
    )
    .unwrap();
    for candidate in [&directory, &directory.join("node_modules/.bin")] {
        let server = npm_server(
            candidate,
            "pyright-langserver",
            &["--stdio"],
            std::slice::from_ref(&directory),
        )
        .unwrap();
        assert_eq!(server.program, directory.join("node.exe"));
        let [script, option] = server.arguments.as_slice() else {
            panic!("Expected the script and its option as separate arguments");
        };
        let resolved = url::Url::from_file_path(package.join("dist/server.js"))
            .unwrap()
            .to_file_path()
            .unwrap();
        assert_eq!(Path::new(script), resolved);
        assert_eq!(option, "--stdio");
    }
}

#[test]
fn npm_discovery_rejects_missing_runtime_and_escaping_entry_paths() {
    let temp = tempfile::tempdir().unwrap();
    let package = temp.path().join("node_modules/intelephense");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("server.js"), "").unwrap();
    std::fs::write(package.join("package.json"), r#"{"bin":"server.js"}"#).unwrap();
    assert!(npm_server(temp.path(), "intelephense", &["--stdio"], &[]).is_none());
    std::fs::write(temp.path().join("node.exe"), "").unwrap();
    assert!(npm_server(temp.path(), "intelephense", &["--stdio"], &[]).is_some());
    std::fs::write(
        package.join("package.json"),
        r#"{"bin":"../intelephense/server.js"}"#,
    )
    .unwrap();
    assert!(npm_server(temp.path(), "intelephense", &["--stdio"], &[]).is_none());
}
#[test]
fn version_checks_read_the_package_that_owns_the_executable() {
    let temp = tempfile::tempdir().unwrap();
    let package = temp.path().join("node_modules/@vue/language-server");
    std::fs::create_dir_all(package.join("bin")).unwrap();
    std::fs::write(
        package.join("package.json"),
        r#"{"name":"@vue/language-server","version":"3.0.1"}"#,
    )
    .unwrap();
    let program = package.join("bin/server.js");
    std::fs::write(&program, "").unwrap();
    for server in [
        Server {
            program: program.clone(),
            arguments: vec![],
        },
        Server {
            program: PathBuf::from("node.exe"),
            arguments: vec![program.to_str().unwrap().to_owned()],
        },
    ] {
        assert_eq!(
            server.npm_version("@vue/language-server"),
            Some(semver::Version::new(3, 0, 1))
        );
        assert_eq!(server.npm_version("typescript"), None);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn finder_launch_includes_node_and_go_and_preserves_explicit_toolchain_order() {
    use std::ffi::OsStr;
    let paths = search_directories(Some(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")));
    assert_eq!(
        paths,
        [
            "/usr/bin",
            "/bin",
            "/usr/sbin",
            "/sbin",
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/local/go/bin"
        ]
        .map(PathBuf::from)
    );
    let paths = search_directories(Some(OsStr::new("/chosen/node20/bin:/usr/local/bin:.")));
    assert_eq!(
        paths,
        [
            "/chosen/node20/bin",
            "/usr/local/bin",
            "/opt/homebrew/bin",
            "/usr/local/go/bin"
        ]
        .map(PathBuf::from)
    );
}

#[test]
fn php_archive_uses_a_configured_interpreter_directory_and_keeps_spaced_paths_intact() {
    let temp = tempfile::tempdir().unwrap();
    let tools = temp.path().join("php tools");
    std::fs::create_dir(&tools).unwrap();
    let archive = tools.join("phpactor.phar");
    std::fs::write(&archive, b"fixture").unwrap();
    assert!(php_archive(&archive, &["language-server"], &[]).is_none());
    let php = temp
        .path()
        .join(if cfg!(windows) { "php.exe" } else { "php" });
    std::fs::write(&php, b"fixture").unwrap();
    let server = php_archive(&archive, &["language-server"], &[temp.path().into()]).unwrap();
    assert_eq!(server.program, php);
    assert_eq!(
        server.arguments,
        [
            dunce::simplified(&archive).to_str().unwrap(),
            "language-server"
        ]
    );
}
