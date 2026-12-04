//! Review the source and replacement at each location before a workspace edit.

use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        editor::menu::{Event, message},
    },
    i18n::Key,
    infrastructure::editor::workspace_edits::{FileEdit, Plan},
    ui::{modal, theme},
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, rich_text, row, scrollable, text, text::Span},
};
use std::{ops::Range, sync::Arc};

const PAGE_BYTES: usize = 512;
const CONTEXT_BYTES: usize = 80;

fn floor_boundary(source: &str, mut offset: usize) -> usize {
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

struct Excerpt<'a> {
    text: &'a str,
    start: usize,
    changed: Range<usize>,
}

fn excerpt<'a>(source: &'a str, change: &Range<usize>, page: usize) -> Excerpt<'a> {
    let page = page.min(change.len().saturating_sub(1) / PAGE_BYTES);
    let from = floor_boundary(source, change.start + page * PAGE_BYTES);
    let to = floor_boundary(
        source,
        (change.start + (page + 1) * PAGE_BYTES).min(change.end),
    );
    let mut start = from;
    let mut end = to;
    if from == change.start {
        let nearby = floor_boundary(source, from.saturating_sub(CONTEXT_BYTES));
        start = source[nearby..from]
            .rfind('\n')
            .map_or(nearby, |i| nearby + i + 1);
    }
    if to == change.end {
        let nearby = floor_boundary(source, (to + CONTEXT_BYTES).min(source.len()));
        end = to + source[to..nearby].find('\n').unwrap_or(nearby - to);
    }
    Excerpt {
        text: &source[start..end],
        start,
        changed: from - start..to - start,
    }
}

fn code<'a>(
    app: &'a App,
    extension: &str,
    part: &Excerpt<'a>,
    line: usize,
    label: Key,
) -> Element<'a, Message> {
    let cached = &app.editor.renames.review.snippets;
    let mut offset = 0;
    let mut spans = Vec::new();
    for span in cached.spans(extension, part.text, &app.theme()) {
        let end = offset + span.text.len();
        let first = part.changed.start.clamp(offset, end);
        let last = part.changed.end.clamp(first, end);
        for (range, changed) in [
            (offset..first, false),
            (first..last, true),
            (last..end, false),
        ] {
            if !range.is_empty() {
                spans.push(Span {
                    text: part.text[range].into(),
                    underline: changed,
                    ..span.clone()
                });
            }
        }
        offset = end;
    }
    column![
        text(format!("{} · {}", app.i18n.text(label), line))
            .size(12)
            .style(theme::MUTED.text()),
        container(
            rich_text(spans)
                .font(theme::selected_code_font(
                    app.workspace.preferences.code_font
                ))
                .size(13)
        )
        .style(theme::code_surface)
        .padding([6, 8])
        .width(Length::Fill)
    ]
    .spacing(3)
    .into()
}

fn file_label(app: &App, plan: &Plan, file: &FileEdit) -> String {
    let relative = file.path.strip_prefix(&plan.root).unwrap_or(&file.path);
    if file.created {
        return format!("{} · {}", app.i18n.text(Key::FileAdded), relative.display());
    }
    let mut label = relative.display().to_string();
    if let Some(r) = &plan.relocation
        && r.from == file.path
    {
        let target = r.to.strip_prefix(&plan.root).unwrap_or(&r.to);
        label = format!("{label} → {}", target.display());
    }
    if !file.changes.is_empty() {
        label.push_str(&format!("  ({})", file.changes.len()));
    }
    label
}

pub(super) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
    plan: &'a Arc<Plan>,
    heading: String,
    label: Key,
    apply: Message,
    cancel: Message,
) -> Element<'a, Message> {
    let dismiss = cancel.clone();
    modal::bounded_overlay(
        base,
        move |height| {
            let review = &app.editor.renames.review;
            let select =
                |file, change, page| message(Event::Review(plan.clone(), file, change, page));
            let mut paths = column![].spacing(2);
            for (i, file) in plan.files.iter().enumerate() {
                paths = paths.push(
                    button(text(file_label(app, plan, file)).size(13))
                        .width(Length::Fill)
                        .style(theme::action(i == review.file))
                        .on_press(select(i, 0, 0)),
                );
            }
            let limit = (height - 100.).clamp(48., 380.);
            let mut body = row![
                container(scrollable(paths).style(theme::scroll))
                    .max_height(limit)
                    .width(Length::FillPortion(2))
            ]
            .spacing(12);
            if let Some(file) = plan.files.get(review.file)
                && let Some(change) = file.changes.get(review.change)
            {
                let extension = file
                    .path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or_default();
                let before = excerpt(&file.before, &change.before, review.page);
                let after = excerpt(&file.after, &change.after, review.page);
                let (old_line, new_line) = *review.line_numbers.get_or_init(|| {
                    (
                        1 + file.before[..before.start]
                            .bytes()
                            .filter(|b| *b == b'\n')
                            .count(),
                        1 + file.after[..after.start]
                            .bytes()
                            .filter(|b| *b == b'\n')
                            .count(),
                    )
                });
                let controls = |index: usize, count: usize, prev: Key, next: Key, paging: bool| {
                    let jump = |n| {
                        if paging {
                            select(review.file, review.change, n)
                        } else {
                            select(review.file, n, 0)
                        }
                    };
                    row![
                        theme::compact_button(app.i18n.text(prev))
                            .on_press_maybe(index.checked_sub(1).map(jump)),
                        text(format!("{} / {count}", index + 1)).size(12),
                        theme::compact_button(app.i18n.text(next))
                            .on_press_maybe((index + 1 < count).then(|| jump(index + 1)))
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                };
                let mut details = column![].spacing(6);
                if file.changes.len() > 1 {
                    details = details.push(controls(
                        review.change,
                        file.changes.len(),
                        Key::FindPrevious,
                        Key::FindNext,
                        false,
                    ));
                }
                details = details
                    .push(code(app, extension, &before, old_line, Key::DiffBefore))
                    .push(code(app, extension, &after, new_line, Key::DiffAfter));
                let pages = change
                    .before
                    .len()
                    .max(change.after.len())
                    .div_ceil(PAGE_BYTES);
                if pages > 1 {
                    details = details.push(controls(
                        review.page,
                        pages,
                        Key::PreviousFilePart,
                        Key::NextFilePart,
                        true,
                    ));
                }
                body = body.push(
                    container(scrollable(details).style(theme::scroll))
                        .max_height(limit)
                        .width(Length::FillPortion(3)),
                );
            }
            modal::content(heading.clone())
                .push(body)
                .push(
                    modal::actions()
                        .push(
                            theme::text_button(app.i18n.text(Key::Cancel)).on_press(cancel.clone()),
                        )
                        .push(
                            theme::text_button(app.i18n.text(label))
                                .on_press(apply.clone())
                                .style(theme::primary),
                        ),
                )
                .into()
        },
        760.,
        dismiss,
    )
}

#[cfg(test)]
mod tests;
