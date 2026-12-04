use super::*;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

fn install_at(
    root: &Path,
    item: Package,
    archive: &Path,
    key: &[u8; 32],
) -> Result<Registry, Error> {
    install_batch(root, &[(&item, archive)], std::slice::from_ref(key))
}

fn item(kind: Kind, version: &str, file: &Path) -> Package {
    let asset = match kind {
        Kind::Theme => "theme.json",
        Kind::Language => "language.iwe-language",
        Kind::Module => "module.iwe-module",
    };
    serde_json::from_value(serde_json::json!({
        "id":"sample", "kind":kind, "name":{"en":"Sample"}, "description":{"en":"Sample package"},
        "author":"IWE","version":version,"license":"MIT","source":"https://github.com/org/sample",
        "minAppVersion":"1.0.0","platforms":["all"],"dependencies":{},
        "url":format!("https://github.com/org/sample/releases/download/v1/{asset}"),
        "sha256":package::digest_file(file).unwrap(),
    }))
    .unwrap()
}

#[test]
fn invalid_theme_update_preserves_accepted_version_and_can_retry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let file = dir.path().join("source");
    let good = br#"{"version":1,"id":"sample","name":"Sample","dark":{},"light":{}}"#;
    fs::write(&file, good).unwrap();
    let old = item(Kind::Theme, "1.0.0", &file);
    install_at(&root, old.clone(), &file, &[0; 32]).unwrap();
    let next = item(Kind::Theme, "1.1.0", &file);
    fs::write(&file, b"broken").unwrap();
    assert!(matches!(
        install_at(&root, next.clone(), &file, &[0; 32]),
        Err(Error::Integrity)
    ));
    assert_eq!(
        Registry::load(&root).unwrap().packages["sample"]
            .package
            .version,
        old.version
    );
    assert!(directory(&root, &old).join("sample.json").exists());
    let corrupt = item(Kind::Theme, "1.1.0", &file);
    assert!(matches!(
        install_at(&root, corrupt, &file, &[0; 32]),
        Err(Error::Invalid)
    ));
    fs::write(&file, good).unwrap();
    install_at(&root, next.clone(), &file, &[0; 32]).unwrap();
    assert!(directory(&root, &next).join("sample.json").exists());
    assert!(!directory(&root, &old).exists());
}

#[test]
fn store_themes_share_the_import_limit_and_preserve_imported_ids() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("store");
    let imports = temp.path().join("themes");
    fs::create_dir(&imports).unwrap();
    let file = temp.path().join("source.json");
    let data = r#"{"version":1,"id":"sample","name":"Sample","dark":{},"light":{}}"#;
    fs::write(&file, data).unwrap();
    let pack = item(Kind::Theme, "1.0.0", &file);
    fs::copy(&file, imports.join("sample.json")).unwrap();
    assert!(matches!(
        install_at(&root, pack.clone(), &file, &[0; 32]),
        Err(Error::Theme(themes::Error::Conflict))
    ));
    fs::remove_file(imports.join("sample.json")).unwrap();
    for i in 0..24 {
        let id = format!("local-{i}");
        fs::write(
            imports.join(format!("{id}.json")),
            data.replace("sample", &id),
        )
        .unwrap();
    }
    assert!(matches!(
        install_at(&root, pack.clone(), &file, &[0; 32]),
        Err(Error::Theme(themes::Error::TooMany))
    ));
    fs::remove_file(imports.join("local-0.json")).unwrap();
    install_at(&root, pack, &file, &[0; 32]).unwrap();
    let next = item(Kind::Theme, "1.1.0", &file);
    install_at(&root, next, &file, &[0; 32]).unwrap();
    assert_eq!(
        import_theme_at(&root, &file).unwrap_err(),
        themes::Error::Conflict
    );
    fs::write(&file, data.replace("sample", "another")).unwrap();
    assert_eq!(
        import_theme_at(&root, &file).unwrap_err(),
        themes::Error::TooMany
    );
}

fn append<W: io::Write>(tar: &mut tar::Builder<W>, name: &str, bytes: &[u8]) {
    let mut h = tar::Header::new_gnu();
    h.set_size(bytes.len() as u64);
    h.set_mode(0o644);
    h.set_cksum();
    tar.append_data(&mut h, name, bytes).unwrap();
}

