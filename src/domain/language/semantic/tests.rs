use super::*;

#[test]
fn variable_modifiers_and_typescript_members_keep_their_own_roles() {
    let kinds = ["variable", "property", "member"].map(str::to_owned);
    let modifiers = ["readonly", "deprecated", "mutable"].map(str::to_owned);
    let tokens = Tokens::decode(
        "row row row row row",
        &kinds,
        &modifiers,
        &[
            0, 0, 3, 0, 4, 0, 4, 3, 0, 1, 0, 4, 3, 0, 0, 0, 4, 3, 1, 1, 0, 4, 3, 2, 0,
        ],
    )
    .unwrap();
    assert_eq!(
        tokens.line(0),
        &[
            (0..3, Role::MutableVariable),
            (4..7, Role::Constant),
            (8..11, Role::Variable),
            (12..15, Role::Field),
            (16..19, Role::Method)
        ]
    );
}

#[test]
fn relative_positions_follow_utf16_and_the_servers_legend() {
    let kinds = ["unknown", "method", "type"].map(str::to_owned);
    let source = "😀 Ёж.y()\r\n\n字段 Foo";
    let data = [0, 0, 2, 0, 0, 0, 3, 2, 2, 0, 0, 3, 1, 1, 0, 2, 3, 3, 2, 0];
    let tokens = Tokens::decode(source, &kinds, &[], &data).unwrap();
    assert_eq!(
        tokens.line(0),
        &[(5..9, Role::Type), (10..11, Role::Method)]
    );
    assert!(tokens.line(1).is_empty());
    assert_eq!(tokens.line(2), &[(7..10, Role::Type)]);
    for malformed in [
        &[0, 1, 1, 0, 0][..],
        &[0, 0, 1, 0, 0],
        &[3, 0, 1, 0, 0],
        &[0, 0, 2, 3, 0],
        &[0, 0, 2, 0],
    ] {
        assert!(Tokens::decode(source, &kinds, &[], malformed).is_none());
    }
}

#[test]
fn deprecation_tracks_the_server_legend_and_utf16_ranges() {
    let types = ["method".to_owned()];
    let modifiers = ["declaration", "mutable", "deprecated"].map(str::to_owned);
    let tokens = Tokens::decode(
        "🐦 old new",
        &types,
        &modifiers,
        &[0, 3, 3, 0, 5, 0, 4, 3, 0, 2],
    )
    .unwrap();
    assert_eq!(tokens.deprecated(0).len(), 1);
    assert_eq!(tokens.deprecated(0)[0], 5..8);
    assert_eq!(tokens.line(0)[1].1, Role::Method);
}
