use super::*;
use crate::ui::code::snippets::Snippets;

#[test]
fn every_language_uses_the_active_palette_and_marks_the_exact_error() {
    let snippets = Snippets::default();
    for language in PreviewLanguage::ALL {
        let (_, extension, source) = language.sample();
        let mut palettes = Vec::new();
        for theme in [theme::Theme::Light, theme::Theme::Dark] {
            let spans = mark_error(snippets.spans(extension, source, &theme), source, &theme);
            assert_eq!(
                spans
                    .iter()
                    .map(|span| span.text.as_ref())
                    .collect::<String>(),
                source
            );
            let error = spans.iter().filter(|span| span.underline);
            assert_eq!(
                error.map(|span| span.text.as_ref()).collect::<String>(),
                "missing"
            );
            let colors = spans
                .iter()
                .filter_map(|span| span.color)
                .collect::<Vec<_>>();
            assert!(
                colors.contains(&theme::syntax::TYPE.resolve(&theme)),
                "{language:?}"
            );
            assert!(
                colors.contains(&theme::syntax::STRING.resolve(&theme)),
                "{language:?}"
            );
            palettes.push(colors);
        }
        assert_ne!(palettes[0], palettes[1], "{language:?}");
    }
}
