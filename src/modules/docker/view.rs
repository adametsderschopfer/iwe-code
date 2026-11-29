//! Present available Docker operations, their results and confirmations.

use crate::ui::theme::iced;
mod control;
mod form;
mod output;
mod services;

use super::{Action, Error, Event, Filter, Item, Kind, PAGE, State, model};
use crate::{
    i18n::{I18n, Key},
    ui::{
        context_menu, ellipsis, hover_action,
        icons::{Icon, sized_icon},
        modal,
        presentation::{IconButton, vertical_divider},
        theme, tool_rail,
    },
};
use iced::{
    Alignment, Element, Length, Point,
    widget::{Id, button, column, container, responsive, row, scrollable, space, text},
};

pub(super) fn error_key(error: Error) -> Key {
    match error {
        Error::Stopped => Key::DockerStopped,
        Error::Unavailable => Key::DockerOffline,
        Error::Missing => Key::DockerMissing,
        Error::Timeout => Key::DockerTimeout,
        Error::Large => Key::DockerLarge,
        Error::Invalid => Key::DockerInvalid,
        Error::InUse => Key::DockerInUse,
        Error::Denied => Key::DockerDenied,
        Error::NotFound => Key::DockerNotFound,
        Error::ComposeMissing => Key::DockerComposeMissing,
        Error::Refused => Key::DockerRefused,
    }
}

const GUTTER: f32 = 8.;
const HEADER: f32 = theme::PANEL_HEADER_HEIGHT;

const COMPACT_WIDTH: f32 = 720.;
const LABELED_WIDTH: f32 = 1024.;
const ROW_MENU_WIDTH: f32 = 28.;
pub(super) const ROWS: &str = "docker-rows";
pub(super) const FILTER: &str = "docker-filter";

pub(super) fn row_id(id: &str) -> Id {
    Id::from(format!("docker-resource-{id}"))
}

pub(super) use services::log_id as service_log_id;

fn caption<'a>(value: String) -> iced::widget::Text<'a> {
    text(value)
        .size(12)
        .font(theme::semibold())
        .style(theme::MUTED.text())
}

fn glyph(kind: Kind) -> Icon {
    match kind {
        Kind::Containers => Icon::Cube,
        Kind::Images => Icon::Duplicate,
        Kind::Networks => Icon::Network,
        Kind::Volumes => Icon::Volume,
        Kind::Compose => Icon::Server,
    }
}

fn section<'a>(
    id: &'static str,
    header: Element<'a, Event>,
    contents: Element<'a, Event>,
    width: Length,
) -> Element<'a, Event> {
    container(column![
        container(header)
            .padding([0., GUTTER])
            .height(HEADER)
            .align_y(Alignment::Center),
        context_menu::separator(),
        contents,
    ])
    .id(id)
    .width(width)
    .height(Length::Fill)
    .style(theme::surface)
    .into()
}

fn heading<'a>(state: &'a State, i18n: &I18n, width: f32) -> Element<'a, Event> {
    let ready = state.busy.is_none();
    let mut heading = row![
        sized_icon(Icon::Docker, theme::BLUE, 21.),
        text(i18n.text(Key::Docker))
            .font(theme::semibold())
            .size(15),
        vertical_divider().height(18),
    ]
    .spacing(GUTTER)
    .align_y(Alignment::Center);
    if width >= 520. {
        heading = heading.push(caption(i18n.text(Key::DockerConnection)));
    }
    let (connection_key, color) = if state.connection_error.is_some() {
        (Key::DockerConnectionUnavailable, theme::RED)
    } else if state.connected {
        (Key::DockerConnected, theme::GREEN)
    } else {
        (Key::DockerCheckingConnection, theme::MUTED)
    };
    let mut heading = heading
        .push(
            theme::Select::Compact
                .view(
                    state.contexts.as_slice(),
                    state.context.as_ref(),
                    Event::Context,
                )
                .placeholder(i18n.text(Key::DockerConnection))
                .width((width - 330.).clamp(63., 174.)),
        )
        .push(
            if state.context.is_some() || state.connection_error.is_some() || !ready {
                container(status(i18n.text(connection_key), color)).width(Length::Fill)
            } else {
                container(space().width(Length::Fill))
            },
        );
    if width >= 520. && state.connection_error.is_some() {
        heading = heading.push(retry(state, i18n));
    }
    heading
        .push(IconButton::Compact.view(
            i18n,
            Icon::Plus,
            Key::DockerAddContext,
            ready.then_some(Event::Act(Action::AddContext)),
        ))
        .push(IconButton::Compact.view(
            i18n,
            Icon::Refresh,
            Key::DockerRefreshConnections,
            ready.then_some(Event::Connections),
        ))
        .push(IconButton::Compact.view(i18n, Icon::Close, Key::DockerClose, Some(Event::Hide)))
        .into()
}

