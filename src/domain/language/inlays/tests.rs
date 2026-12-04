use super::*;
use serde_json::json;

fn pos(line: u32, character: u32) -> Position {
    Position { line, character }
}

#[test]
fn maps_visible_utf16_positions_to_source_bytes_and_preserves_label_order() {
    let text = "other\r\n🐚value = scale(2)\r\nend";
    let range = Range {
        start: pos(1, 2),
        end: pos(1, 17),
    };
    let labels = json!([
        {"position":pos(1,16),"kind":2,"label":"count:","paddingRight":true},
        {"position":pos(1,7),"kind":1,"label":[{"value":": "},{"value":"Size"}]},
        {"position":pos(1,7),"kind":1,"label":"alias","paddingLeft":true},
        {"position":pos(1,1),"kind":2,"label":"split surrogate"},
        {"position":pos(1,0),"kind":1,"label":"before range"},
        {"position":pos(2,0),"kind":2,"label":"outside"},
        {"position":pos(1,18),"kind":1,"label":"after range"},
        {"position":pos(1,7),"kind":1,"label":[{"value":""},{}]},
        {"position":pos(1,7),"kind":1,"label":"two\nlines"},
        {"position":pos(1,7),"kind":9,"label":"unsupported"}
    ]);
    let hints = decode(text, range, &labels);
    let row = &hints[&1];
    let source = text.lines().nth(1).unwrap();
    assert_eq!(hints.len(), 1);
    assert_eq!(row.len(), 3);
    assert_eq!(
        row[0],
        Hint {
            byte: "🐚value".len(),
            kind: Kind::Type,
            label: ": Size".into()
        }
    );
    assert_eq!(row[1].label, " alias");
    assert_eq!(&source[row[2].byte..], "2)");
    assert_eq!(row[2].label, "count: ");
}

#[test]
fn rejects_split_surrogates_line_terminators_and_reversed_ranges() {
    let text = "🐚\r\nlast";
    let labels = json!([
        {"position":pos(0,1),"kind":1,"label":"bad"},
        {"position":pos(0,3),"kind":2,"label":"bad"},
        {"position":pos(0,2),"kind":1,"label":": Shell"}
    ]);
    let range = Range {
        start: pos(0, 0),
        end: pos(1, 4),
    };
    let hints = decode(text, range, &labels);
    assert_eq!(hints[&0].len(), 1);
    assert_eq!(hints[&0][0].byte, "🐚".len());
    assert!(
        decode(
            text,
            Range {
                start: range.end,
                end: range.start
            },
            &labels
        )
        .is_empty()
    );
}
