//! Keep settings and deployment in independent secondary windows.

use super::{App, Message};
#[cfg(target_os = "macos")]
use crate::infrastructure::window_effect;
use crate::ui::theme::iced;
use crate::{
    i18n::{FluentArgs, Key},
    ui::{motion, screens, theme},
};
use iced::{
    Element, Length, Size, Subscription, Task,
    widget::{Stack, container, text},
    window,
};

use std::time::{Duration, Instant};

const ZOOM_FEEDBACK_HOLD: Duration = Duration::from_millis(1200);
const ZOOM_FEEDBACK_FADE: Duration = Duration::from_millis(240);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ZoomFeedback {
    Hold(Instant),
    Fade(Instant),
}

impl ZoomFeedback {
    fn elapsed(self) -> Task<Message> {
        let (start, duration) = match self {
            Self::Hold(start) => (start, ZOOM_FEEDBACK_HOLD),
            Self::Fade(start) => (start, ZOOM_FEEDBACK_FADE),
        };
        Task::perform(
            async move { tokio::time::sleep_until((start + duration).into()).await },
            move |()| Message::WindowZoomFeedbackElapsed(self),
        )
    }

    fn opacity(self, now: Instant, animate: bool) -> f32 {
        match self {
            Self::Hold(_) => 1.,
            Self::Fade(start) if animate => {
                let elapsed = now.saturating_duration_since(start);
                1. - motion::eased(elapsed.as_secs_f32() / ZOOM_FEEDBACK_FADE.as_secs_f32())
            }
            Self::Fade(_) => 0.,
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub settings: Option<window::Id>,
    pub deployment: Option<window::Id>,
    pub connections: Option<window::Id>,
    #[cfg(target_os = "macos")]
    zoom: std::sync::Arc<std::sync::Mutex<window_effect::Zoom>>,
    #[cfg(target_os = "windows")]
    pub connections_maximized: bool,
    #[cfg(target_os = "windows")]
    pub deployment_maximized: bool,
    #[cfg(target_os = "windows")]
    pub maximized: bool,
}

pub(crate) fn reduce_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

impl State {
    pub(crate) fn is_secondary(&self, id: window::Id) -> bool {
        self.settings == Some(id) || self.is_deployment(id)
    }

    pub(crate) fn is_deployment(&self, id: window::Id) -> bool {
        self.deployment == Some(id) || self.connections == Some(id)
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn secondary_maximized(&self, id: window::Id) -> bool {
        if self.connections == Some(id) {
            self.connections_maximized
        } else if self.deployment == Some(id) {
            self.deployment_maximized
        } else {
            self.maximized
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Close(window::Id),
    Closed(window::Id),
    #[cfg(target_os = "macos")]
    ExitFadeFinished,
    #[cfg(target_os = "macos")]
    ZoomTick,
    #[cfg(target_os = "macos")]
    ZoomUpdated,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Drag(window::Id),
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    ToggleMaximized(window::Id),
    #[cfg(target_os = "windows")]
    Maximized(window::Id, bool),
    #[cfg(target_os = "windows")]
    Minimize(window::Id),
    #[cfg(target_os = "windows")]
    Resize(window::Id, window::Direction),
}

pub(super) fn main_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1440., 920.),
        min_size: Some(Size::new(1080., 720.)),
        position: window::Position::Centered,
        icon: crate::ui::branding::window_icon(),
        decorations: !cfg!(target_os = "windows"),
        exit_on_close_request: false,
        #[cfg(target_os = "macos")]
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        },
        ..window::Settings::default()
    }
}

pub(super) fn settings_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1120., 760.),
        min_size: Some(Size::new(980., 660.)),
        position: window::Position::Centered,
        icon: crate::ui::branding::window_icon(),
        decorations: !cfg!(target_os = "windows"),
        exit_on_close_request: false,
        #[cfg(target_os = "macos")]
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        },
        ..window::Settings::default()
    }
}