fn navigation<'a>(state: &State, i18n: &I18n, labeled: bool) -> Element<'a, Event> {
    let mut links = column![];
    for (kind, id) in Kind::ALL.into_iter().zip([
        "docker-kind-containers",
        "docker-kind-images",
        "docker-kind-networks",
        "docker-kind-volumes",
        "docker-kind-compose",
    ]) {
        links = links.push(tool_rail::item_with_label(
            id,
            glyph(kind),
            i18n.text(kind.key()),
            !state.registry_open && kind == state.kind,
            (state.busy.is_none() || state.loading_inventory()).then_some(Event::Kind(kind)),
            labeled,
        ));
    }
    if super::registry::VISIBLE {
        links = links.push(tool_rail::item_with_label(
            "docker-registries",
            Icon::Tag,
            i18n.text(Key::Registries),
            state.registry_open,
            Some(Event::Registry(super::registry::Event::Open)),
            labeled,
        ));
    }
    tool_rail::view_with_width(
        "docker-navigation",
        "docker-navigation-scroll",
        links,
        rail_width(labeled),
    )
}

fn rail_width(labeled: bool) -> f32 {
    if labeled {
        tool_rail::LABELED_WIDTH
    } else {
        tool_rail::WIDTH
    }
}

fn status_key(kind: Kind) -> Key {
    match kind {
        Kind::Containers | Kind::Compose => Key::DockerStatus,
        Kind::Images => Key::DockerSize,
        Kind::Networks | Kind::Volumes => Key::DockerScope,
    }
}

