use super::*;
use crate::domain::language::byte_offset;

#[test]
fn maps_typed_runtime_and_overload_events_to_original_vue_ranges() {
    for declaration in [
        "defineEmits<{ select: [id: number]; cancel: [] }>()",
        "defineEmits<{ (event: 'select', id: number): void }>()",
        "defineEmits(['select', 'cancel'])",
        "defineEmits({ select: (id:number) => id > 0 })",
    ] {
        let doc = format!(
            "<template><p>🌳</p></template>\n<script setup lang=\"ts\">\nconst emit = {declaration}\n</script>"
        );
        let ranges = declarations(&doc, "select");
        assert_eq!(ranges.len(), 1, "{declaration}");
        assert_eq!(
            &doc[byte_offset(&doc, ranges[0].start).unwrap()
                ..byte_offset(&doc, ranges[0].end).unwrap()],
            "select"
        );
        assert!(declarations(&doc, "other").is_empty());
    }
}

#[test]
fn kebab_case_binding_matches_a_camel_case_event_name() {
    let document = "<script setup>defineEmits<{ saveDraft: [] }>()</script>";
    assert_eq!(declarations(document, "save-draft").len(), 1);
    assert!(declarations(document, "save-final").is_empty());
}
