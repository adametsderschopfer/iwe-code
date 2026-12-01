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
