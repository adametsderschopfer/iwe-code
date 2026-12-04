//! Preview code colors and typography using the editor's highlighting rules.

use super::{App, Element, Key, Length, Message, SelectOption, ThemeEvent, theme};
use crate::app::themes::PreviewLanguage;
use iced::widget::{column, container, rich_text, row, text, text::Span};

impl PreviewLanguage {
    const ALL: [Self; 5] = [
        Self::Rust,
        Self::Php,
        Self::Go,
        Self::TypeScript,
        Self::JavaScript,
    ];

    fn sample(self) -> (Key, &'static str, &'static str) {
        match self {
            Self::Rust => (
                Key::LanguageRust,
                "rs",
                "struct Label { name: String }\nfn show(label: Label) {\n    let line = format!(\"{}\", label.name);\n    missing(line);\n}",
            ),
            Self::Php => (
                Key::LanguagePhp,
                "php",
                "<?php class Label { public string $name; }\nfunction show(Label $label): void {\n    $line = \"Label: \" . $label->name;\n    missing($line);\n}",
            ),
            Self::Go => (
                Key::LanguageGo,
                "go",
                "package label\ntype Label struct { Name string }\nfunc (l Label) Show() {\n    line := \"Label: \" + l.Name\n    missing(line)\n}",
            ),
            Self::TypeScript => (
                Key::LanguageTypeScript,
                "ts",
                "class Label {\n    constructor(readonly name: string) {}\n    show(): void {\n        let line = \"Label: \" + this.name;\n        missing(line);\n    }\n}",
            ),
            Self::JavaScript => (
                Key::LanguageJavaScript,
                "js",
                "class Label {\n    #name = \"Label\";\n    show() {\n        let line = this.#name;\n        missing(line);\n    }\n}",
            ),
        }
    }
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let language = app
        .themes
        .preview_language
        .or_else(|| {
            PreviewLanguage::for_extension(app.preview().path.as_deref()?.extension()?.to_str()?)
        })
        .unwrap_or_default();
    let option = |value: PreviewLanguage| SelectOption {
        value,
        label: app.i18n.text(value.sample().0),
    };
    let select = theme::Select::Standard
        .view(
            PreviewLanguage::ALL.map(option),
            Some(option(language)),
            |option| Message::Themes(ThemeEvent::PreviewLanguage(option.value)),
        )
        .width(140);
    let (_, extension, sample) = language.sample();
    let theme = app.theme();
    let fragments = app.themes.snippets.spans(extension, sample, &theme);
    let spans = mark_error(fragments, sample, &theme);
    let preferences = &app.workspace.preferences;
    column![
        row![
            text(app.i18n.text(Key::SyntaxPreview))
                .width(Length::Fill)
                .size(13),
            container(select).id("settings-syntax-preview-language")
        ]
        .align_y(iced::Alignment::Center),
        container(
            rich_text(spans)
                .font(theme::selected_code_font(preferences.code_font))
                .size(f32::from(preferences.code_size))
                .line_height(f32::from(preferences.code_line_height) / 100.)
        )
        .style(theme::code_surface)
        .padding([8, 12])
        .width(Length::Fill)
    ]
    .spacing(6)
    .padding(iced::Padding::from([8, 0]))
    .into()
}

// Each sample calls one undefined function. Mark only its name, even inside a larger lexical span.
fn mark_error<'a>(spans: Vec<Span<'a>>, sample: &'a str, theme: &theme::Theme) -> Vec<Span<'a>> {
    let name = "missing";
    let start = sample
        .find(name)
        .expect("Preview contains the unresolved name");
    let end = start + name.len();
    let mut position = 0;
    let mut output = Vec::with_capacity(spans.len() + 2);
    for span in spans {
        let last = position + span.text.len();
        if position < end && start < last {
            let from = position.max(start);
            let to = last.min(end);
            if position < from {
                output.push(Span {
                    text: sample[position..from].into(),
                    ..span.clone()
                });
            }
            output.push(
                Span::new(&sample[from..to])
                    .color(theme::RED.resolve(theme))
                    .underline(true),
            );
            if to < last {
                output.push(Span {
                    text: sample[to..last].into(),
                    ..span
                });
            }
        } else {
            output.push(span);
        }
        position = last;
    }
    output
}

#[cfg(test)]
mod tests;