fn inventory<'a>(
    state: &'a State,
    i18n: &'a I18n,
    width: f32,
    retry_in_header: bool,
) -> Element<'a, Event> {
    let ready = state.busy.is_none();
    let create = state.kind.create();
    let search = theme::compact_field(&i18n.text(Key::DockerFilter), &state.query)
        .id(FILTER)
        .on_input(Event::Search);
    let mut header = row![
        text(i18n.text(state.kind.key()))
            .font(theme::semibold())
            .size(14),
        container(text(state.filtered.len().to_string()).size(11))
            .padding([1, 6])
            .style(theme::badge),
        search.width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(5);
    let command = |action: Action, symbol| -> Element<'a, Event> {
        let available = ready && state.context.is_some() && state.connection_error.is_none();
        let event = available.then_some(Event::Act(action));
        let key = if state.kind == Kind::Containers && action == Action::Create {
            Key::DockerCreateContainer
        } else {
            action.key()
        };
        if width < 440. {
            IconButton::Compact.view(i18n, symbol, key, event)
        } else {
            button(
                row![
                    sized_icon(symbol, theme::MUTED, 14.),
                    text(i18n.text(key)).size(12)
                ]
                .align_y(Alignment::Center)
                .spacing(4),
            )
            .on_press_maybe(event)
            .padding([3, 6])
            .style(theme::secondary)
            .into()
        }
    };
    let symbol = if create == Action::Pull {
        Icon::Fetch
    } else {
        Icon::Plus
    };
    header = header.push(command(create, symbol));
    if state.kind == Kind::Images {
        header = header.push(command(Action::Build, Icon::Cube));
    }
    header = header.push(IconButton::Compact.view(
        i18n,
        Icon::Refresh,
        Key::DockerRefresh,
        ready.then_some(Event::Refresh),
    ));
    if let Some(error) = state.connection_error {
        let label = text(i18n.text(error_key(error)))
            .font(theme::font())
            .size(12)
            .wrapping(text::Wrapping::WordOrGlyph);
        let mut message = column![status_label(label.into(), theme::RED)];
        if !retry_in_header {
            message = message.push(retry(state, i18n));
        }
        return section(
            "docker-inventory",
            header.into(),
            container(message.align_x(Alignment::Center).spacing(GUTTER))
                .padding(GUTTER)
                .center(Length::Fill)
                .into(),
            Length::Fill,
        );
    }
    let mut content = column![];
    let containers = state.kind == Kind::Containers;
    let quick_width = if width >= 465. { 154. } else { 53. };
    if containers {
        let filters = [Filter::All, Filter::Running, Filter::Stopped]
            .into_iter()
            .fold(row![].spacing(4), |row, filter| {
                row.push(
                    theme::compact_button(i18n.text(filter.key()))
                        .on_press(Event::Filter(filter))
                        .style(theme::action(filter == state.filter)),
                )
            });
        content = content.push(container(filters.wrap()).padding([3, 8]));
    }
    if !state.filtered.is_empty() {
        content = content
            .push(
                container(
                    row![
                        caption(i18n.text(Key::DockerName)).width(Length::FillPortion(3)),
                        caption(i18n.text(status_key(state.kind))).width(Length::FillPortion(2)),
                        space().width(if containers {
                            quick_width + ROW_MENU_WIDTH + 4.
                        } else {
                            0.
                        }),
                    ]
                    .spacing(GUTTER),
                )
                .width(Length::Fill)
                .padding([3, 12])
                .style(theme::sidebar),
            )
            .push(context_menu::separator());
    }
    let mut rows = column![].spacing(1).padding([2, 4]);
    let shown = (state.extra_batches + 1) * PAGE;
    for &index in state.filtered.iter().take(shown) {
        let item = &state.items[index];
        let id = &item.id;
        let state_label = if containers {
            container(container_status(state, item, i18n)).width(Length::FillPortion(2))
        } else {
            container(ellipsis::text(item.status.as_str(), 12.)).width(Length::FillPortion(2))
        };
        let label = row![
            container(ellipsis::text(item.name.as_str(), 13.)).width(Length::FillPortion(3)),
            state_label,
        ]
        .spacing(GUTTER)
        .align_y(Alignment::Center);
        let selected = state.selected.as_ref() == Some(id);
        let select = ready.then(|| Event::Select(id.clone()));
        let row = button(label)
            .width(Length::Fill)
            .padding([4, 8])
            .on_press_maybe(select.clone())
            .style(theme::tree_item(selected));
        let row = control::view(row_id(id), row, select, state.list_scroll);
        let row = if containers {
            let actions = quick_actions(state, item, i18n, quick_width, width < 465.);
            let more = ready.then(|| Event::Menu(id.clone(), Point::ORIGIN));
            let menu = control::view(
                Id::from(format!("docker-menu-{id}")),
                IconButton::Compact.view(i18n, Icon::More, Key::DockerRowActions, more.clone()),
                more,
                state.list_scroll,
            );
            container(
                row![
                    hover_action::reserved_trailing(row, actions, selected),
                    container(menu).width(ROW_MENU_WIDTH),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .into()
        } else {
            row
        };
        let resource = context_menu::trigger(row, move |point| Event::Menu(id.clone(), point));
        let mut resource = container(resource).width(Length::Fill);
        if selected {
            resource = resource.id("docker-selected-row");
        }
        rows = rows.push(resource);
    }
    let initial_load =
        state.busy == Some(Key::Loading) && (state.loading_inventory() || state.context.is_none());
    if state.filtered.len() > shown {
        rows = rows.push(load_more(shown, Event::MoreRows(state.kind, shown)));
    }
    let loading = state.loading_inventory() || initial_load;
    let delayed = loading && slow_request(state);
    if state.filtered.is_empty() && loading {
        content = content.push(loading_footer(i18n, delayed));
    } else if state.filtered.is_empty() && ready && state.error.is_none() {
        let filtered = !state.query.trim().is_empty() || state.filter != Filter::All;
        let key = if !filtered {
            Key::DockerEmptyList
        } else {
            Key::DockerEmpty
        };
        let action = if filtered {
            Some(
                theme::compact_button(i18n.text(Key::DockerClearFilters))
                    .on_press(Event::ClearFilters),
            )
        } else if containers && state.context.is_some() {
            Some(
                theme::compact_button(i18n.text(Key::DockerCreateContainer))
                    .on_press(Event::Act(Action::Create)),
            )
        } else {
            None
        };
        let mut message = column![text(i18n.text(key)).size(13).style(theme::MUTED.text())];
        if let Some(action) = action {
            message = message.push(action);
        }
        content = content.push(
            container(message.align_x(Alignment::Center).spacing(GUTTER)).center(Length::Fill),
        );
    } else {
        if delayed {
            rows = rows.push(loading_label(i18n));
        }
        content = content.push(context_menu::window_anchor(
            scrollable(rows)
                .id(ROWS)
                .on_scroll(|viewport| Event::ScrollList(viewport.absolute_offset().y))
                .height(Length::Fill)
                .style(theme::scroll)
                .into(),
            |event, point| match event {
                Event::Menu(id, _) => Event::Menu(id, point),
                event => event,
            },
        ));
    }
    section(
        "docker-inventory",
        header.into(),
        content.into(),
        Length::Fill,
    )
}

fn retry<'a>(state: &State, i18n: &I18n) -> iced::widget::Button<'a, Event> {
    let checking = state.loading_inventory() || state.busy.is_some();
    theme::compact_button(i18n.text(if checking {
        Key::DockerCheckingConnection
    } else {
        Key::Retry
    }))
    .on_press_maybe((!checking).then_some(Event::Refresh))
}

fn status<'a>(label: String, color: theme::Tone) -> Element<'a, Event> {
    status_label(ellipsis::text(label, 12.), color)
}

fn status_label(label: Element<'_, Event>, color: theme::Tone) -> Element<'_, Event> {
    row![
        container(space()).width(6).height(6).style(move |theme| {
            let color = color.resolve(theme);
            container::Style {
                background: Some(color.into()),
                border: iced::Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }),
        label,
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

fn resource_status<'a>(i18n: &I18n, value: &str, failed: bool) -> Element<'a, Event> {
    let key = model::state_key(value, failed);
    let color = match key {
        Key::DockerStateRunning => theme::GREEN,
        Key::DockerStatePaused | Key::DockerStateRestarting => theme::YELLOW,
        Key::DockerStateFailed => theme::RED,
        _ => theme::MUTED,
    };
    status(i18n.text(key), color)
}

fn container_status<'a>(state: &State, item: &Item, i18n: &I18n) -> Element<'a, Event> {
    let Some(operation) = state
        .row_operation
        .as_ref()
        .filter(|operation| operation.target == item.id)
    else {
        return resource_status(i18n, &item.state, false);
    };
    let key = match (operation.action, operation.failed) {
        (Action::Start, false) => Key::DockerStarting,
        (Action::Start, true) => Key::DockerStartFailed,
        (_, false) => Key::DockerResuming,
        (_, true) => Key::DockerResumeFailed,
    };
    status(
        i18n.text(key),
        if operation.failed {
            theme::RED
        } else {
            theme::BLUE
        },
    )
}

fn quick_actions<'a>(
    state: &State,
    item: &Item,
    i18n: &'a I18n,
    width: f32,
    compact: bool,
) -> Element<'a, Event> {
    let ready = state.busy.is_none() && !state.loading_inventory() && state.context.is_some();
    let actions = [Some(Action::Logs), Action::quick(&item.state)]
        .into_iter()
        .flatten();
    let buttons = actions.fold(row![].spacing(3), |buttons, action| {
        let event = ready.then(|| Event::RowAction(item.id.clone(), action));
        let control = if compact {
            IconButton::Compact.view(
                i18n,
                if action == Action::Logs {
                    Icon::ExpandLines
                } else {
                    Icon::Play
                },
                action.key(),
                event.clone(),
            )
        } else {
            theme::compact_button(i18n.text(action.key()))
                .on_press_maybe(event.clone())
                .into()
        };
        buttons.push(control::view(
            Id::from(format!("docker-quick-{}-{}", action as u8, item.id)),
            control,
            event,
            state.list_scroll,
        ))
    });
    container(buttons)
        .width(width)
        .align_x(Alignment::End)
        .into()
}

fn load_more<'a>(shown: usize, event: Event) -> Element<'a, Event> {
    iced::widget::sensor(space().width(Length::Fill).height(1))
        .key(shown)
        .anticipate(100.)
        .on_show(move |_| event.clone())
        .into()
}

fn slow_request(state: &State) -> bool {
    state
        .started
        .is_some_and(|start| start.elapsed() >= std::time::Duration::from_secs(1))
}

fn loading_label<'a>(i18n: &I18n) -> Element<'a, Event> {
    container(
        text(i18n.text(Key::Loading))
            .size(13)
            .style(theme::MUTED.text()),
    )
    .padding(GUTTER)
    .center_x(Length::Fill)
    .into()
}

fn loading_footer<'a>(i18n: &I18n, visible: bool) -> Element<'a, Event> {
    let label = visible.then(|| loading_label(i18n));
    container(column(label)).align_bottom(Length::Fill).into()
}

fn pagination<'a>(
    page: usize,
    pages: usize,
    i18n: &I18n,
    event: fn(bool) -> Event,
) -> Element<'a, Event> {
    row![
        space().width(Length::Fill),
        IconButton::Compact.view(
            i18n,
            Icon::Back,
            Key::PreviousFilePart,
            (page > 0).then(|| event(false))
        ),
        text(format!("{} / {}", page + 1, pages)).size(12),
        IconButton::Compact.view(
            i18n,
            Icon::Right,
            Key::NextFilePart,
            (page + 1 < pages).then(|| event(true))
        ),
    ]
    .spacing(4)
    .padding([2, 5])
    .align_y(Alignment::Center)
    .into()
}

fn running_list<'a>(state: &'a State, i18n: &I18n) -> Element<'a, Event> {
    let mut contents = column![].height(Length::Fill);
    let shown = (state.running_batches + 1) * PAGE;
    if let Some(rows) = &state.running
        && !rows.is_empty()
    {
        let mut buttons =
            iced::widget::Column::with_children(rows.iter().take(shown).map(|item| {
                button(ellipsis::text(&item.name, 13.))
                    .width(Length::Fill)
                    .padding([5, 8])
                    .on_press_maybe(
                        state
                            .busy
                            .is_none()
                            .then(|| Event::OpenContainer(item.id.clone())),
                    )
                    .style(theme::tree_item(false))
                    .into()
            }));
        if rows.len() > shown {
            buttons = buttons.push(load_more(shown, Event::MoreRunningRows(shown)));
        }
        if state.busy == Some(Key::Loading) && slow_request(state) {
            buttons = buttons.push(loading_label(i18n));
        }
        contents = contents.push(
            scrollable(buttons)
                .height(Length::Fill)
                .style(theme::scroll),
        );
    } else if state.running.is_none() && state.busy == Some(Key::Loading) {
        contents = contents.push(loading_footer(i18n, slow_request(state)));
    } else if state.error.is_none() {
        let key = Key::DockerNoRunningContainers;
        contents = contents.push(
            container(text(i18n.text(key)).size(13).style(theme::MUTED.text()))
                .padding(GUTTER)
                .center(Length::Fill),
        );
    }
    contents.into()
}

