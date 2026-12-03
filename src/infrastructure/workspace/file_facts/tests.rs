use super::*;

#[test]
fn library_membership_generation_and_permissions_are_independent() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let source = root.join("authored.d.ts");
    std::fs::write(
        &source,
        "export type API = string;\n// @generated is a marker in an example",
    )
    .unwrap();
    let package = root.join("node_modules/ui/types.d.ts");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    std::fs::write(&package, "// @generated\nexport type API = string;").unwrap();
    let compiled = root.join(".next/static/chunk.css");
    std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
    std::fs::write(&compiled, "a{}").unwrap();
    assert_eq!(inspect(root, &source), Some(FileFacts::default()));
    let lib = inspect(root, &package).unwrap();
    assert!(lib.dependency && lib.generated && !lib.read_only);
    assert!(inspect(root, &compiled).unwrap().generated);
    let previous = std::fs::metadata(&source).unwrap().permissions();
    let mut readonly = previous.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&source, readonly).unwrap();
    assert_eq!(
        inspect(root, &source),
        Some(FileFacts {
            read_only: true,
            ..Default::default()
        })
    );
    std::fs::set_permissions(source, previous).unwrap();
}
