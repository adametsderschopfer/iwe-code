use super::*;

fn example(marked: &str, styled: bool, emotion: bool) -> Option<Block> {
    let (left, right) = marked.split_once('|').unwrap();
    let position = Position {
        line: left.matches('\n').count() as u32,
        character: left.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
    };
    let text = format!("{left}{right}");
    let tree = parse(&text, Language::TypeScriptReact)?;
    at(&tree, &text, position, styled, emotion)
}

#[test]
fn tracks_css_only_in_imported_tags_and_skips_typescript_interpolations() {
    let import =
        "import make, { css as sheet } from 'styled-components/native';\r\nconst emoji = '🎨'; ";
    for body in [
        "const X = make.View`co|lor: red`;",
        "const X = sheet`color: ${theme.color}; back|ground: red`;",
        "const X = make(View)<Props>`co|lor: red`;",
    ] {
        let block = example(&format!("{import}{body}"), true, false).unwrap();
        assert!(block.text.contains("red"));
        assert!(!block.text.contains("theme.color"));
    }
    for body in [
        "const X = sheet`color: ${theme.co|lor};`;",
        "const X = `colo|r: red`;",
        "function x(sheet: Tag) { return sheet`co|lor: red`; }",
        "function x() { const sheet = custom; return sheet`co|lor: red`; }",
        "const X = other.div`co|lor: red`;",
    ] {
        assert!(
            example(&format!("{import}{body}"), true, false).is_none(),
            "{body}"
        );
    }
}

#[test]
fn emotion_aliases_preserve_utf16_columns_and_separate_multiple_templates() {
    let head = "import { css as rules } from '@emotion/react';\r\nconst emoji = '🎨'; ";
    let body = "const A = rules`color: red`; const B = rules`&:hover { co|lor: blue }`;";
    let input = format!("{head}{body}");
    let block = example(&input, false, true).unwrap();
    assert!(!block.text.contains("red"));
    let pos = |line: &str| {
        line.split("color: blue")
            .next()
            .unwrap()
            .encode_utf16()
            .count()
    };
    assert_eq!(
        pos(input.replace('|', "").lines().last().unwrap()),
        pos(block.text.lines().last().unwrap())
    );
    assert!(example(&input, true, false).is_none());
}

#[test]
fn angular_decorator_projects_only_static_styles_literals_from_the_imported_component() {
    for (decorator, works) in [
        ("@Card({styles: ['button { color: red }']})", true),
        ("@Card({styles: `button { color: red }`})", true),
        ("@Card({styles: [make('button { color: red }')]})", false),
        ("@Card({template: 'button { color: red }'})", false),
        ("@Other({styles: ['button { color: red }']})", false),
        ("Card({styles: ['button { color: red }']})", false),
    ] {
        let src = format!(
            "import {{ Component as Card }} from '@angular/core';\n{decorator}\nclass Sample {{}}"
        );
        let tree = parse(&src, Language::TypeScript).unwrap();
        let pos = Position {
            line: 1,
            character: decorator.find("color").unwrap() as u32 + 1,
        };
        let block = angular::at(&tree, &src, pos);
        assert_eq!(block.is_some(), works, "{decorator}");
        if let Some(block) = block {
            assert_eq!(
                block.text.lines().nth(1).unwrap().find("color"),
                decorator.find("color")
            );
            assert!(!block.text.contains("Card"));
        }
    }
}
