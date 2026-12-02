use super::*;

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires the Go language pack, gopls, and a local Go toolchain"]
async fn gopls_diagnoses_files_with_and_without_modules_through_macos_tmp_alias() {
    let project = tempfile::tempdir_in("/tmp").unwrap();
    let profile = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/go/language.json");
    let packs = Arc::new(routing::load(vec![(profile, PathBuf::new(), true)]).unwrap());
    for module in [false, true] {
        let alias = project
            .path()
            .join(if module { "module" } else { "standalone" });
        std::fs::create_dir(&alias).unwrap();
        if module {
            std::fs::write(
                alias.join("go.mod"),
                "module example.com/sample\n\ngo 1.22\n",
            )
            .unwrap();
        }
        let text = "package main\n\nfunc main() { println(missingName) }\n";
        std::fs::write(alias.join("main.go"), text).unwrap();
        for root in [alias.clone(), alias.canonicalize().unwrap()] {
            let mut service = Service::with_packs(Arc::clone(&packs), None);
            let file = root.join("main.go");
            let check =
                async {
                    loop {
                        let entries = service
                            .request(
                                &root,
                                &file,
                                text,
                                Position {
                                    line: 0,
                                    character: 0,
                                },
                                "textDocument/diagnostic",
                            )
                            .await
                            .unwrap();
                        let messages: Vec<_> = entries
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter_map(|entry| entry["message"].as_str())
                            .collect();
                        assert!(
                            !messages.iter().any(|message| message
                                .contains("consider opening a new workspace folder")),
                            "{root:?}: {messages:?}"
                        );
                        if messages
                            .iter()
                            .any(|message| message.contains("undefined: missingName"))
                        {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                    }
                };
            tokio::time::timeout(std::time::Duration::from_secs(15), check)
                .await
                .expect("gopls did not diagnose the open document");
        }
    }
}

#[tokio::test]
#[ignore = "requires installed JSON, YAML, Markdown, and Python language servers"]
async fn installed_servers_support_configuration_and_markdown() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let schema = root.join("schema.json");
    tokio::fs::write(
        &schema,
        r#"{"type":"object","properties":{"port":{"type":"integer"},"host":{"type":"string"}}}"#,
    )
    .await
    .unwrap();
    let uri = url::Url::from_file_path(&schema).unwrap().to_string();
    let cases = [
        (
            "config.json",
            format!("{{\"$schema\":\"{uri}\",\n  |\n}}"),
            "port",
        ),
        (
            "config.yaml",
            format!("# yaml-language-server: $schema={uri}\n|"),
            "port",
        ),
        (
            "example.md",
            "# Example\n```python\nmessage = 'hello'\nmessage.|\n```".to_owned(),
            "upper",
        ),
    ];
    for (filename, marked, expected) in cases {
        let path = root.join(filename);
        let offset = marked.find('|').unwrap();
        let prefix = &marked[..offset];
        let position = Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        };
        let text = marked.replacen('|', "", 1);
        tokio::fs::write(&path, &text).await.unwrap();
        let mut service = Service::default();
        let result = service
            .request(&root, &path, &text, position, "textDocument/completion")
            .await
            .unwrap();
        let items = result
            .as_array()
            .or_else(|| result["items"].as_array())
            .unwrap();
        assert!(
            items.iter().any(|item| item["label"]
                .as_str()
                .is_some_and(|label| label.contains(expected))),
            "{filename}: {result}"
        );
        eprintln!("Verified {filename}: {expected}");
    }
}

#[test]
fn projection_restoration_accepts_equivalent_file_uris_and_preserves_other_targets() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name| {
        url::Url::from_file_path(dir.path().join(name))
            .unwrap()
            .to_string()
    };
    let original = path("Notes %20.md");
    let projected = path("Notes %20.iwe-block-4.ts");
    let returned = projected.replace("/Notes", "/%4Eotes");
    let different = projected.replace("%2520", "%20");
    let mut reply = json!([{"targetUri":returned},{"uri":different},{"label":projected}]);
    restore_uri(&mut reply, &projected, &original);
    assert_eq!(
        reply,
        json!([{"targetUri":original},{"uri":different},{"label":projected}])
    );
}

