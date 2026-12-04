use super::*;

fn existing_file_from_uri(uri: &str) -> PathBuf {
    url::Url::parse(uri)
        .unwrap()
        .to_file_path()
        .unwrap()
        .canonicalize()
        .unwrap()
}

#[tokio::test]
#[ignore = "requires installed Rust, Go and TypeScript servers and their official profiles"]
async fn project_servers_distinguish_shadowing_and_member_roles() {
    use crate::domain::language::semantic::Role;
    use Role::{Constant, Field, Method, MutableVariable, Namespace, Parameter, Type, Variable};
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        &'a [(usize, &'a str, usize, Role)],
    );
    let cases: &[Case<'_>] = &[
        (
            "rust",
            "src/lib.rs",
            "Cargo.toml",
            "[package]\nname='roles'\nversion='0.1.0'\nedition='2021'\n",
            "enum State { Ready }\nfn sample(){ let mut total=0; total+=1; let _copy=total; let _=State::Ready; }",
            &[
                (0, "State", 0, Type),
                (0, "Ready", 0, Constant),
                (1, "total", 0, MutableVariable),
                (1, "total", 1, MutableVariable),
                (1, "total", 2, MutableVariable),
                (1, "Ready", 0, Constant),
            ],
        ),
        (
            "go",
            "demo.go",
            "go.mod",
            "module example.org/roles\n\ngo 1.24\n",
            "package demo\nimport \"fmt\"\nfunc sample(){ fmt.Println(1); { fmt:=2; _=fmt }; fmt.Println(3) }",
            &[
                (2, "fmt", 0, Namespace),
                (2, "fmt", 1, Variable),
                (2, "fmt", 2, Variable),
                (2, "fmt", 3, Namespace),
            ],
        ),
        (
            "typescript",
            "demo.ts",
            "tsconfig.json",
            "{}",
            "class Box { readonly count = 1; draw(count: number) { return this.count + count; } }\nconst value = new Box(); value.draw(1);",
            &[
                (0, "count", 0, Field),
                (0, "count", 1, Parameter),
                (0, "count", 2, Field),
                (0, "count", 3, Parameter),
                (0, "draw", 0, Method),
                (1, "value", 0, Constant),
                (1, "draw", 0, Method),
            ],
        ),
        (
            "typescript",
            "demo.mjs",
            "jsconfig.json",
            "{}",
            "class Box { count = 1; draw(count) { return this.count + count; } }\nconst value = new Box(); value.draw(2);",
            &[
                (0, "count", 0, Field),
                (0, "count", 1, Parameter),
                (0, "count", 2, Field),
                (0, "count", 3, Parameter),
                (0, "draw", 0, Method),
                (1, "value", 0, Constant),
                (1, "draw", 0, Method),
            ],
        ),
    ];
    let packs_dir =
        PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap()).join("packages");
    for &(id, name, manifest, config, source, expected) in cases {
        let project = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(project.path()).unwrap();
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(root.join(manifest), config).unwrap();
        std::fs::write(&path, source).unwrap();
        let packs = routing::load(vec![(
            packs_dir.join(id).join("language.json"),
            PathBuf::new(),
            true,
        )])
        .unwrap();
        let mut service = Service::with_packs(Arc::new(packs), None);
        let ranges: Vec<_> = expected
            .iter()
            .map(|&(row, name, index, role)| {
                let (start, _) = source
                    .lines()
                    .nth(row)
                    .unwrap()
                    .match_indices(name)
                    .nth(index)
                    .unwrap();
                (row, start..start + name.len(), role)
            })
            .collect();
        let mut missing = Vec::new();
        for _ in 0..16 {
            let _ = service
                .request(
                    &root,
                    &path,
                    source,
                    Position {
                        line: 0,
                        character: 0,
                    },
                    "textDocument/diagnostic",
                )
                .await;
            let tokens = service.semantic_tokens(&root, &path, source).await;
            missing = ranges
                .iter()
                .filter(|(row, span, role)| {
                    !tokens
                        .as_ref()
                        .is_some_and(|tokens| tokens.line(*row).contains(&(span.clone(), *role)))
                })
                .collect();
            if missing.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
        assert!(missing.is_empty(), "{name}: {missing:?}");
    }
}

