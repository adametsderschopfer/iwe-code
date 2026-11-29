//! Coordinate workspace panel visibility independently of module runtimes.

use super::{App, Message, Panel, windows};
use crate::{
    domain::{
        modules::{Placement, WidgetNode},
        workspace::FilePanel,
    },
    modules::ModuleId,
    ui::theme,
};
use iced::{Subscription, widget::pane_grid};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Spaces,
    Deployment,
    Top,
    Left,
    Right,
    Bottom,
}

const SLOTS: [Slot; 6] = [
    Slot::Spaces,
    Slot::Deployment,
    Slot::Top,
    Slot::Left,
    Slot::Right,
    Slot::Bottom,
];

impl Slot {
    const fn zone(self) -> Option<Placement> {
        match self {
            Self::Top => Some(Placement::Top),
            Self::Left => Some(Placement::Left),
            Self::Right => Some(Placement::Right),
            Self::Bottom => Some(Placement::Bottom),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Slide<T> {
    item: T,
    start: Instant,
    from: f32,
    opening: bool,
}

impl<T> Slide<T> {
    fn progress(&self, now: Instant) -> f32 {
        let time = (now.saturating_duration_since(self.start).as_secs_f32()
            / theme::PANEL_SLIDE_TRANSITION.as_secs_f32())
        .min(1.);
        let eased = crate::ui::motion::eased(time);
        self.from + (f32::from(self.opening) - self.from) * eased
    }

    fn finished(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= theme::PANEL_SLIDE_TRANSITION
    }
}

fn change<T: Copy + Eq>(
    slide: &mut Option<Slide<T>>,
    before: Option<T>,
    after: Option<T>,
    now: Instant,
) {
    if before == after {
        return;
    }
    if let Some(active) = slide {
        let opening = after == Some(active.item);
        if opening != active.opening {
            *active = Slide {
                start: now,
                from: active.progress(now),
                opening,
                ..*active
            };
        }
    } else if let Some(item) = before.or(after) {
        *slide = Some(Slide {
            item,
            start: now,
            from: f32::from(before.is_some()),
            opening: before.is_none(),
        });
    }
}

fn advance<T: Copy + Eq>(slide: &mut Option<Slide<T>>, target: Option<T>, now: Instant) {
    if let Some(active) = slide.filter(|active| active.finished(now)) {
        *slide = target
            .filter(|item| *item != active.item)
            .map(|item| Slide {
                item,
                start: now,
                from: 0.,
                opening: true,
            });
    }
}

#[derive(Clone, Copy)]
struct Bottom {
    id: ModuleId,
    ratio: f32,
}

pub(super) struct Targets {
    slots: [bool; SLOTS.len()],
    files: Option<FilePanel>,
    bottom: Option<Bottom>,
}

#[derive(Default)]
pub(super) struct Motion {
    slots: [Option<Slide<()>>; SLOTS.len()],
    files: Option<Slide<FilePanel>>,
    bottom: Option<Slide<ModuleId>>,
    bottom_view: Option<BottomView>,
    outgoing_zones: BTreeMap<Placement, OutgoingZone>,
}

pub(crate) struct OutgoingZone {
    pub id: String,
    pub title: String,
    pub panel: Option<WidgetNode>,
}

struct BottomView {
    id: ModuleId,
    ratio: f32,
    panes: pane_grid::State<Panel>,
    split: pane_grid::Split,
    progress: f32,
}

impl App {
    pub(crate) fn animations_enabled(&self) -> bool {
        self.workspace.preferences.interface_animations && !windows::reduce_motion()
    }

    pub(super) fn clear_disabled_motion(&mut self) {
        if !self.animations_enabled() {
            self.panel_motion = Motion::default();
        }
    }

    fn slot_open(&self, slot: Slot) -> bool {
        match slot {
            Slot::Spaces => self.workspace.preferences.show_spaces_sidebar,
            Slot::Deployment => self.module_open(ModuleId::Deployment),
            _ => slot.zone().is_some_and(|zone| {
                self.modules.external.registry.modules.iter().any(|module| {
                    module.manifest.placement == zone && self.external_enabled(&module.manifest.id)
                })
            }),
        }
    }

    fn file_panel_target(&self) -> Option<FilePanel> {
        (self.file_panel_visible && self.workspace.directory().is_some()).then_some(self.file_panel)
    }

    fn bottom_target(&self) -> Option<Bottom> {
        let pane_grid::Node::Split { ratio, .. } = self.panes.layout() else {
            return None;
        };
        self.panes.iter().find_map(|(_, panel)| match panel {
            Panel::Module(id) => Some(Bottom {
                id: *id,
                ratio: *ratio,
            }),
            Panel::Workspace => None,
        })
    }

    pub(super) fn panel_targets(&self) -> Targets {
        Targets {
            slots: SLOTS.map(|slot| self.slot_open(slot)),
            files: self.file_panel_target(),
            bottom: self.bottom_target(),
        }
    }

    pub(super) fn retain_outgoing_zone(&mut self, message: &Message) {
        use super::modules::{Event, external::Event as External};
        let Message::Module(Event::External(
            External::SetEnabled(id, false) | External::Remove(id),
        )) = message
        else {
            return;
        };
        let Some(module) = self.modules.external.registry.get(id) else {
            return;
        };
        let zone = module.manifest.placement;
        if zone == Placement::Header
            || !self.external_enabled(id)
            || self.external_zone_modules(zone).len() != 1
        {
            return;
        }
        let title = module
            .manifest
            .name
            .resolve(self.i18n.language().code())
            .to_owned();
        let panel = self
            .modules
            .external
            .sessions
            .get(id)
            .and_then(|session| session.panel.clone());
        self.panel_motion.outgoing_zones.insert(
            zone,
            OutgoingZone {
                id: id.clone(),
                title,
                panel,
            },
        );
    }

    pub(crate) fn outgoing_zone(&self, zone: Placement) -> Option<&OutgoingZone> {
        SLOTS
            .iter()
            .any(|slot| slot.zone() == Some(zone) && self.panel_moving(*slot))
            .then(|| self.panel_motion.outgoing_zones.get(&zone))
            .flatten()
    }

    pub(super) fn sync_panel_motion(&mut self, before: Targets) {
        if self.window_id.is_none() {
            return;
        }
        let after = self.panel_targets();
        if before.slots == after.slots
            && before.files == after.files
            && before.bottom.map(|panel| panel.id) == after.bottom.map(|panel| panel.id)
        {
            return;
        }
        if !self.animations_enabled() {
            self.panel_motion = Motion::default();
            return;
        }
        let now = Instant::now();
        for ((slide, before), after) in self
            .panel_motion
            .slots
            .iter_mut()
            .zip(before.slots)
            .zip(after.slots)
        {
            change(slide, before.then_some(()), after.then_some(()), now);
        }
        change(&mut self.panel_motion.files, before.files, after.files, now);
        change(
            &mut self.panel_motion.bottom,
            before.bottom.map(|panel| panel.id),
            after.bottom.map(|panel| panel.id),
            now,
        );
        self.update_bottom_view(before.bottom, after.bottom, now);
    }

    fn update_bottom_view(
        &mut self,
        previous: Option<Bottom>,
        target: Option<Bottom>,
        now: Instant,
    ) {
        let motion = &mut self.panel_motion;
        let Some(slide) = motion.bottom else {
            motion.bottom_view = None;
            return;
        };
        if motion
            .bottom_view
            .as_ref()
            .is_none_or(|view| view.id != slide.item)
        {
            let Some(panel) = previous
                .filter(|panel| panel.id == slide.item)
                .or_else(|| target.filter(|panel| panel.id == slide.item))
            else {
                return;
            };
            let (mut panes, top) = pane_grid::State::new(Panel::Workspace);
            let Some((_, split)) =
                panes.split(pane_grid::Axis::Horizontal, top, Panel::Module(panel.id))
            else {
                return;
            };
            motion.bottom_view = Some(BottomView {
                panes,
                split,
                id: panel.id,
                ratio: panel.ratio,
                progress: 0.,
            });
        }
        if let Some(view) = &mut motion.bottom_view {
            view.progress = slide.progress(now);
            let ratio = 1. - (1. - view.ratio) * view.progress;
            view.panes.resize(view.split, ratio);
        }
    }

    pub(super) fn advance_panel_motion(&mut self, now: Instant) {
        if !self.animations_enabled() {
            self.panel_motion = Motion::default();
            return;
        }
        let targets = self.panel_targets();
        for (slide, open) in self.panel_motion.slots.iter_mut().zip(targets.slots) {
            advance(slide, open.then_some(()), now);
        }
        self.panel_motion.outgoing_zones.retain(|zone, _| {
            SLOTS.iter().any(|slot| {
                slot.zone() == Some(*zone)
                    && (targets.slots[*slot as usize]
                        || self.panel_motion.slots[*slot as usize].is_some())
            })
        });
        advance(&mut self.panel_motion.files, targets.files, now);
        advance(
            &mut self.panel_motion.bottom,
            targets.bottom.map(|panel| panel.id),
            now,
        );
        self.update_bottom_view(None, targets.bottom, now);
    }

    pub(super) fn panel_motion_subscription(&self) -> Subscription<Message> {
        let motion = &self.panel_motion;
        if motion.slots.iter().any(Option::is_some)
            || motion.files.is_some()
            || motion.bottom.is_some()
        {
            iced::time::every(Duration::from_millis(8)).map(Message::PanelMotionFrame)
        } else {
            Subscription::none()
        }
    }

    pub(crate) fn panel_progress(&self, slot: Slot) -> f32 {
        self.panel_progress_at(slot, Instant::now())
    }

    fn panel_progress_at(&self, slot: Slot, now: Instant) -> f32 {
        self.panel_motion.slots[slot as usize].map_or_else(
            || f32::from(self.slot_open(slot)),
            |slide| slide.progress(now),
        )
    }

    pub(crate) fn panel_moving(&self, slot: Slot) -> bool {
        self.panel_motion.slots[slot as usize].is_some()
    }

    pub(crate) fn file_panel_slide(&self) -> (FilePanel, f32, bool) {
        self.panel_motion.files.map_or(
            (self.file_panel, f32::from(self.file_panel_visible), false),
            |slide| (slide.item, slide.progress(Instant::now()), true),
        )
    }

    pub(crate) fn animated_bottom_panes(&self) -> Option<(&pane_grid::State<Panel>, f32)> {
        self.panel_motion
            .bottom_view
            .as_ref()
            .map(|view| (&view.panes, view.progress))
    }
}

#[cfg(test)]
mod tests;