#[test]
fn verifies_language_profile_and_publishes_it_only_after_authentication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("language.qiwe-language");
    let root = dir.path().join("store");
    let key = SigningKey::from_bytes(&[9; 32]);
    let data=br#"{"schema":1,"id":"sample","version":"1.0.0","routes":[{"languages":{"go":"go"},"server":{"program":"gopls"}}]}"#;
    let manifest = serde_json::to_vec(
        &serde_json::json!({"id":"sample","version":"1.0.0","minAppVersion":"1.0.0","entry":{},
        "digests":{"assets/language.json":format!("{:x}",Sha256::digest(data))}}),
    )
    .unwrap();
    let signature = key.sign(&manifest);
    let gzip = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::fast(),
    );
    let mut tar = tar::Builder::new(gzip);
    append(&mut tar, "assets/language.json", data);
    append(&mut tar, "manifest.json", &manifest);
    append(&mut tar, "manifest.sig", &signature.to_bytes());
    tar.into_inner().unwrap().finish().unwrap();
    let item = item(Kind::Language, "1.0.0", &path);
    assert!(matches!(
        install_at(&root, item.clone(), &path, &[0; 32]),
        Err(Error::Integrity)
    ));
    assert!(Registry::load(&root).unwrap().packages.is_empty());
    let other = SigningKey::from_bytes(&[19; 32]);
    let trusted = [
        other.verifying_key().to_bytes(),
        key.verifying_key().to_bytes(),
    ];
    install_batch(&root, &[(&item, &path)], &trusted).unwrap();
    assert_eq!(
        fs::read(directory(&root, &item).join("assets/language.json")).unwrap(),
        data
    );
}

#[test]
fn project_preferences_survive_restart_and_disable_dependents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let file = dir.path().join("file");
    fs::write(&file, b"profile").unwrap();
    let base = item(Kind::Language, "1.0.0", &file);
    let mut vue = base.clone();
    vue.id = "vue".into();
    vue.dependencies
        .insert(base.id.clone(), base.version.clone());
    let mut registry = Registry::default();
    for package in [base, vue] {
        registry.packages.insert(
            package.id.clone(),
            Installed {
                package,
                enabled: true,
                entry: None,
                disabled_projects: Default::default(),
            },
        );
    }
    registry.save(&root).unwrap();
    let project = dir.path().join("project");
    modify_at(&root, "sample", Change::Project(project.clone(), false)).unwrap();
    let reloaded = Registry::load(&root).unwrap();
    assert!(
        language_paths(&root, &reloaded, &project)
            .iter()
            .all(|r| !r.2)
    );
    assert!(
        language_paths(&root, &reloaded, &dir.path().join("other"))
            .iter()
            .all(|r| r.2)
    );
    assert!(matches!(
        modify_at(&root, "sample", Change::Remove),
        Err(Error::Dependency)
    ));
    let again = modify_at(&root, "sample", Change::Project(project.clone(), true)).unwrap();
    assert!(language_paths(&root, &again, &project).iter().all(|r| r.2));
    modify_at(&root, "vue", Change::Remove).unwrap();
    let empty = modify_at(&root, "sample", Change::Remove).unwrap();
    assert!(empty.packages.is_empty());
}

#[test]
fn simultaneous_installations_keep_every_registry_record() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("store");
    let barrier = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for index in 0..8 {
            let id = format!("sample-{index}");
            let path = temp.path().join(format!("{id}.json"));
            let data = serde_json::json!({"version":1,"id":id,"name":id,"dark":{},"light":{}});
            fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
            let mut pack = item(Kind::Theme, "1.0.0", &path);
            pack.id = id;
            let root = &root;
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                install_at(root, pack, &path, &[0; 32]).unwrap();
            });
        }
    });
    let registry = Registry::load(&root).unwrap();
    assert_eq!(registry.packages.len(), 8);
    for (id, record) in &registry.packages {
        assert!(
            directory(&root, &record.package)
                .join(format!("{id}.json"))
                .is_file()
        );
    }
}