#[tokio::test]
#[ignore = "requires official Rust, Go, PHP and TypeScript profiles and their local servers"]
async fn official_servers_highlight_types_in_open_buffers() {
    use crate::domain::language::semantic::Role;
    let source = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let cases = [
        (
            "rust",
            "src/lib.rs",
            "Cargo.toml",
            "[package]\nname='badges'\nversion='0.1.0'\nedition='2021'\n",
            "pub struct Badge;",
        ),
        (
            "go",
            "badge.go",
            "go.mod",
            "module example.org/badges\n\ngo 1.24\n",
            "package badges\n\ntype Badge struct{}",
        ),
        (
            "php",
            "badge.php",
            "composer.json",
            "{}",
            "<?php\nclass Badge {}",
        ),
        (
            "typescript",
            "badge.ts",
            "tsconfig.json",
            "{}",
            "export class Badge {}",
        ),
        (
            "typescript",
            "badge.js",
            "jsconfig.json",
            "{}",
            "export class Badge {}",
        ),
    ];
    let mut missing = Vec::new();
    for (id, name, manifest, config, text) in cases {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(root.join(manifest), config).unwrap();
        std::fs::write(&path, text).unwrap();
        let profile = source.join("packages").join(id).join("language.json");
        let packs = routing::load(vec![(profile, PathBuf::new(), true)]).unwrap();
        let mut service = Service::with_packs(Arc::new(packs), None);
        let row = text.lines().count() - 1;
        let start = text.lines().last().unwrap().find("Badge").unwrap();
        let target = (start..start + 5, Role::Type);
        let mut found = false;
        for _ in 0..16 {
            let _ = service
                .request(
                    &root,
                    &path,
                    text,
                    Position {
                        line: row as u32,
                        character: start as u32,
                    },
                    "textDocument/diagnostic",
                )
                .await;
            if service
                .semantic_tokens(&root, &path, text)
                .await
                .is_some_and(|tokens| tokens.line(row).contains(&target))
            {
                found = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
        if found {
            eprintln!("Verified semantic type at {name}:{}:{start}", row + 1);
        } else {
            missing.push(name);
        }
        let pos = Position {
            line: row as u32,
            character: start as u32,
        };
        for workspace in [false, true] {
            let query_name = if workspace {
                "workspace/symbol"
            } else {
                "textDocument/documentSymbol"
            };
            let mut last = String::new();
            let mut matched = false;
            for _ in 0..16 {
                let query = if workspace {
                    Query::WorkspaceSymbols("Badge", tokio_util::sync::CancellationToken::new())
                } else {
                    Query::Method(query_name)
                };
                let result = service.request(&root, &path, text, pos, query).await;
                if let Ok(value) = &result {
                    let symbols = crate::domain::language::symbols::read(
                        value,
                        (!workspace).then_some(&path),
                    );
                    if let Some(item) = symbols
                        .iter()
                        .find(|item| item.name == "Badge" && item.path == path)
                    {
                        let selection = if workspace {
                            service
                                .symbol_selection(
                                    &root,
                                    item,
                                    tokio_util::sync::CancellationToken::new(),
                                )
                                .await
                        } else {
                            Some(item.range)
                        };
                        matched = selection.is_some_and(|range| {
                            range.start == pos && range.end.character == pos.character + 5
                        });
                    }
                    if matched {
                        break;
                    }
                    last = value.to_string();
                } else {
                    last = format!("{result:?}");
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            if matched {
                eprintln!("Verified {query_name} in {name}");
            } else {
                eprintln!("Unresolved {query_name} in {name}: {last}");
                missing.push(name);
            }
        }
    }
    assert!(missing.is_empty(), "Missing language results: {missing:?}");
}

#[tokio::test]
async fn asset_definitions_use_the_current_draft_without_a_language_server() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir(root.join("public")).unwrap();
    let image = root.join("public/badge logo.svg");
    std::fs::write(&image, "<svg/>").unwrap();
    let mut service = Service::default();
    for (name, text) in [
        (
            "view.tsx",
            "const icon = <img src='/badge%20logo.svg?raw#mark' />;",
        ),
        (
            "app.css",
            "a { background: url('/badge%20logo.svg?raw#mark') }",
        ),
        (
            "app.scss",
            ".card { .logo { background: url(/badge%20logo.svg?raw#mark) } }",
        ),
        (
            "app.vue",
            "<template><img src='/badge%20logo.svg?raw#mark'></template>",
        ),
    ] {
        let file = root.join(name);
        std::fs::write(&file, "").unwrap();
        let position = Position {
            line: 0,
            character: text.find("logo.svg").unwrap() as u32,
        };
        let found = service
            .request(root, &file, text, position, "textDocument/definition")
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            url::Url::parse(found[0]["uri"].as_str().unwrap())
                .unwrap()
                .to_file_path()
                .unwrap(),
            dunce::canonicalize(&image).unwrap(),
            "{name}"
        );
        let missing = text.replace("logo.svg", "gone.svg");
        let found = service
            .request(root, &file, &missing, position, "textDocument/definition")
            .await
            .unwrap();
        assert_eq!(found, json!([]), "{name}");
    }
    assert!(service.clients.is_empty());
}

#[test]
fn diagnostics_merge_matching_rules_across_sources_and_preserve_distinct_warnings() {
    let warning = json!({
        "range":{"start":{"line":1,"character":4},"end":{"line":1,"character":8}},
        "message":"Unsupported property","severity":2,"code":"unsupported","source":"css"
    });
    let mut second = warning.clone();
    second["source"] = json!("stylelint");
    let mut other_rule = second.clone();
    other_rule["code"] = json!("project-browser");
    let mut other_line = second.clone();
    other_line["range"]["start"]["line"] = json!(2);
    other_line["range"]["end"]["line"] = json!(2);
    let mut target = vec![warning.clone()];
    merge_diagnostics(
        &mut target,
        &[second, other_rule.clone(), other_line.clone()],
    );
    assert_eq!(target, [warning, other_rule, other_line]);
}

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
#[ignore = "requires the official TypeScript pack and typescript-language-server"]
async fn typescript_follows_declaration_maps_when_the_package_ships_the_source() {
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let pack = routing::load(vec![(
        packages.join("packages/typescript/language.json"),
        PathBuf::new(),
        true,
    )])
    .unwrap();
    let mut service = Service::with_packs(Arc::new(pack), None);
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    std::fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
    )
    .unwrap();
    let text = "import { themeToken as first } from 'includes-source';\nimport { themeToken as second } from 'types-only';\nexport const colors = [first, second];\n";
    let app = root.join("app.ts");
    std::fs::write(&app, text).unwrap();
    let mut expected_targets = Vec::new();
    for (package, ships_source) in [("includes-source", true), ("types-only", false)] {
        let library = root.join("node_modules").join(package);
        let dist = library.join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(
            library.join("package.json"),
            json!({"name":package,"exports":{".":{"types":"./dist/index.d.ts"}}}).to_string(),
        )
        .unwrap();
        let declaration = dist.join("index.d.ts");
        // Both outputs come from tsc --declaration --declarationMap --emitDeclarationOnly.
        std::fs::write(
            &declaration,
            "export declare const themeToken = \"blue\";\n//# sourceMappingURL=index.d.ts.map",
        )
        .unwrap();
        let map = json!({
            "version": 3,
            "file": "index.d.ts",
            "sourceRoot": "",
            "sources": ["../src/index.ts"],
            "names": [],
            "mappings": "AAEA,eAAO,MAAM,UAAU,SAAS,CAAC"
        });
        std::fs::write(dist.join("index.d.ts.map"), map.to_string()).unwrap();
        let source = library.join("src/index.ts");
        let (expected, line) = if ships_source {
            std::fs::create_dir_all(source.parent().unwrap()).unwrap();
            std::fs::write(
                &source,
                "// Package source\n\nexport const themeToken = \"blue\";\n",
            )
            .unwrap();
            (source, 2)
        } else {
            (declaration, 0)
        };
        expected_targets.push((package, expected, line));
    }
    for (index, (package, expected, line)) in expected_targets.into_iter().enumerate() {
        let position = Position {
            line: index as u32,
            character: 13,
        };
        let targets = service
            .request(&root, &app, text, position, "textDocument/definition")
            .await
            .unwrap();
        let expected_uri = url::Url::from_file_path(expected).unwrap();
        assert!(
            targets.as_array().unwrap().iter().any(|item| {
                item.get("targetUri")
                    .or_else(|| item.get("uri"))
                    .and_then(Value::as_str)
                    .is_some_and(|uri| super::super::same_document(uri, expected_uri.as_str()))
                    && item
                        .get("targetSelectionRange")
                        .or_else(|| item.get("range"))
                        .is_some_and(|range| range["start"]["line"] == line)
            }),
            "{package}: {targets}"
        );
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
        #[serde(rename = "targetLine")]
        target_line: Option<u64>,
        label: Option<String>,
        documentation: Option<String>,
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
                        if let Some(expected) = &case.documentation {
                            use crate::domain::language::hover::{Block, blocks};
                            return blocks(&entry["contents"]).iter().any(|block| match block {
                                Block::Markdown(text)
                                | Block::Plain(text)
                                | Block::Code { source: text, .. } => text.contains(expected),
                            });
                        }
                        if let Some(message) = &case.message {
                            return entry["message"]
                                .as_str()
                                .is_some_and(|value| value.contains(message));
                        }
                        if let Some(label) = &case.label {
                            return entry["label"].as_str() == Some(label);
                        }
                        if let Some(expected) = case.target_line {
                            let range = entry
                                .get("targetSelectionRange")
                                .or_else(|| entry.get("range"));
                            if range.and_then(|range| range["start"]["line"].as_u64())
                                != Some(expected)
                            {
                                return false;
                            }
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
                            let expected = server_root.join(target);
                            path == expected
                                || path
                                    .canonicalize()
                                    .ok()
                                    .zip(expected.canonicalize().ok())
                                    .is_some_and(|(actual, expected)| actual == expected)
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
                .or(case.documentation.as_ref())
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

#[test]
fn tagged_template_completion_edits_cannot_touch_interpolations_or_host_text() {
    use crate::domain::language::tagged_styles;
    let text =
        "import { css } from '@emotion/react';\r\nconst 🎨x = css`color: ${token}; padding: 2px;`;";
    let text = text.replace("🎨x", "title /*🎨*/");
    let line = text.lines().nth(1).unwrap();
    let position = |marker: &str| Position {
        line: 1,
        character: line[..line.find(marker).unwrap()].encode_utf16().count() as u32,
    };
    let tree = tagged_styles::parse(&text, Language::TypeScriptReact).unwrap();
    let block = tagged_styles::at(&tree, &text, position("padding"), false, true).unwrap();
    let range = |start: &str, end: &str| json!({"start":position(start), "end":position(end)});
    let allowed = range("padding", "2px");
    let crossing = range("color", "padding");
    assert!(edits_stay_in_block(
        &json!({"textEdit":{"range":allowed, "newText":"margin: "}}),
        &block
    ));
    assert!(!edits_stay_in_block(
        &json!({"textEdit":{"range":crossing, "newText":""}}),
        &block
    ));
    assert!(!edits_stay_in_block(
        &json!({"textEdit":{"insert":crossing, "replace":allowed}}),
        &block
    ));
    assert!(!edits_stay_in_block(
        &json!({"additionalTextEdits":[{"range":range("const", "title")}]}),
        &block
    ));
}

/// Exercise a mobile style rename and two simultaneous unsaved theme edits with real TypeScript.
#[tokio::test]
#[ignore = "requires prepared React Native fixtures and the TypeScript pack"]
async fn mobile_style_rename_and_unsaved_theme_definition() {
    use crate::domain::language::byte_offset;
    async fn wait_for_definition(
        service: &mut Service,
        project: &Path,
        path: &Path,
        text: &str,
        position: Position,
    ) -> Value {
        for _ in 0..20 {
            let result = service
                .request(project, path, text, position, "textDocument/definition")
                .await
                .unwrap();
            if result.as_array().is_some_and(|items| !items.is_empty()) {
                return result;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        panic!(
            "TypeScript did not resolve the symbol in {}",
            path.display()
        );
    }
    let packages = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let workspace = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap());
    let profiles = routing::load(vec![(
        packages.join("packages/typescript/language.json"),
        PathBuf::new(),
        true,
    )])
    .unwrap();
    let mut service = Service::with_packs(Arc::new(profiles), None);
    let position = |text: &str, marker: &str| {
        let prefix = &text[..text.find(marker).unwrap()];
        Position {
            line: prefix.matches('\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
        }
    };
    let native = workspace.join("react-native").canonicalize().unwrap();
    let app = native.join("App.tsx");
    let styles = native.join("styles.ts");
    let source = std::fs::read_to_string(&app).unwrap();
    let renaming = position(&source, "title}");
    wait_for_definition(&mut service, &native, &app, &source, renaming).await;
    let result = service
        .request(
            &native,
            &app,
            &source,
            renaming,
            Query::Rename("headingStyle"),
        )
        .await
        .unwrap();
    let mut changed_files = std::collections::BTreeSet::new();
    let mut inspect = |uri: &str, edits: &Value| {
        let file = existing_file_from_uri(uri);
        let original = std::fs::read_to_string(&file).unwrap();
        for edit in edits.as_array().unwrap() {
            assert_eq!(edit["newText"], "headingStyle");
            let range: crate::domain::language::Range =
                serde_json::from_value(edit["range"].clone()).unwrap();
            let token = &original[byte_offset(&original, range.start).unwrap()
                ..byte_offset(&original, range.end).unwrap()];
            assert_eq!(token, "title");
        }
        changed_files.insert(file);
    };
    if let Some(changes) = result["changes"].as_object() {
        for (uri, edits) in changes {
            inspect(uri, edits);
        }
    } else {
        for change in result["documentChanges"].as_array().unwrap() {
            inspect(
                change["textDocument"]["uri"].as_str().unwrap(),
                &change["edits"],
            );
        }
    }
    assert_eq!(changed_files, [app, styles].into_iter().collect());

    let uni = workspace
        .join("react-native-unistyles")
        .canonicalize()
        .unwrap();
    let style = uni.join("styles.ts");
    let theme = uni.join("theme.ts");
    let style_text = std::fs::read_to_string(&style)
        .unwrap()
        .replace("theme.colors.primary", "theme.colors.draftAccent");
    let theme_text = std::fs::read_to_string(&theme)
        .unwrap()
        .replace("primary:", "draftAccent:");
    service
        .maintain(
            &uni,
            vec![
                (style.clone(), Arc::new(style_text.clone())),
                (theme.clone(), Arc::new(theme_text.clone())),
            ],
        )
        .await;
    let value = wait_for_definition(
        &mut service,
        &uni,
        &style,
        &style_text,
        position(&style_text, "draftAccent"),
    )
    .await;
    let hits = value.as_array().unwrap();
    assert!(!hits.is_empty());
    for hit in hits {
        let uri = hit["uri"]
            .as_str()
            .or_else(|| hit["targetUri"].as_str())
            .unwrap();
        assert_eq!(existing_file_from_uri(uri), theme);
        let range: crate::domain::language::Range = serde_json::from_value(
            hit.get("targetSelectionRange")
                .unwrap_or(&hit["range"])
                .clone(),
        )
        .unwrap();
        assert_eq!(
            &theme_text[byte_offset(&theme_text, range.start).unwrap()
                ..byte_offset(&theme_text, range.end).unwrap()],
            "draftAccent"
        );
    }
    assert!(
        !std::fs::read_to_string(theme)
            .unwrap()
            .contains("draftAccent")
    );
}

#[test]
fn sass_import_document_links_use_utf16_ranges_and_local_targets() {
    let target = url::Url::from_file_path(std::env::temp_dir().join("_theme.scss")).unwrap();
    let links = json!([
        {"target": "https://sass-lang.com", "range": {"start": {"line": 1, "character": 1}, "end": {"line": 1, "character": 7}}},
        {"target": target.as_str(), "range": {"start": {"line": 2, "character": 5}, "end": {"line": 2, "character": 12}}}
    ]);
    let at = |line, character| Position { line, character };
    assert!(document_link_at(&links, at(1, 2)).is_none());
    assert_eq!(
        document_link_at(&links, at(2, 5)).unwrap()[0]["uri"],
        target.as_str()
    );
    assert!(document_link_at(&links, at(2, 12)).is_none());
}

#[tokio::test]
#[ignore = "requires TypeScript language server and the official React project"]
async fn react_prop_rename_edits_typed_and_javascript_callers_without_touching_unrelated_fields() {
    use crate::domain::language::{TextEdit, apply_edits};
    let fixtures = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap())
        .canonicalize()
        .unwrap();
    let root = fixtures.join("react").canonicalize().unwrap();
    let package = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap())
        .join("packages/typescript/language.json");
    let profiles = Arc::new(routing::load(vec![(package, PathBuf::new(), true)]).unwrap());
    let mut service = Service::with_packs(profiles, None);
    let path = root.join("src/UserCard.tsx");
    let source = std::fs::read_to_string(&path).unwrap();
    let prefix = &source[..source.find("displayName: string").unwrap() + 4];
    let position = Position {
        line: prefix.bytes().filter(|b| *b == b'\n').count() as u32,
        character: prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
    };
    let response = service
        .request(
            &fixtures,
            &path,
            &source,
            position,
            Query::Rename("screenName"),
        )
        .await
        .unwrap();
    let mut edits = std::collections::BTreeMap::new();
    if let Some(changes) = response["changes"].as_object() {
        for (uri, entry) in changes {
            edits.insert(uri.clone(), entry.clone());
        }
    } else {
        for entry in response["documentChanges"].as_array().unwrap() {
            edits.insert(
                entry["textDocument"]["uri"].as_str().unwrap().to_owned(),
                entry["edits"].clone(),
            );
        }
    }
    assert_eq!(edits.len(), 3);
    for (uri, entry) in edits {
        let file = existing_file_from_uri(&uri);
        let before = std::fs::read_to_string(&file).unwrap();
        let edits = serde_json::from_value::<Vec<TextEdit>>(entry).unwrap();
        let after = apply_edits(&before, &edits).unwrap();
        match file
            .strip_prefix(&root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/")
            .as_str()
        {
            "src/UserCard.tsx" => {
                assert!(after.contains("screenName: string"));
                assert!(after.contains("props.screenName"));
            }
            "src/App.tsx" => assert!(after.contains("<UserCard screenName=")),
            "src/Legacy.jsx" => {
                assert!(after.contains("<UserCard screenName={unrelated.displayName}"));
                assert!(after.contains("{ displayName: 'Independent' }"));
            }
            other => panic!("unexpected change in {other}"),
        }
    }
}

#[tokio::test]
#[ignore = "requires the official Tailwind 3/4, CSS projects and language servers"]
async fn tailwind_versions_and_css_completions_share_only_the_active_project() {
    let workspace = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_FIXTURES").unwrap())
        .canonicalize()
        .unwrap();
    let packs = PathBuf::from(std::env::var_os("IWE_LANGUAGE_PACK_SOURCES").unwrap());
    let profiles = |enabled| {
        Arc::new(
            routing::load(
                ["tailwind", "css"]
                    .into_iter()
                    .map(|p| {
                        (
                            packs.join(format!("packages/{p}/language.json")),
                            PathBuf::new(),
                            p != "tailwind" || enabled,
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        )
    };
    let mut service = Service::with_packs(profiles(true), None);
    for (project, token, foreign) in [
        ("tailwind-v3", "bg-orchid", "bg-fern"),
        ("tailwind-v4", "bg-fern", "bg-orchid"),
        ("tailwind-v3", "bg-orchid", "bg-fern"),
    ] {
        let file = workspace.join(project).join("index.html");
        let text = "<button class=\"bg-\">Try</button>";
        let pos = Position {
            line: 0,
            character: 18,
        };
        service
            .maintain(&workspace, vec![(file.clone(), Arc::new(text.into()))])
            .await;
        let mut result = Value::Null;
        for _ in 0..12 {
            result = service
                .request(&workspace, &file, text, pos, "textDocument/completion")
                .await
                .unwrap();
            let items = result
                .as_array()
                .or_else(|| result["items"].as_array())
                .unwrap();
            if items.iter().any(|i| i["label"] == token) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let items = result
            .as_array()
            .or_else(|| result["items"].as_array())
            .unwrap();
        assert!(
            items.iter().any(|i| i["label"] == token),
            "{project} {token}"
        );
        assert!(!items.iter().any(|i| i["label"] == foreign));
    }
    let file = workspace.join("tailwind-v4/app.css");
    let css = std::fs::read_to_string(&file).unwrap() + "\n@";
    let point = Position {
        line: css.lines().count() as u32 - 1,
        character: 1,
    };
    for enabled in [true, false] {
        let mut service = Service::with_packs(profiles(enabled), None);
        service
            .maintain(&workspace, vec![(file.clone(), Arc::new(css.clone()))])
            .await;
        for i in 0..12 {
            let value = service
                .request(&workspace, &file, &css, point, "textDocument/completion")
                .await
                .unwrap();
            let items = value
                .as_array()
                .or_else(|| value["items"].as_array())
                .unwrap();
            if enabled && !items.iter().any(|item| item["label"] == "@theme") && i < 11 {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
            assert_eq!(
                items
                    .iter()
                    .filter(|item| item["label"] == "@layer")
                    .count(),
                1
            );
            assert!(items.iter().any(|item| item["label"] == "@media"));
            assert_eq!(items.iter().any(|item| item["label"] == "@theme"), enabled);
            if enabled {
                let item = items.iter().find(|item| item["label"] == "@theme").unwrap();
                let resolver = service.completion_resolver().unwrap();
                let resolved = service
                    .resolve_completion(&resolver, item.clone())
                    .await
                    .unwrap();
                assert_eq!(resolved["label"], "@theme");
                assert_eq!(resolved["textEdit"]["newText"], "@theme");
            }
            break;
        }
    }
}