fn properties<'a>(
    state: &'a State,
    item: &'a super::Item,
    i18n: &I18n,
    terminal: bool,
    compact: bool,
) -> Element<'a, Event> {
    let mut header = row![].spacing(6).align_y(Alignment::Center);
    if compact {
        header = header.push(
            container(IconButton::Compact.view(
                i18n,
                Icon::Back,
                Key::DockerBack,
                state.busy.is_none().then_some(Event::BackToList),
            ))
            .id("docker-back"),
        );
    }
    if state.kind == Kind::Images {
        for (linked, key) in [(false, Key::DockerDetails), (true, Key::DockerContainers)] {
            header = header.push(
                theme::compact_button(i18n.text(key))
                    .on_press_maybe(
                        (linked != state.show_running && (!linked || state.busy.is_none()))
                            .then_some(Event::ShowRunning(linked)),
                    )
                    .style(theme::action(linked == state.show_running)),
            );
        }
        if state.show_running {
            return section(
                "docker-properties",
                header.into(),
                running_list(state, i18n),
                Length::Fill,
            );
        }
    } else {
        header = header.push(caption(i18n.text(Key::DockerDetails)));
    }
    let detail_key = match state.kind {
        Kind::Containers => Key::DockerImageLabel,
        Kind::Images => Key::DockerId,
        Kind::Networks | Kind::Volumes => Key::DockerDriverLabel,
        Kind::Compose => Key::DockerComposeFiles,
    };
    let mut summary = column![
        text(&item.name)
            .font(theme::semibold())
            .size(14)
            .wrapping(text::Wrapping::WordOrGlyph)
    ]
    .spacing(4);
    if state.kind == Kind::Containers {
        summary = summary.push(container_status(state, item, i18n));
    } else if state.kind == Kind::Compose {
        summary = summary.push(
            text(item.status.as_str())
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    for (key, value) in [
        (detail_key, &item.detail),
        (status_key(state.kind), &item.status),
    ] {
        if !value.is_empty()
            && (key != Key::DockerStatus || !matches!(state.kind, Kind::Containers | Kind::Compose))
        {
            let detail: Element<'a, Event> = if key == Key::DockerImageLabel {
                container(
                    button(
                        text(value)
                            .size(12)
                            .style(theme::BLUE.text())
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .padding(0)
                    .on_press_maybe(state.busy.is_none().then_some(Event::OpenImage))
                    .style(theme::action(false)),
                )
                .id("docker-open-image")
                .into()
            } else {
                text(value)
                    .size(12)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into()
            };
            summary = summary.push(
                row![
                    text(i18n.text(key))
                        .size(12)
                        .style(theme::MUTED.text())
                        .width(Length::FillPortion(1)),
                    container(detail).width(Length::FillPortion(2)),
                ]
                .spacing(GUTTER),
            );
        }
    }
    let mut buttons = row![].spacing(4);
    if super::registry::VISIBLE && state.kind == Kind::Images {
        buttons = buttons.push(crate::ui::service_controls::action(
            i18n,
            Key::RegistryPublish,
            state.busy.is_none().then_some(Event::PublishImage),
        ));
    }
    if state.kind == Kind::Compose {
        buttons = buttons.push(
            theme::compact_button(i18n.text(Key::DockerGraph)).on_press_maybe(
                state
                    .busy
                    .is_none()
                    .then(|| Event::ProjectGraph(item.id.clone())),
            ),
        );
    }
    for action in Action::actions(state.kind, item, terminal) {
        buttons = buttons.push(
            theme::compact_button(i18n.text(action.key()))
                .on_press_maybe(state.busy.is_none().then_some(Event::Act(action)))
                .style(if action == Action::Remove {
                    theme::danger
                } else {
                    theme::secondary
                }),
        );
    }
    let mut details = column![summary.padding(GUTTER), context_menu::separator()];
    if state.kind == Kind::Compose {
        details = details
            .push(services::view(state, i18n))
            .push(context_menu::separator());
    }
    details = details.push(
        column![caption(i18n.text(Key::DockerActions)), buttons.wrap()]
            .spacing(5)
            .padding(GUTTER),
    );
    section(
        "docker-properties",
        header.into(),
        scrollable(details)
            .height(Length::Fill)
            .style(theme::scroll)
            .into(),
        Length::Fill,
    )
}

pub(crate) fn panel<'a>(state: &'a State, i18n: &'a I18n, terminal: bool) -> Element<'a, Event> {
    responsive(move |size| {
        let compact = size.width < COMPACT_WIDTH;
        let labeled = size.width >= LABELED_WIDTH;
        let selected = state.selected();
        let mut body =
            row![navigation(state, i18n, labeled), vertical_divider()].height(Length::Fill);
        let body = if state.registry_open {
            body.push(
                crate::ui::focus::form(super::registry::panel(
                    &state.registry,
                    &state.profiles,
                    state
                        .context
                        .as_deref()
                        .filter(|_| state.connection_error.is_none()),
                    i18n,
                ))
                .map(Event::Registry),
            )
            .into()
        } else {
            let available = (size.width - rail_width(labeled) - 1.).max(0.);
            let split = selected.is_some() && !compact;
            let limits = 188. ..=(available - 280.).max(188.);
            let ratio = if state.kind == Kind::Containers {
                0.30
            } else {
                0.50
            };
            let properties_width = state
                .properties_width
                .unwrap_or((available - 1.) * ratio)
                .clamp(*limits.start(), *limits.end());
            if selected.is_none() || !compact {
                let width = if split {
                    available - properties_width - 1.
                } else {
                    available
                };
                body = body.push(inventory(state, i18n, width, size.width >= 520.));
            }
            if let Some(item) = selected {
                let properties = properties(state, item, i18n, terminal, compact);
                if split {
                    body = body
                        .push(vertical_divider())
                        .push(container(properties).width(properties_width));
                } else {
                    body = body.push(properties);
                }
            }
            crate::ui::resize::right(
                body.into(),
                split.then_some(properties_width),
                size.width - properties_width - 1.,
                limits,
                |width, _| Event::ResizeProperties(width),
            )
        };
        let mut panel = column![
            container(heading(state, i18n, size.width))
                .width(Length::Fill)
                .height(HEADER)
                .padding([0., GUTTER])
                .align_y(Alignment::Center),
            context_menu::separator(),
            body,
        ];
        let status = if let Some(error) = state.error {
            Some((Icon::Warning, theme::RED, i18n.text(error_key(error))))
        } else if let Some(key) = state.busy.filter(|&key| {
            key != Key::Loading
                || (!state.loading_inventory() && !state.show_running && state.context.is_some())
        }) {
            let mut args = crate::i18n::FluentArgs::new();
            args.set("operation", i18n.text(key));
            args.set(
                "seconds",
                state.started.map_or(0, |start| start.elapsed().as_secs()) as i64,
            );
            Some((
                Icon::Refresh,
                theme::BLUE,
                i18n.format(Key::DockerProgress, &args),
            ))
        } else {
            state
                .completed
                .map(|action| (Icon::Check, theme::GREEN, i18n.text(action.key())))
        };
        if let Some((symbol, color, label)) = status {
            panel = panel.push(context_menu::separator()).push(
                row![sized_icon(symbol, color, 14.), text(label).size(12)]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .padding([3., GUTTER]),
            );
        }
        crate::ui::focus::form(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::surface)
                .into(),
        )
    })
    .into()
}

