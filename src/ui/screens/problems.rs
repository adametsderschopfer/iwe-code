//! List diagnostics from the current revision and navigate to their source ranges.

use crate::{
    app::{App, Message, editor::Event},
    i18n::Key,
    ui::theme::{self, iced},
};
use iced::{
    Element, Length,
    widget::{button, column, text},
};

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let hint = |key| text(t(key)).size(13).style(theme::MUTED.text()).into();
    if !app.can_view_file_problems() {
        return hint(Key::ProblemsSelectFile);
    }
    let Some(report) = app.current_diagnostic_report() else {
        return hint(Key::Loading);
    };
    if report.failed {
        return hint(Key::ProblemsUnavailable);
    }
    let mut rows = column![text(&app.preview().title).font(theme::semibold()).size(14)].spacing(6);
    if report.diagnostics.is_empty() {
        return rows
            .push(
                text(t(Key::ProblemsEmpty))
                    .size(13)
                    .style(theme::MUTED.text()),
            )
            .into();
    }
    for diagnostic in &report.diagnostics {
        let start = diagnostic.range.start;
        let severity = match diagnostic.severity {
            Some(1) => Key::ProblemError,
            Some(2) => Key::ProblemWarning,
            Some(4) => Key::ProblemHint,
            _ => Key::ProblemInfo,
        };
        let heading = format!(
            "{} · {}:{}",
            t(severity),
            start.line + 1,
            start.character + 1
        );
        let mut row = column![
            text(heading).size(12).style(theme::MUTED.text()),
            text(&diagnostic.message).size(13)
        ]
        .spacing(2);
        if let Some(origin) = diagnostic.origin() {
            row = row.push(text(origin).size(12).style(theme::MUTED.text()));
        }
        rows = rows.push(
            button(row)
                .width(Length::Fill)
                .padding([4, 6])
                .style(theme::tree_item(false))
                .on_press(Message::Editor(Event::OpenProblem(
                    report.tab,
                    report.text.clone(),
                    diagnostic.clone(),
                ))),
        );
        if let Some(fixes) = app.problem_fixes_message(diagnostic) {
            rows = rows.push(theme::text_button(t(Key::ProblemFixes)).on_press(fixes));
        }
    }
    rows.into()
}