#[cfg(target_os = "macos")]
pub(super) fn fade_for_exit(id: window::Id) -> Task<Message> {
    let (send, receive) = iced::futures::channel::oneshot::channel();
    Task::batch([
        window::run(id, move |window| window_effect::fade_for_exit(window, send)).discard(),
        Task::perform(
            async move { tokio::time::timeout(std::time::Duration::from_secs(1), receive).await },
            |_| Message::Window(Event::ExitFadeFinished),
        ),
    ])
}

impl App {
    pub(crate) fn can_resize_spaces_sidebar(&self) -> bool {
        self.workspace.preferences.show_spaces_sidebar
            && !self.panel_moving(super::panel_motion::Slot::Spaces)
    }

    pub(super) fn open_settings(&mut self) -> Task<Message> {
        if let Some(id) = self.windows.settings {
            return window::minimize::<Message>(id, false).chain(window::gain_focus(id));
        }
        let (id, open) = window::open(settings_settings());
        self.windows.settings = Some(id);
        #[cfg(target_os = "windows")]
        {
            self.windows.maximized = false;
        }
        open.map(Message::WindowOpened)
    }

    pub(super) fn open_deployment_settings(&mut self, connections: bool) -> Task<Message> {
        if !self.module_enabled(crate::modules::ModuleId::Deployment) {
            return Task::none();
        }
        let slot = if connections {
            &mut self.windows.connections
        } else {
            &mut self.windows.deployment
        };
        if let Some(id) = *slot {
            return window::minimize::<Message>(id, false).chain(window::gain_focus(id));
        }
        let (id, open) = window::open(settings_settings());
        *slot = Some(id);
        #[cfg(target_os = "windows")]
        if connections {
            self.windows.connections_maximized = false;
        } else {
            self.windows.deployment_maximized = false;
        }
        open.map(Message::WindowOpened)
    }

    pub(super) fn window_opened(&mut self, id: window::Id) -> Task<Message> {
        if self.windows.is_secondary(id) {
            #[cfg(target_os = "macos")]
            return Task::batch([
                window::run(id, window_effect::configure_resize).discard(),
                self.align_window_controls(id),
            ]);
            #[cfg(not(target_os = "macos"))]
            return Task::none();
        }
        if self.window_id.is_none() {
            self.window_id = Some(id);
        }
        if self.window_id != Some(id) {
            return Task::none();
        }
        let maximized = window::is_maximized(id).map(Message::WindowMaximized);
        #[cfg(target_os = "macos")]
        self.start_native_menu();
        #[cfg(target_os = "macos")]
        let maximized = Task::batch([
            window::run(id, window_effect::configure_resize).discard(),
            self.align_window_controls(id),
            maximized,
        ]);
        maximized
    }