pub(crate) fn overlay<'a, M: Clone + 'a>(
    state: &'a State,
    i18n: &'a I18n,
    terminal: bool,
    base: Element<'a, M>,
    map: fn(Event) -> M,
) -> Element<'a, M> {
    if !state.open {
        return base;
    }
    if state.registry_open
        && let Some(editor) = state.registry.editor()
    {
        return super::registry::edit_overlay(editor, i18n, base, move |event| {
            map(Event::Registry(event))
        });
    }
    if let Some(dialog) = &state.output {
        return modal::bounded_overlay(
            base,
            move |height| {
                container(output::contents(dialog, i18n).map(map))
                    .id("docker-output-dialog")
                    .height(height.min(500.))
                    .into()
            },
            850.,
            map(Event::Dismiss),
        );
    }
    if let Some(project) = &state.project_graph {
        return modal::bounded_overlay(
            base,
            move |height| {
                container(super::graph::panel(project, state.busy.is_some(), i18n).map(map))
                    .id("docker-project-graph")
                    .height(height.min(500.))
                    .into()
            },
            850.,
            map(Event::Dismiss),
        );
    }
    if let Some(draft) = &state.draft {
        return modal::bounded_overlay(
            base,
            move |height| form::contents(state, draft, i18n, map, height),
            516.,
            map(Event::Dismiss),
        );
    }
    if let Some((id, point)) = &state.menu
        && let Some(item) = state.find(Some(id))
    {
        let actions = Action::actions(state.kind, item, terminal);
        let popup = context_menu::overlay_with(
            base,
            *point,
            move |available| {
                let mut rows = column![];
                if state.kind == Kind::Compose {
                    let key = Key::DockerGraph;
                    rows = rows
                        .push(
                            container(
                                context_menu::row(context_menu::label(key, i18n.text(key)))
                                    .style(context_menu::action_style(
                                        key,
                                        state.menu_index == Some(0),
                                    ))
                                    .on_press(map(Event::ProjectGraph(id.clone()))),
                            )
                            .id("docker-menu-project-graph"),
                        )
                        .push(context_menu::separator());
                }
                let rows = rows.extend(actions.iter().enumerate().map(|(index, action)| {
                    let menu_index = index + usize::from(state.kind == Kind::Compose);
                    let row = context_menu::row(context_menu::label(
                        action.key(),
                        i18n.text(action.key()),
                    ))
                    .style(context_menu::action_style(
                        action.key(),
                        state.menu_index == Some(menu_index),
                    ))
                    .on_press(map(Event::Act(*action)));
                    if *action == Action::Remove {
                        container(row).id("docker-menu-remove").into()
                    } else {
                        row.into()
                    }
                }));
                context_menu::surface(
                    scrollable(rows)
                        .height(Length::Shrink)
                        .style(theme::scroll)
                        .into(),
                    (210. + context_menu::ICON_COLUMN_WIDTH).min(available),
                )
            },
            map(Event::Dismiss),
        );
        return context_menu::on_key(popup, move |event| {
            use iced::keyboard::{Event as KeyEvent, Key as PressedKey, Modifiers, key::Named};
            let KeyEvent::KeyPressed {
                key: PressedKey::Named(key),
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            if *modifiers != Modifiers::NONE {
                return None;
            }
            match key {
                Named::ArrowDown => Some(map(Event::MoveMenu(true))),
                Named::ArrowUp => Some(map(Event::MoveMenu(false))),
                Named::Enter | Named::Space => Some(map(Event::ActivateMenu)),
                _ => None,
            }
        });
    }
    base
}
