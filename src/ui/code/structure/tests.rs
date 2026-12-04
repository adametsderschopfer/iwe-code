use super::*;

#[test]
fn identical_php_names_follow_their_source_range_and_function_scope() {
    let source = r#"<?php
class User {
    public $name;
    function greet($name) {
        $local = $this->name;
        return new User(name: $name);
    }
    function other() { $name = 'Ada'; }
}
$name = 'Bob';
"#;
    let roles = Roles::parse("phtml", source);
    for (row, text, index, role) in [
        (2, "$name", 0, syntax::FIELD),
        (3, "$name", 0, syntax::PARAMETER),
        (4, "$local", 0, syntax::VARIABLE),
        (4, "name", 0, syntax::FIELD),
        (5, "name", 0, syntax::PARAMETER),
        (5, "$name", 0, syntax::PARAMETER),
        (7, "$name", 0, syntax::VARIABLE),
        (9, "$name", 0, syntax::VARIABLE),
    ] {
        let line = source.lines().nth(row).unwrap();
        let (start, _) = line.match_indices(text).nth(index).unwrap();
        assert!(
            roles.line(row).contains(&(start..start + text.len(), role)),
            "{line}: {:?}",
            roles.line(row)
        );
    }
}

#[test]
fn typescript_separates_type_and_value_positions_before_the_server_starts() {
    let text = "type Store<T> = { value: T };\nconst Store = class {};\nfunction use(input: Store<string>) {\n    let record = new Store();\n    return input.value;\n}";
    for extension in ["ts", "cts", "mts", "typescript"] {
        let roles = Roles::parse(extension, text);
        for (row, name, expected) in [
            (0, "Store", syntax::TYPE),
            (0, "T", syntax::TYPE_PARAMETER),
            (0, "value", syntax::FIELD),
            (1, "Store", syntax::CONSTANT),
            (2, "input", syntax::PARAMETER),
            (2, "Store", syntax::TYPE),
            (3, "record", syntax::VARIABLE),
            (3, "Store", syntax::TYPE),
            (4, "value", syntax::FIELD),
        ] {
            let start = text.lines().nth(row).unwrap().find(name).unwrap();
            assert!(
                roles
                    .line(row)
                    .contains(&(start..start + name.len(), expected)),
                "{extension} {name} {:?}",
                roles.line(row)
            );
        }
    }
}

#[test]
fn javascript_keeps_methods_private_fields_and_jsx_components_distinct() {
    let text = "class Notice {\n  #show = 'show';\n  show(show) { return this.#show; }\n}\nconst draw = () => <Card title={view.show()}><div /></Card>;";
    for extension in ["js", "mjs", "jsx", "tsx"] {
        let roles = Roles::parse(extension, text);
        for (row, name, occurrence, role) in [
            (1, "#show", 0, syntax::FIELD),
            (2, "show", 0, syntax::METHOD),
            (2, "show", 1, syntax::PARAMETER),
            (2, "#show", 0, syntax::FIELD),
            (4, "draw", 0, syntax::FUNCTION),
            (4, "Card", 0, syntax::TYPE),
            (4, "Card", 1, syntax::TYPE),
            (4, "show", 0, syntax::METHOD),
            (4, "title", 0, syntax::FIELD),
        ] {
            let (start, _) = text
                .lines()
                .nth(row)
                .unwrap()
                .match_indices(name)
                .nth(occurrence)
                .unwrap();
            assert!(
                roles.line(row).contains(&(start..start + name.len(), role)),
                "{extension} {name} {:?}",
                roles.line(row)
            );
        }
        for (row, name) in [(1, "'show'"), (4, "div")] {
            let start = text.lines().nth(row).unwrap().find(name).unwrap();
            assert!(
                roles
                    .line(row)
                    .iter()
                    .all(|(r, _)| r.end <= start || r.start >= start + name.len())
            );
        }
    }
}