/// Explicitly run against locally installed servers after changing protocol integration.
#[tokio::test]
#[ignore = "requires Python, TypeScript, PHP, Go, and Rust language servers"]
async fn installed_servers_complete_project_documents() {
    let cases = [
        ("example.py", "message = 'hello'\nmessage.|", "upper"),
        (
            "example.ts",
            "const message: string = 'hello';\nmessage.|",
            "toUpperCase",
        ),
        (
            "example.js",
            "const message = 'hello';\nmessage.|",
            "toUpperCase",
        ),
        (
            "example.php",
            "<?php\nclass Person { public function greet(): string { return 'hello'; } }\n$person = new Person();\n$person->|",
            "greet",
        ),
        (
            "main.go",
            "package main\nimport \"fmt\"\nfunc main() { fmt.Pr| }\n",
            "Println",
        ),
        (
            "src/main.rs",
            "fn main() { let message = String::new(); message.| }",
            "len",
        ),
    ];
    for (filename, marked, expected) in cases {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let path = root.join(filename);
        tokio::fs::create_dir_all(path.parent().unwrap())
            .await
            .unwrap();
        if filename.ends_with(".go") {
            tokio::fs::write(
                root.join("go.mod"),
                "module example.com/completion\n\ngo 1.24\n",
            )
            .await
            .unwrap();
        }
        if filename.ends_with(".rs") {
            tokio::fs::write(
                root.join("Cargo.toml"),
                "[package]\nname = 'completion_test'\nversion = '0.1.0'\nedition = '2024'\n",
            )
            .await
            .unwrap();
        }
        let offset = marked.find('|').unwrap();
        let prefix = &marked[..offset];
        let position = Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        };
        let text = marked.replacen('|', "", 1);
        tokio::fs::write(&path, &text).await.unwrap();
        let mut service = Service::default();
        let mut found = false;
        let mut last = String::new();
        // Rust can still be indexing its standard library after initialization completes.
        for _ in 0..60 {
            match service
                .request(&root, &path, &text, position, "textDocument/completion")
                .await
            {
                Ok(result) => {
                    let items = result.as_array().or_else(|| result["items"].as_array());
                    found = items.is_some_and(|items| {
                        items.iter().any(|item| {
                            item["label"].as_str().is_some_and(|label| {
                                label == expected || label.starts_with(&format!("{expected}("))
                            })
                        })
                    });
                    last = format!("{} candidates", items.map_or(0, Vec::len));
                    if found {
                        break;
                    }
                }
                Err(error) => {
                    last = format!("{:?}", error.kind());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        assert!(found, "{filename}: missing {expected}; {last}");
        eprintln!("Verified {filename}: {expected}");
    }
}

#[test]
fn embedded_completion_cannot_change_surrounding_markdown() {
    let block = embedded::at(
        "# Title\n```ts\nfoo\n```",
        Position {
            line: 2,
            character: 3,
        },
    )
    .unwrap();
    let edit = |line| json!({"range": {"start": {"line": line, "character": 0}, "end": {"line": line, "character": 0}}, "newText": "value"});
    assert!(edits_stay_in_block(&json!({"textEdit": edit(2)}), &block));
    assert!(!edits_stay_in_block(
        &json!({"textEdit": edit(2), "additionalTextEdits": [edit(0)]}),
        &block
    ));
}

#[test]
fn definition_links_return_to_original_markdown_document() {
    let mut value = json!([{"targetUri": "file:///project/example.md.ts", "targetSelectionRange": {"start": {"line": 3, "character": 2}}}]);
    restore_uri(
        &mut value,
        "file:///project/example.md.ts",
        "file:///project/example.md",
    );
    assert_eq!(value[0]["targetUri"], "file:///project/example.md");
    assert_eq!(value[0]["targetSelectionRange"]["start"]["line"], 3);
}

#[tokio::test]
#[ignore = "requires installed language servers and language toolchains"]
async fn installed_servers_resolve_definitions_in_other_project_files() {
    let cases = [
        (
            "main.py",
            "from models import Person\nvalue = Per|son()\n",
            "models.py",
            "class Person:\n    pass\n",
        ),
        (
            "main.js",
            "import { Person } from './models.js';\nconst value = new Per|son();\n",
            "models.js",
            "export class Person {}\n",
        ),
        (
            "main.ts",
            "import { Person } from './models';\nconst value = new Per|son();\n",
            "models.ts",
            "export class Person {}\n",
        ),
        (
            "main.php",
            "<?php\nrequire_once __DIR__ . '/models.php';\n$value = new Per|son();\n",
            "models.php",
            "<?php\nclass Person {}\n",
        ),
        (
            "main.go",
            "package main\nfunc main() { _ = Per|son{} }\n",
            "models.go",
            "package main\ntype Person struct {}\n",
        ),
        (
            "src/main.rs",
            "mod models;\nfn main() { let _ = models::Per|son; }\n",
            "src/models.rs",
            "pub struct Person;\n",
        ),
    ];
    for (filename, marked, dependency, declaration) in cases {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let path = root.join(filename);
        let target = root.join(dependency);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if filename.ends_with(".go") {
            std::fs::write(
                root.join("go.mod"),
                "module example.com/navigation\n\ngo 1.24\n",
            )
            .unwrap();
        }
        if filename.ends_with(".rs") {
            std::fs::write(
                root.join("Cargo.toml"),
                "[package]\nname = 'navigation_test'\nversion = '0.1.0'\nedition = '2024'\n",
            )
            .unwrap();
        }
        let offset = marked.find('|').unwrap();
        let prefix = &marked[..offset];
        let position = Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        };
        let text = marked.replacen('|', "", 1);
        std::fs::write(&path, &text).unwrap();
        std::fs::write(&target, declaration).unwrap();
        let mut service = Service::default();
        let expected_uri = url::Url::from_file_path(&target).unwrap();
        let mut found = false;
        for _ in 0..60 {
            let response = service
                .request(&root, &path, &text, position, "textDocument/definition")
                .await
                .unwrap();
            let values = response
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![response]);
            found = values.iter().any(|location| {
                location["uri"]
                    .as_str()
                    .or_else(|| location["targetUri"].as_str())
                    .is_some_and(|uri| super::super::same_document(uri, expected_uri.as_str()))
            });
            if found {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        assert!(found, "{filename}: definition did not reach {dependency}");
        eprintln!("Verified definition: {filename} -> {dependency}");
    }
}

#[tokio::test]
#[ignore = "requires an installed JSON language server"]
async fn installed_json_server_formats_unsaved_text_without_changing_values() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let path = root.join("config.json");
    let original = "{\"port\":8080,\"label\":\"Пример\",\"enabled\":true}";
    let mut service = Service::default();
    let result = service
        .request(
            &root,
            &path,
            original,
            Position {
                line: 0,
                character: 0,
            },
            "textDocument/formatting",
        )
        .await
        .unwrap();
    let edits = serde_json::from_value::<Vec<crate::domain::language::TextEdit>>(result).unwrap();
    let formatted = crate::domain::language::apply_edits(original, &edits).unwrap();
    assert!(formatted.contains('\n'));
    assert_eq!(
        serde_json::from_str::<Value>(&formatted).unwrap(),
        serde_json::from_str::<Value>(original).unwrap()
    );
    assert!(!path.exists(), "formatting must not save the document");
}

/// Run the official package repository scenarios through the same service as the editor.
#[tokio::test]
#[ignore = "requires the official language packages, fixtures, adapter and external toolchains"]
async fn official_language_pack_scenarios() {
    #[derive(serde::Deserialize)]
    struct Scenario {
        project: String,
        file: String,
        method: String,
        marker: Option<String>,
        #[serde(default)]
        offset: usize,
        replace: Option<String>,
        with: Option<String>,
        message: Option<String>,
        target: Option<String>,
        label: Option<String>,
    }
    let var = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let packages = var("IWE_LANGUAGE_PACK_SOURCES");
    let workspace = var("IWE_LANGUAGE_PACK_FIXTURES").canonicalize().unwrap();
    let adapter = var("IWE_LANGUAGE_ADAPTER");
    let mut descriptors = Vec::new();
    for item in std::fs::read_dir(packages.join("packages")).unwrap() {
        let path = item.unwrap().path().join("language.json");
        if path.is_file() {
            descriptors.push((path, adapter.clone(), true));
        }
    }
    descriptors.sort();
    let profiles = Arc::new(routing::load(descriptors).unwrap());
    let mut cases = Vec::<Scenario>::new();
    for file in ["tests/scenarios.json", "tests/analysis.json"] {
        cases.extend(
            serde_json::from_slice::<Vec<Scenario>>(&std::fs::read(packages.join(file)).unwrap())
                .unwrap(),
        );
    }
    assert!(!cases.is_empty());
    let mut service = Service::with_packs(profiles, None);
    let mut failures = Vec::new();
    for case in cases {
        let root = workspace.join(&case.project);
        let server_root = url::Url::from_directory_path(&root)
            .unwrap()
            .to_file_path()
            .unwrap();
        let file = root.join(&case.file);
        let mut text = std::fs::read_to_string(&file).unwrap();
        if let Some(replace) = &case.replace {
            assert!(text.contains(replace));
            text = text.replacen(replace, case.with.as_ref().unwrap(), 1);
        }
        let marker = case.marker.as_deref().unwrap_or_default();
        let offset = text.find(marker).unwrap()
            + marker
                .chars()
                .take(case.offset)
                .map(char::len_utf8)
                .sum::<usize>();
        let prefix = &text[..offset];
        let pos = Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        };
        service
            .maintain(&workspace, vec![(file.clone(), Arc::new(text.clone()))])
            .await;
        let mut detail = String::new();
        let method = format!("textDocument/{}", case.method);
        let mut passed = false;
        for _ in 0..15 {
            match service
                .request(&workspace, &file, &text, pos, method.as_str())
                .await
            {
                Ok(value) => {
                    let array = value.as_array().or_else(|| value["items"].as_array());
                    let singleton = vec![value.clone()];
                    let entries = array.unwrap_or(&singleton);
                    passed = entries.iter().any(|entry| {
                        if let Some(message) = &case.message {
                            return entry["message"]
                                .as_str()
                                .is_some_and(|value| value.contains(message));
                        }
                        if let Some(label) = &case.label {
                            return entry["label"].as_str() == Some(label);
                        }
                        let Some(target) = &case.target else {
                            return false;
                        };
                        let Some(path) = entry["uri"]
                            .as_str()
                            .or_else(|| entry["targetUri"].as_str())
                            .and_then(|uri| url::Url::parse(uri).ok())
                            .and_then(|uri| uri.to_file_path().ok())
                        else {
                            return false;
                        };
                        if let Some((start, end)) = target.split_once('*') {
                            path.starts_with(server_root.join(start))
                                && path.ends_with(end.trim_start_matches('/'))
                        } else {
                            path == server_root.join(target)
                        }
                    });
                    detail = format!(
                        "{} results: {:?}",
                        entries.len(),
                        entries
                            .iter()
                            .take(8)
                            .map(|entry| entry["label"]
                                .as_str()
                                .or_else(|| entry["message"].as_str())
                                .or_else(|| entry["uri"].as_str())
                                .or_else(|| entry["targetUri"].as_str()))
                            .collect::<Vec<_>>()
                    );
                    if passed {
                        break;
                    }
                }
                Err(e) => detail = e.to_string(),
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        eprintln!(
            "{} {} {} {:?} passed={passed}",
            case.project,
            case.method,
            case.file,
            case.label
                .as_ref()
                .or(case.target.as_ref())
                .or(case.message.as_ref())
        );
        if !passed {
            failures.push(format!(
                "{} {} {}: {detail}",
                case.project, case.method, marker
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn cancelled_service_declines_queued_requests() {
    let mut service = Service::default();
    service.cancellation().cancel();
    let error = service
        .request(
            Path::new("/project"),
            Path::new("/project/file.vue"),
            "",
            Position {
                line: 0,
                character: 0,
            },
            "textDocument/definition",
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}

#[tokio::test]
#[ignore = "requires an installed TypeScript server and the official TypeScript language profile"]
async fn typescript_pack_uses_unsaved_siblings_for_diagnostics_and_references() {
    let source =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").expect("package repository"));
    let pack = routing::load(vec![(
        source.join("packages/typescript/language.json"),
        PathBuf::new(),
        true,
    )])
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().canonicalize().unwrap();
    let root = workspace.join("frontend");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions":{"strict":true}}"#,
    )
    .unwrap();
    let app = root.join("app.ts");
    let model = root.join("models.ts");
    let saved = Arc::new("export const current = 0;\n".to_owned());
    std::fs::write(&model, saved.as_str()).unwrap();
    let text =
        Arc::new("import { current } from './models';\nconst bad: number = current;\n".to_owned());
    let live = Arc::new("\n\nexport const current = 'hello';\n".to_owned());
    std::fs::write(&app, text.as_str()).unwrap();
    let mut service = Service::with_packs(Arc::new(pack), None);
    let pos = Position {
        line: 1,
        character: 23,
    };
    let model_uri = url::Url::from_file_path(&model).unwrap().to_string();
    let points_to_model = |targets: &Value, line: u32| {
        targets.as_array().unwrap().iter().any(|location| {
            let uri = location.get("targetUri").or_else(|| location.get("uri"));
            let range = location
                .get("targetSelectionRange")
                .or_else(|| location.get("range"));
            uri.and_then(Value::as_str)
                .is_some_and(|uri| super::super::same_document(uri, &model_uri))
                && range.is_some_and(|range| range["start"]["line"] == line)
        })
    };
    service
        .maintain(
            &workspace,
            vec![(app.clone(), text.clone()), (model.clone(), saved.clone())],
        )
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let answer = service
                .request(&workspace, &app, &text, pos, "textDocument/definition")
                .await
                .unwrap();
            if points_to_model(&answer, 0) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("index the saved TypeScript project");
    service
        .maintain(
            &workspace,
            vec![(app.clone(), text.clone()), (model.clone(), live.clone())],
        )
        .await;
    let targets = service
        .request(&workspace, &app, &text, pos, "textDocument/definition")
        .await
        .unwrap();
    assert!(points_to_model(&targets, 2), "{targets}");
    let refs = service
        .request(
            &workspace,
            &model,
            &live,
            Position {
                line: 2,
                character: 15,
            },
            "textDocument/references",
        )
        .await
        .unwrap();
    let app_uri = url::Url::from_file_path(&app).unwrap().to_string();
    assert!(refs.as_array().unwrap().iter().any(|location| {
        location["uri"]
            .as_str()
            .is_some_and(|uri| super::super::same_document(uri, &app_uri))
            && location["range"]["start"]["line"] == 1
    }));
    let mut errors = Value::Null;
    for _ in 0..20 {
        errors = service
            .request(&workspace, &app, &text, pos, "textDocument/diagnostic")
            .await
            .unwrap();
        if errors
            .as_array()
            .is_some_and(|items| items.iter().any(|e| e["code"] == 2322))
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    assert!(
        errors.as_array().unwrap().iter().any(|e| e["code"] == 2322),
        "{errors}"
    );
    assert_eq!(std::fs::read_to_string(model).unwrap(), saved.as_str());
}