#[test]
fn invalid_second_package_rolls_back_a_group_update() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("store");
    let theme = dir.path().join("one.json");
    fs::write(
        &theme,
        br#"{"version":1,"id":"sample","name":"Sample","dark":{},"light":{}}"#,
    )
    .unwrap();
    let first = item(Kind::Theme, "1.0.0", &theme);
    install_at(&root, first.clone(), &theme, &[0; 32]).unwrap();
    let next = item(Kind::Theme, "1.1.0", &theme);
    let bad = dir.path().join("bad");
    fs::write(&bad, b"invalid").unwrap();
    let mut broken = item(Kind::Language, "2.0.0", &bad);
    broken.id = "wrong".into();
    assert!(install_batch(&root, &[(&next, &theme), (&broken, &bad)], &[[0; 32]]).is_err());
    let loaded = Registry::load(&root).unwrap();
    assert_eq!(loaded.packages.len(), 1);
    assert_eq!(loaded.packages["sample"].package.version, first.version);
    assert!(directory(&root, &first).exists());
    assert!(!directory(&root, &next).exists());
}

#[test]
#[ignore = "requires IWE_TEST_SIGNED_PACKS with a local catalog, archives and test-public-key.bin"]
fn signed_frontend_pack_installation_activation_disable_and_restart() {
    use crate::{domain::store::Catalog, infrastructure::language_server::routing};
    let assets = PathBuf::from(std::env::var_os("IWE_TEST_SIGNED_PACKS").unwrap());
    let trusted: [u8; 32] = fs::read(assets.join("test-public-key.bin"))
        .unwrap()
        .try_into()
        .unwrap();
    let mut records = Vec::<serde_json::Value>::new();
    for entry in fs::read_dir(&assets).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".catalog.json")
        {
            records.push(serde_json::from_slice(&fs::read(path).unwrap()).unwrap());
        }
    }
    assert!(!records.is_empty());
    let catalog = Catalog::parse(
        &serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":records})).unwrap(),
    )
    .expect("consistent catalog and exact dependencies");
    let temp = tempfile::tempdir().unwrap();
    let root = std::env::var_os("IWE_TEST_INSTALL_PROFILE")
        .map_or_else(|| temp.path().to_path_buf(), PathBuf::from)
        .join("store");
    fs::create_dir(&root).expect("create a fresh store for the signed installation check");
    let project = temp.path().join("project");
    let other = temp.path().join("other");
    let modules = Default::default();
    for item in &catalog.packages {
        let registry = Registry::load(&root).unwrap();
        if registry.packages.contains_key(&item.id) {
            continue;
        }
        let batch = plan(&registry, &modules, &catalog, item).unwrap();
        let archives: Vec<_> = batch
            .iter()
            .map(|pack| assets.join(pack.url.rsplit('/').next().unwrap()))
            .collect();
        let files: Vec<_> = batch
            .iter()
            .zip(&archives)
            .map(|(pack, path)| (pack, path.as_path()))
            .collect();
        install_batch(&root, &files, &[trusted])
            .unwrap_or_else(|e| panic!("install {}: {e:?}", item.id));
    }
    let active = |project: &Path, id: &str| {
        let registry = Registry::load(&root).unwrap();
        let packs = routing::load(language_paths(&root, &registry, project)).unwrap();
        let pack = packs.iter().find(|p| p.profile.id == id).unwrap();
        assert!(pack.executable.as_os_str().is_empty() || pack.executable.is_file());
        if pack
            .profile
            .routes
            .iter()
            .any(|route| route.project_model().is_some())
        {
            assert!(
                pack.executable.is_file(),
                "missing installed project reader for {id}"
            );
        }
        pack.enabled
    };
    for item in &catalog.packages {
        assert!(active(&project, &item.id));
        modify_at(&root, &item.id, Change::Project(project.clone(), false)).unwrap();
        assert!(!active(&project, &item.id));
        assert!(active(&other, &item.id));
        modify_at(&root, &item.id, Change::Project(project.clone(), true)).unwrap();
        assert!(active(&project, &item.id));
        eprintln!(
            "Verified signed installation and project activation for {}",
            item.id
        );
    }
}
