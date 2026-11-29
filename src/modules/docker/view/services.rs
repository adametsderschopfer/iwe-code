//! Show service and container scopes inside Compose properties.

use super::{
    Alignment, Element, Event, GUTTER, Id, Key, Length, State, caption, control, iced,
    resource_status, theme,
};
use crate::i18n::{FluentArgs, I18n};
use crate::ui::{
    ellipsis,
    icons::{Icon, sized_icon},
};
use iced::widget::{button, column, container, row, text};

pub(in crate::modules::docker) fn log_id(service: &str, member: Option<&str>) -> Id {
    Id::from(match member {
        Some(member) => format!("docker-service-{service}-member-{member}-logs"),
        None => format!("docker-service-{service}-logs"),
    })
}

pub(super) fn view<'a>(state: &'a State, i18n: &I18n) -> Element<'a, Event> {
    let mut body = column![caption(i18n.text(Key::DockerServices))].spacing(5);
    let services = match state.services.result.as_ref() {
        Some(Ok(services)) if !services.is_empty() => services,
        other => {
            let key = match other {
                Some(Ok(_)) => Key::DockerNoProjectContainers,
                Some(Err(error)) => super::error_key(*error),
                None => Key::Loading,
            };
            return body
                .push(text(i18n.text(key)).size(12).style(theme::MUTED.text()))
                .padding(GUTTER)
                .into();
        }
    };
    let ready = state.busy.is_none();
    for service in services.iter() {
        let expanded = state.services.expanded.contains(&service.name);
        let mut args = FluentArgs::new();
        args.set(
            "running",
            service
                .members
                .iter()
                .filter(|member| member.state == "running")
                .count() as i64,
        );
        args.set("total", service.members.len() as i64);
        let toggle = ready.then(|| Event::ToggleService(service.name.clone()));
        let heading = button(
            row![
                sized_icon(
                    if expanded { Icon::Down } else { Icon::Right },
                    theme::MUTED,
                    12.
                ),
                column![
                    ellipsis::text(service.name.as_str(), 13.),
                    text(i18n.format(Key::DockerServiceCount, &args))
                        .size(12)
                        .style(theme::MUTED.text()),
                ]
                .spacing(2),
            ]
            .align_y(Alignment::Center)
            .spacing(5),
        )
        .width(Length::Fill)
        .padding([4, 5])
        .on_press_maybe(toggle.clone())
        .style(theme::tree_item(expanded));
        body = body.push(
            row![
                control::view(
                    Id::from(format!("docker-service-{}", service.name)),
                    heading,
                    toggle,
                    0.
                ),
                logs(i18n, &service.name, None, ready),
            ]
            .align_y(Alignment::Center)
            .spacing(4),
        );
        if expanded {
            for member in &service.members {
                let health = match member.health.as_str() {
                    "healthy" => Some(Key::DockerHealthHealthy),
                    "unhealthy" => Some(Key::DockerHealthUnhealthy),
                    "starting" => Some(Key::DockerHealthStarting),
                    _ => None,
                };
                let mut name = column![
                    ellipsis::text(member.name.as_str(), 12.),
                    resource_status(i18n, &member.state, member.exit_code != 0),
                ]
                .spacing(2);
                if let Some(key) = health {
                    name = name.push(text(i18n.text(key)).size(12).style(theme::MUTED.text()));
                }
                body = body.push(
                    container(
                        row![
                            container(name).width(Length::Fill),
                            logs(i18n, &service.name, Some(&member.id), ready),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(4),
                    )
                    .padding(iced::Padding {
                        top: 2.,
                        right: 6.,
                        bottom: 2.,
                        left: 15.,
                    }),
                );
            }
        }
    }
    body.padding(GUTTER).into()
}

fn logs<'a>(i18n: &I18n, service: &str, member: Option<&str>, ready: bool) -> Element<'a, Event> {
    let event = ready.then(|| Event::ServiceLogs(service.to_owned(), member.map(str::to_owned)));
    let key = if member.is_some() {
        Key::DockerLogs
    } else {
        Key::DockerServiceLogs
    };
    control::view(
        log_id(service, member),
        theme::compact_button(i18n.text(key)).on_press_maybe(event.clone()),
        event,
        0.,
    )
}
