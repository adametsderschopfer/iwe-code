//! Map grammar scopes to stable theme roles across editor surfaces.

use super::Tone;
use crate::domain::theme::ColorRole;
use two_face::re_exports::syntect::highlighting::{
    Color as SyntaxColor, StyleModifier, Theme, ThemeItem, ThemeSettings,
};

pub(crate) const TEXT: Tone = Tone(ColorRole::SyntaxText);
pub(crate) const KEYWORD: Tone = Tone(ColorRole::SyntaxKeyword);
pub(crate) const FUNCTION: Tone = Tone(ColorRole::SyntaxFunction);
pub(crate) const TYPE: Tone = Tone(ColorRole::SyntaxType);
pub(crate) const NAMESPACE: Tone = Tone(ColorRole::SyntaxNamespace);
pub(crate) const CONSTANT: Tone = Tone(ColorRole::SyntaxConstant);
pub(crate) const LIFETIME: Tone = Tone(ColorRole::SyntaxLifetime);
pub(crate) const MACRO: Tone = Tone(ColorRole::SyntaxMacro);
pub(crate) const METHOD: Tone = Tone(ColorRole::SyntaxMethod);
pub(crate) const VARIABLE: Tone = Tone(ColorRole::SyntaxVariable);
pub(crate) const MUTABLE_VARIABLE: Tone = Tone(ColorRole::SyntaxMutableVariable);
pub(crate) const TYPE_PARAMETER: Tone = Tone(ColorRole::SyntaxTypeParameter);
pub(crate) const STRING: Tone = Tone(ColorRole::SyntaxString);
pub(crate) const COMMENT: Tone = Tone(ColorRole::SyntaxComment);
pub(crate) const NUMBER: Tone = Tone(ColorRole::SyntaxNumber);
pub(crate) const PARAMETER: Tone = Tone(ColorRole::SyntaxParameter);
pub(crate) const FIELD: Tone = Tone(ColorRole::SyntaxField);
pub(crate) const ESCAPE: Tone = Tone(ColorRole::SyntaxEscape);
pub(crate) const DECORATOR: Tone = Tone(ColorRole::SyntaxDecorator);

pub(super) const ROLES: &[Tone] = &[
    TEXT,
    KEYWORD,
    FUNCTION,
    TYPE,
    NAMESPACE,
    CONSTANT,
    LIFETIME,
    MACRO,
    STRING,
    COMMENT,
    NUMBER,
    PARAMETER,
    FIELD,
    ESCAPE,
    DECORATOR,
    METHOD,
    VARIABLE,
    TYPE_PARAMETER,
    MUTABLE_VARIABLE,
];

pub(crate) fn semantic(role: crate::domain::language::semantic::Role) -> Tone {
    use crate::domain::language::semantic::Role;
    match role {
        Role::Type => TYPE,
        Role::TypeParameter => TYPE_PARAMETER,
        Role::Namespace => NAMESPACE,
        Role::Function => FUNCTION,
        Role::Method => METHOD,
        Role::Field => FIELD,
        Role::Parameter => PARAMETER,
        Role::Variable => VARIABLE,
        Role::MutableVariable => MUTABLE_VARIABLE,
        Role::Constant => CONSTANT,
        Role::Macro => MACRO,
        Role::Lifetime => LIFETIME,
        Role::Attribute => DECORATOR,
    }
}

// Syntect returns colors. Encode the role independently of the user's theme.
fn color(tone: Tone) -> SyntaxColor {
    let index = ROLES
        .iter()
        .position(|role| *role == tone)
        .expect("Known syntax role");
    SyntaxColor {
        r: u8::try_from(index).expect("Syntax role fits in one byte"),
        g: 0,
        b: 0,
        a: 255,
    }
}

pub(crate) fn tone(color: SyntaxColor) -> Tone {
    ROLES.get(usize::from(color.r)).copied().unwrap_or(TEXT)
}

pub(crate) fn palette() -> Theme {
    let rules = [
        ("comment", COMMENT),
        ("keyword, storage, constant.language", KEYWORD),
        ("string, constant.other", STRING),
        ("constant.numeric", NUMBER),
        (
            "entity.name.function, support.function, variable.function",
            FUNCTION,
        ),
        (
            "entity.name.type, support.type, entity.other.inherited-class, entity.name.class, entity.name.interface, entity.name.trait, entity.name.struct, entity.name.enum, entity.name.impl.rust, storage.type.go, storage.type.php, storage.type.rust",
            TYPE,
        ),
        (
            "entity.name.namespace, support.other.namespace.php, entity.name.module",
            NAMESPACE,
        ),
        (
            "entity.name.constant, variable.other.constant, constant.other.php, constant.other.rust, constant.other.go",
            CONSTANT,
        ),
        (
            "storage.modifier.lifetime.rust, entity.name.lifetime.rust",
            LIFETIME,
        ),
        ("support.macro.rust, entity.name.macro.rust", MACRO),
        ("variable.parameter", PARAMETER),
        (
            "variable.other.member, variable.other.property, entity.name.tag",
            FIELD,
        ),
        (
            "entity.other.attribute-name, support.type.property-name, meta.mapping.key string",
            FUNCTION,
        ),
        ("constant.character.escape, string.regexp", ESCAPE),
        (
            "meta.annotation, meta.function.decorator, entity.name.function.decorator, punctuation.definition.annotation",
            DECORATOR,
        ),
        ("keyword.operator", TEXT),
        (
            "keyword.operator.word, keyword.operator.logical.python",
            KEYWORD,
        ),
        (
            "source.css support.function, source.css entity.other.attribute-name",
            PARAMETER,
        ),
    ];
    Theme {
        name: Some("Gerry Darcula".to_owned()),
        settings: ThemeSettings {
            foreground: Some(color(TEXT)),
            ..Default::default()
        },
        scopes: rules
            .into_iter()
            .map(|(scope, foreground)| ThemeItem {
                scope: scope.parse().expect("Valid embedded syntax scopes"),
                style: StyleModifier {
                    foreground: Some(color(foreground)),
                    ..Default::default()
                },
            })
            .collect(),
        ..Default::default()
    }
}
