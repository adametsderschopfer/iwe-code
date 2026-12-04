//! Show the active launch, paused call stack, variables, and watch expression.
use crate::{
    app::{
        App, Message,
        editor::debugger::{self, Event, Phase, Session},
    },
    domain::debugger::Movement,
    i18n::Key,
    ui::theme::{self, iced},
};
use iced::{
    Element, Length,
    widget::{column, container, row, scrollable, text},
};

pub(super) fn panel<'a>(app: &'a App, s: &'a Session) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let button = |key, event| theme::text_button(t(key)).on_press(debugger::message(event));
    let project = s.project_action.is_some();
    let key = match &s.phase {
        Phase::Loading | Phase::Starting if project => Key::Loading,
        Phase::Stopping if project => Key::ProjectStopping,
        Phase::Stopped if project => Key::ProjectStopped,
        Phase::Finished if project => {
            if s.report.as_ref().is_some_and(|r| {
                r.outcome == crate::infrastructure::language_server::run_tests::Outcome::Passed
            }) {
                Key::TargetFinished
            } else {
                Key::TargetFailed
            }
        }
        Phase::Saving => Key::TestSaving,
        Phase::Loading | Phase::Starting => Key::DebugStarting,
        Phase::Choosing => Key::DebugChoose,
        Phase::Running => Key::DebugRunning,
        Phase::Paused(_) => Key::DebugPaused,
        Phase::Finished if !s.paused_once => Key::DebugMissed,
        Phase::Finished => Key::DebugFinished,
        Phase::Stopping => Key::DebugStopping,
        Phase::Stopped => Key::DebugStopped,
        Phase::Error(k) => *k,
    };
    let mut header = row![text(t(key)).size(14).font(theme::semibold())]
        .spacing(6)
        .align_y(iced::Alignment::Center);
    if !s.name.is_empty() {
        header = header.push(text(&s.name).size(13));
    }
    if matches!(s.phase, Phase::Running | Phase::Starting | Phase::Paused(_)) {
        header = header.push(button(
            if project {
                Key::ProjectStop
            } else {
                Key::DebugStop
            },
            Event::Stop,
        ));
    }
    if matches!(s.phase, Phase::Error(_) | Phase::Choosing | Phase::Finished) {
        header = header.push(button(Key::DebugEditConfig, Event::EditConfig));
    }
    header = header.push(button(
        if project {
            Key::TestClose
        } else {
            Key::DebugClose
        },
        Event::Close,
    ));
    let mut contents = column![header].spacing(4);
    if let Some(report) = &s.report {
        contents = contents.push(text(format!("{:.2?}", report.elapsed)).size(12));
        if !report.output.trim_end().is_empty() {
            contents = contents.push(
                container(scrollable(
                    text(report.output.trim_end())
                        .font(theme::selected_code_font(
                            app.workspace.preferences.code_font,
                        ))
                        .size(12),
                ))
                .max_height(124),
            );
        }
    }
    if matches!(s.phase, Phase::Choosing) {
        for (i, config) in s.configs.iter().enumerate() {
            contents = contents.push(
                theme::text_button(config.name.clone())
                    .on_press(debugger::message(Event::Choose(i))),
            );
        }
    }
    if !project && matches!(s.phase, Phase::Running | Phase::Starting | Phase::Paused(_)) {
        let point = if s.verified {
            Key::DebugBreakpointActive
        } else {
            Key::DebugBreakpointPending
        };
        contents = contents.push(
            row![
                text(t(point)).size(12),
                text(format!(
                    "{}:{}",
                    s.file.file_name().unwrap_or_default().to_string_lossy(),
                    s.line + 1
                ))
                .size(12)
            ]
            .spacing(6),
        );
    }
    if let Phase::Paused(p) = &s.phase {
        contents = contents.push(
            row![
                button(Key::DebugContinue, Event::Move(Movement::Continue)),
                button(Key::DebugNext, Event::Move(Movement::Next)),
                button(Key::DebugInto, Event::Move(Movement::Into)),
                button(Key::DebugOut, Event::Move(Movement::Out))
            ]
            .spacing(6),
        );
        let mut frames =
            column![text(t(Key::DebugStack)).size(12).font(theme::semibold())].spacing(2);
        for (index, frame) in p.frames.iter().enumerate() {
            frames = frames.push(
                theme::text_button(
                    frame
                        .source
                        .as_ref()
                        .and_then(|(file, line)| {
                            file.file_name().map(|name| {
                                format!("{}  {}:{}", frame.name, name.to_string_lossy(), line + 1)
                            })
                        })
                        .unwrap_or_else(|| frame.name.clone()),
                )
                .on_press_maybe(
                    (index != p.selected).then(|| debugger::message(Event::SelectFrame(index))),
                ),
            );
        }
        let mut values =
            column![text(t(Key::DebugLocals)).size(12).font(theme::semibold())].spacing(3);
        for (name, value) in &p.locals {
            values = values.push(text(format!("{name} = {value}")).size(12));
        }
        contents = contents.push(
            row![
                container(scrollable(frames))
                    .width(Length::FillPortion(1))
                    .max_height(100),
                container(scrollable(values))
                    .width(Length::FillPortion(1))
                    .max_height(100)
            ]
            .spacing(12),
        );
        contents = contents.push(
            row![
                theme::compact_field(&t(Key::DebugWatch), &s.expression)
                    .on_input(|v| debugger::message(Event::Expression(v)))
                    .on_submit(debugger::message(Event::Evaluate)),
                button(Key::DebugEvaluate, Event::Evaluate)
            ]
            .spacing(6),
        );
        if let Some((expr, value)) = &s.watch {
            contents = contents.push(
                text(format!(
                    "{expr} = {}",
                    value.clone().unwrap_or_else(|| t(Key::DebugValueMissing))
                ))
                .size(13),
            );
        }
    }
    container(contents)
        .padding([6, 12])
        .width(Length::Fill)
        .into()
}