    #[cfg(target_os = "macos")]
    pub(super) fn align_window_controls(&self, id: window::Id) -> Task<Message> {
        let height = if self.windows.is_secondary(id) {
            theme::SETTINGS_HEADER_HEIGHT
        } else {
            theme::WORKSPACE_HEADER_HEIGHT
        };
        let center = f64::from(height) * f64::from(self.workspace.preferences.window_zoom) / 200.;
        window::run(id, move |window| {
            window_effect::align_controls(window, center)
        })
        .discard()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn align_open_window_controls(&self) -> Task<Message> {
        Task::batch(
            [
                self.window_id,
                self.windows.settings,
                self.windows.deployment,
                self.windows.connections,
            ]
            .into_iter()
            .flatten()
            .map(|id| self.align_window_controls(id)),
        )
    }

    #[cfg(target_os = "macos")]
    pub(super) fn zoom_subscription(&self) -> iced::Subscription<Message> {
        let active = self
            .windows
            .zoom
            .lock()
            .is_ok_and(|zoom| zoom.is_animating());
        if active {
            iced::time::every(std::time::Duration::from_millis(8))
                .map(|_| Message::Window(Event::ZoomTick))
        } else {
            iced::Subscription::none()
        }
    }

    #[cfg(target_os = "macos")]
    fn tick_window_zoom(&self) -> Task<Message> {
        let ids = self
            .windows
            .zoom
            .lock()
            .map(|zoom| zoom.active_windows())
            .unwrap_or_default();
        Task::batch(ids.into_iter().map(|id| {
            let zoom = self.windows.zoom.clone();
            window::run(id, move |window| {
                if let Ok(mut zoom) = zoom.lock() {
                    zoom.tick(id, window);
                }
            })
            .map(|()| Message::Window(Event::ZoomUpdated))
        }))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn toggle_window_zoom(&self, id: window::Id) -> Task<Message> {
        let zoom = self.windows.zoom.clone();
        window::run(id, move |window| {
            if let Ok(mut zoom) = zoom.lock() {
                zoom.toggle(id, window);
            }
        })
        .map(|()| Message::Window(Event::ZoomUpdated))
    }

    pub(super) fn update_window(&mut self, event: Event) -> Task<Message> {
        #[cfg(target_os = "macos")]
        if let Event::Closed(id) = &event
            && let Ok(mut zoom) = self.windows.zoom.lock()
        {
            zoom.forget(*id);
        }
        match event {
            #[cfg(target_os = "macos")]
            Event::ZoomTick => return self.tick_window_zoom(),
            Event::Close(id) if self.windows.is_secondary(id) => return window::close(id),
            Event::Close(id) if self.window_id == Some(id) => {
                if self.protect_editor(&Message::Window(Event::Close(id))) {
                    return self.flush_editor();
                }
                return self.exit();
            }
            Event::Closed(id) if self.windows.settings == Some(id) => {
                self.windows.settings = None;
                self.window_zoom_preview = None;
                self.shortcuts = super::shortcuts::State::default();
            }
            Event::Closed(id) if self.windows.is_deployment(id) => {
                let connections = self.windows.connections == Some(id);
                if connections {
                    self.windows.connections = None;
                } else {
                    self.windows.deployment = None;
                }
                return self.update_module(super::modules::Event::Deployment(
                    crate::modules::deployment::Event::CloseSettings(connections),
                ));
            }
            Event::Closed(id) if self.window_id == Some(id) => {
                self.window_id = None;
                return self.exit();
            }
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            Event::Drag(id) if self.windows.is_secondary(id) => return window::drag(id),
            #[cfg(target_os = "macos")]
            Event::ToggleMaximized(id) if self.windows.is_secondary(id) => {
                return self.toggle_window_zoom(id);
            }
            #[cfg(target_os = "windows")]
            Event::ToggleMaximized(id) if self.windows.is_secondary(id) => {
                return window::toggle_maximize::<Message>(id).chain(
                    window::is_maximized(id)
                        .map(move |value| Message::Window(Event::Maximized(id, value))),
                );
            }
            #[cfg(target_os = "windows")]
            Event::Maximized(id, value) if self.windows.connections == Some(id) => {
                self.windows.connections_maximized = value
            }
            #[cfg(target_os = "windows")]
            Event::Maximized(id, value) if self.windows.deployment == Some(id) => {
                self.windows.deployment_maximized = value
            }
            #[cfg(target_os = "windows")]
            Event::Maximized(id, value) if self.windows.settings == Some(id) => {
                self.windows.maximized = value
            }
            #[cfg(target_os = "windows")]
            Event::Minimize(id) if self.windows.is_secondary(id) => {
                return window::minimize(id, true);
            }
            #[cfg(target_os = "windows")]
            Event::Resize(id, direction)
                if self.windows.is_secondary(id) && !self.windows.secondary_maximized(id) =>
            {
                return window::drag_resize(id, direction);
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn window_title(&self, id: window::Id) -> String {
        self.i18n.text(if self.windows.connections == Some(id) {
            Key::DeploymentConnections
        } else if self.windows.deployment == Some(id) {
            Key::DeploymentProfiles
        } else if self.windows.settings == Some(id) {
            Key::Settings
        } else {
            Key::AppTitle
        })
    }

    pub(super) fn show_window_zoom_feedback(&mut self) -> Task<Message> {
        let phase = ZoomFeedback::Hold(Instant::now());
        self.window_zoom_feedback = Some(phase);
        phase.elapsed()
    }

    pub(super) fn advance_window_zoom_feedback(&mut self, phase: ZoomFeedback) -> Task<Message> {
        if self.window_zoom_feedback != Some(phase) {
            return Task::none();
        }
        if matches!(phase, ZoomFeedback::Hold(_)) && self.animations_enabled() {
            let fade = ZoomFeedback::Fade(Instant::now());
            self.window_zoom_feedback = Some(fade);
            return fade.elapsed();
        }
        self.window_zoom_feedback = None;
        Task::none()
    }

    pub(super) fn window_zoom_feedback_subscription(&self) -> Subscription<Message> {
        if matches!(self.window_zoom_feedback, Some(ZoomFeedback::Fade(_)))
            && self.animations_enabled()
        {
            iced::time::every(Duration::from_millis(16)).map(|_| Message::WindowZoomFeedbackFrame)
        } else {
            Subscription::none()
        }
    }

    pub(super) fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        let presentation = self.motion_presentation();
        motion::with_presentation(presentation, || {
            self.theme().with_typography(|| {
                let mut layers = Stack::new().push(self.window_content(id));
                if let Some(phase) = self.window_zoom_feedback {
                    let opacity = phase.opacity(Instant::now(), presentation.animate);
                    let percentage = self.window_zoom_text(self.workspace.preferences.window_zoom);
                    let badge = container(text(percentage).size(24).font(theme::semibold()))
                        .id("window-zoom-feedback")
                        .padding([10, 20])
                        .style(move |theme| theme::zoom_feedback(theme, opacity));
                    layers = layers.push(container(badge).center(Length::Fill));
                }
                layers.into()
            })
        })
    }

    pub(crate) fn window_zoom_text(&self, zoom: u16) -> String {
        let mut args = FluentArgs::new();
        args.set("zoom", zoom);
        self.i18n.format(Key::WindowZoomPercentage, &args)
    }

    fn window_content(&self, id: window::Id) -> Element<'_, Message> {
        if !self.windows.is_secondary(id) {
            return self.view();
        }
        let content = if self.windows.is_deployment(id) {
            screens::settings::deployment_view(self, self.windows.connections == Some(id))
        } else {
            screens::settings::view(self)
        };
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let content: Element<'_, Message> = {
            use iced::widget::{column, mouse_area};
            let inset = if cfg!(target_os = "macos") { 90. } else { 16. };
            let header = mouse_area(
                container(
                    text(self.window_title(id))
                        .size(13)
                        .font(theme::semibold())
                        .style(theme::MUTED.text()),
                )
                .id("settings-window-header")
                .padding(iced::Padding {
                    left: inset,
                    right: inset,
                    ..iced::Padding::ZERO
                })
                .align_y(iced::alignment::Vertical::Center)
                .align_x(iced::alignment::Horizontal::Center)
                .width(Length::Fill)
                .height(theme::SETTINGS_HEADER_HEIGHT)
                .style(theme::sidebar),
            )
            .on_press(Message::Window(Event::Drag(id)))
            .on_double_click(Message::Window(Event::ToggleMaximized(id)));
            let border = container(iced::widget::space())
                .height(1)
                .width(Length::Fill)
                .style(theme::separator);
            column![header, border, content].height(Length::Fill).into()
        };
        let content = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .id("settings-window-frame")
            .style(theme::secondary_window)
            .into();
        let content = if self.windows.settings == Some(id) {
            screens::settings::shortcut_recording_overlay(self, content)
        } else {
            content
        };
        #[cfg(target_os = "windows")]
        let content = crate::ui::window_chrome::settings_overlay(self, content, id);
        // Quit decisions must remain reachable when a secondary window covers the workspace.
        crate::ui::editor::overlay(self, content)
    }
}

#[cfg(test)]
mod tests;
