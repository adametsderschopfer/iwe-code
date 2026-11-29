//! Reorder column rows while preserving clicks and trailing row actions.

mod project;

use super::theme;
use crate::ui::theme::iced;
use iced::{
    Border, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{self, Renderer as _},
        widget::{Operation, Tree, tree},
    },
    keyboard,
    widget::Column,
    window,
};
use std::time::{Duration, Instant};

pub(crate) fn column<'a, Message: 'a>(
    content: Column<'a, Message>,
    action_width: f32,
    on_move: impl Fn(usize, usize) -> Message + 'a,
    on_scroll: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Reorder {
        content: content.into(),
        action_width,
        groups: None,
        on_move: Box::new(on_move),
        on_scroll: Some(Box::new(on_scroll)),
    })
}

pub(crate) fn fixed_column<'a, Message: 'a>(
    content: Column<'a, Message>,
    on_move: impl Fn(usize, usize) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Reorder {
        content: content.into(),
        action_width: 0.,
        groups: None,
        on_move: Box::new(on_move),
        on_scroll: None,
    })
}

pub(crate) fn groups<'a, Message: 'a>(
    content: Column<'a, Message>,
    project_counts: Vec<usize>,
    has_pinned: bool,
    on_move: impl Fn(usize, usize) -> Message + 'a,
    on_project_drop: impl Fn(usize, usize, usize, Option<usize>) -> Option<Message> + 'a,
    on_scroll: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Reorder {
        content: content.into(),
        action_width: 36.,
        groups: Some(Groups {
            project_counts,
            has_pinned,
            on_project_drop: Box::new(on_project_drop),
        }),
        on_move: Box::new(on_move),
        on_scroll: Some(Box::new(on_scroll)),
    })
}

type ProjectDrop<'a, Message> = dyn Fn(usize, usize, usize, Option<usize>) -> Option<Message> + 'a;

struct Groups<'a, Message> {
    project_counts: Vec<usize>,
    has_pinned: bool,
    on_project_drop: Box<ProjectDrop<'a, Message>>,
}

struct Reorder<'a, Message> {
    content: Element<'a, Message>,
    action_width: f32,
    groups: Option<Groups<'a, Message>>,
    on_move: Box<dyn Fn(usize, usize) -> Message + 'a>,
    on_scroll: Option<Box<dyn Fn(f32) -> Message + 'a>>,
}

#[derive(Clone, Copy)]
enum Source {
    Row(usize),
    Project { group: usize, row: usize },
}

struct Drop<Message> {
    message: Message,
    indicator: Indicator,
}

enum Indicator {
    Line(Rectangle),
    Project {
        space: Rectangle,
        insertion: Option<Rectangle>,
    },
}

#[derive(Default)]
struct State {
    drag: Option<Drag>,
}

struct Drag {
    source: Source,
    origin: Point,
    grab_offset: Vector,
    pointer_offset: Vector,
    active: bool,
    last_scroll: Instant,
}

fn target(
    bounds: Rectangle,
    rows: impl Iterator<Item = Rectangle>,
    cursor: mouse::Cursor,
    viewport: &Rectangle,
    source: usize,
) -> Option<(usize, f32)> {
    let visible = bounds.intersection(viewport)?;
    let position = cursor.position().filter(|point| visible.contains(*point))?;
    let (slot, edge, count) = insertion(rows, position.y, bounds.y);
    (source < count).then_some((slot.saturating_sub(usize::from(slot > source)), edge))
}

fn insertion(rows: impl Iterator<Item = Rectangle>, y: f32, top: f32) -> (usize, f32, usize) {
    let mut slot = 0;
    let mut edge = top;
    let mut count = 0;
    for row in rows {
        count += 1;
        if y >= row.center_y() {
            slot += 1;
            edge = row.y + row.height;
        } else if slot == count - 1 {
            edge = row.y;
        }
    }
    (slot, edge, count)
}

fn collapse_groups(node: layout::Node, skip: usize) -> layout::Node {
    let mut removed = 0.;
    let children = node
        .children()
        .iter()
        .enumerate()
        .map(|(index, group)| {
            if index < skip {
                return group.clone();
            }
            // A group column pairs its widgets with the supplied layout children.
            // Keep just the heading in the layout and leave the widget tree intact.
            let heading = group.children()[0].clone();
            let bounds = group.bounds();
            let height = heading.bounds().y + heading.size().height;
            let position = Point::new(bounds.x, bounds.y - removed);
            removed += bounds.height - height;
            layout::Node::with_children(Size::new(bounds.width, height), vec![heading])
                .move_to(position)
        })
        .collect();
    layout::Node::with_children(
        Size::new(node.size().width, node.size().height - removed),
        children,
    )
}

impl<Message> Reorder<'_, Message> {
    fn dragging_space(&self, drag: &Drag) -> bool {
        self.groups.is_some() && drag.active && matches!(drag.source, Source::Row(_))
    }

    fn source_at(&self, layout: Layout<'_>, point: Point) -> Option<Source> {
        for (group, entry) in layout.children().enumerate() {
            if !entry.bounds().contains(point) {
                continue;
            }
            let Some(groups) = &self.groups else {
                return (point.x < entry.bounds().x + entry.bounds().width - self.action_width)
                    .then_some(Source::Row(group));
            };
            let heading = entry.children().next()?.bounds();
            if heading.contains(point) {
                return (!(groups.has_pinned && group == 0)
                    && point.x < heading.x + heading.width - self.action_width)
                    .then_some(Source::Row(group));
            }
            if groups
                .project_counts
                .get(group)
                .copied()
                .unwrap_or_default()
                > 0
            {
                return entry
                    .children()
                    .nth(1)?
                    .children()
                    .position(|row| row.bounds().contains(point))
                    .map(|row| Source::Project { group, row });
            }
        }
        None
    }

    fn source_bounds(&self, layout: Layout<'_>, source: Source) -> Option<Rectangle> {
        match source {
            Source::Row(index) => {
                let entry = layout.children().nth(index)?;
                Some(if self.groups.is_some() {
                    entry.children().next()?.bounds()
                } else {
                    entry.bounds()
                })
            }
            Source::Project { group, row } => Some(
                layout
                    .children()
                    .nth(group)?
                    .children()
                    .nth(1)?
                    .children()
                    .nth(row)?
                    .bounds(),
            ),
        }
    }

    fn drop_at(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        source: Source,
    ) -> Option<Drop<Message>> {
        let line = |bounds: Rectangle, edge: f32| Rectangle {
            x: bounds.x,
            y: edge - 1.,
            width: bounds.width,
            height: 2.,
        };
        match source {
            Source::Row(source) => {
                let skip =
                    usize::from(self.groups.as_ref().is_some_and(|groups| groups.has_pinned));
                let bounds = layout.bounds();
                let rows = layout.children().skip(skip);
                let bounds = Rectangle {
                    y: layout.children().nth(skip)?.bounds().y,
                    ..bounds
                };
                let bottom = if self.groups.is_some() {
                    viewport.y + viewport.height
                } else {
                    layout.bounds().y + layout.bounds().height
                };
                let bounds = Rectangle {
                    height: (bottom - bounds.y).max(0.),
                    ..bounds
                };
                let source = source.checked_sub(skip)?;
                let (destination, edge) = target(
                    bounds,
                    rows.map(|row| row.bounds()),
                    cursor,
                    viewport,
                    source,
                )?;
                (source != destination).then(|| Drop {
                    message: (self.on_move)(source, destination),
                    indicator: Indicator::Line(line(bounds, edge)),
                })
            }
            Source::Project { group, row } => {
                let groups = self.groups.as_ref()?;
                let position = cursor
                    .position()
                    .filter(|point| viewport.contains(*point))?;
                let source = self.source_bounds(layout, source)?;
                let position = project::original_position(source, position);
                let (destination, entry) =
                    layout.children().enumerate().find(|(index, entry)| {
                        !(groups.has_pinned && *index == 0) && entry.bounds().contains(position)
                    })?;
                let project_list = entry.children().nth(1).filter(|projects| {
                    groups
                        .project_counts
                        .get(destination)
                        .is_some_and(|count| *count > 0)
                        && position.y >= projects.bounds().y
                        && position.y <= projects.bounds().y + projects.bounds().height
                });
                let (slot, insertion) = project_list.map_or((None, None), |projects| {
                    let (slot, edge, _) = insertion(
                        projects.children().map(|project| project.bounds()),
                        position.y,
                        projects.bounds().y,
                    );
                    let slot = slot.saturating_sub(usize::from(group == destination && slot > row));
                    let insertion = projects.children().next().map(|project| Rectangle {
                        y: edge,
                        height: source.height,
                        ..project.bounds()
                    });
                    (Some(slot), insertion)
                });
                if group == destination && slot.is_none_or(|slot| slot == row) {
                    return None;
                }
                Some(Drop {
                    message: (groups.on_project_drop)(group, row, destination, slot)?,
                    indicator: Indicator::Project {
                        space: entry.bounds(),
                        insertion,
                    },
                })
            }
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Reorder<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        if let Some(groups) = &self.groups
            && tree
                .state
                .downcast_ref::<State>()
                .drag
                .as_ref()
                .is_some_and(|drag| self.dragging_space(drag))
        {
            collapse_groups(node, usize::from(groups.has_pinned))
        } else {
            node
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(position) = cursor.position()
                    && viewport.contains(position)
                    && let Some(source) = self.source_at(layout, position)
                    && let Some(bounds) = self.source_bounds(layout, source)
                {
                    state.drag = Some(Drag {
                        source,
                        origin: position,
                        grab_offset: position - bounds.position(),
                        pointer_offset: position - viewport.position(),
                        active: false,
                        last_scroll: Instant::now(),
                    });
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(drag) = &mut state.drag
                    && let Some(position) = cursor.position()
                {
                    // Scroll containers translate the cursor, but retain window coordinates in events.
                    if !drag.active && drag.origin.distance(position) > 6. {
                        drag.active = true;
                        if self.dragging_space(drag) {
                            shell.invalidate_layout();
                        }
                    }
                    drag.pointer_offset = position - viewport.position();
                    if drag.active {
                        shell.request_redraw();
                    }
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(drag) = state.drag.take() {
                    if drag.active {
                        let cursor = if matches!(drag.source, Source::Project { .. })
                            && cursor
                                .position()
                                .is_some_and(|point| viewport.contains(point))
                        {
                            mouse::Cursor::Available(viewport.position() + drag.pointer_offset)
                        } else {
                            cursor
                        };
                        if let Some(drop) = self.drop_at(layout, cursor, viewport, drag.source) {
                            shell.publish(drop.message);
                        }
                        if self.dragging_space(&drag) {
                            shell.invalidate_layout();
                        }
                        shell.request_redraw();
                        shell.capture_event();
                        return;
                    }
                    if self
                        .source_bounds(layout, drag.source)
                        .is_some_and(|bounds| {
                            cursor.is_over(bounds)
                                && cursor
                                    .position()
                                    .is_some_and(|point| viewport.contains(point))
                        })
                    {
                        let mut messages = Vec::new();
                        let mut press = Shell::new(&mut messages);
                        self.content.as_widget_mut().update(
                            &mut tree.children[0],
                            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                            layout,
                            cursor,
                            renderer,
                            clipboard,
                            &mut press,
                            viewport,
                        );
                        self.content.as_widget_mut().update(
                            &mut tree.children[0],
                            event,
                            layout,
                            cursor,
                            renderer,
                            clipboard,
                            shell,
                            viewport,
                        );
                        shell.merge(press, std::convert::identity);
                        return;
                    }
                }
            }
            Event::Window(window::Event::Unfocused) | Event::Mouse(mouse::Event::CursorLeft) => {
                if state
                    .drag
                    .take()
                    .is_some_and(|drag| self.dragging_space(&drag))
                {
                    shell.invalidate_layout();
                }
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if state
                .drag
                .as_ref()
                .is_some_and(|drag| self.dragging_space(drag)) =>
            {
                state.drag = None;
                shell.invalidate_layout();
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                if let Some(drag) = &mut state.drag
                    && drag.active
                    && let Some(visible) = layout.bounds().intersection(viewport)
                    && let Some(position) =
                        cursor.position().filter(|point| visible.contains(*point))
                {
                    let bounds = layout.bounds();
                    let speed = if position.y < visible.y + 28. && bounds.y < visible.y {
                        -420.
                    } else if position.y > visible.y + visible.height - 28.
                        && bounds.y + bounds.height > visible.y + visible.height
                    {
                        420.
                    } else {
                        0.
                    };
                    if speed != 0.
                        && let Some(on_scroll) = &self.on_scroll
                    {
                        let elapsed = now
                            .saturating_duration_since(drag.last_scroll)
                            .as_secs_f32()
                            .min(0.05);
                        shell.publish(on_scroll(speed * elapsed));
                        shell.request_redraw_at(*now + Duration::from_millis(16));
                    }
                    drag.last_scroll = *now;
                }
            }
            _ => {}
        }
        let cursor = if state
            .drag
            .as_ref()
            .is_some_and(|drag| drag.active && self.groups.is_some())
        {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if tree
            .state
            .downcast_ref::<State>()
            .drag
            .as_ref()
            .is_some_and(|drag| drag.active)
        {
            mouse::Interaction::Grabbing
        } else {
            self.content.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let drag = tree
            .state
            .downcast_ref::<State>()
            .drag
            .as_ref()
            .filter(|drag| drag.active);
        if let Some(drag) = drag
            && let Source::Project { group, .. } = drag.source
            && let Some(source) = self.source_bounds(layout, drag.source)
            && let Some(group) = layout.children().nth(group)
        {
            let position = cursor
                .position()
                .map(|_| viewport.position() + drag.pointer_offset);
            let destination = position
                .and_then(|position| {
                    self.drop_at(
                        layout,
                        mouse::Cursor::Available(position),
                        viewport,
                        drag.source,
                    )
                })
                .and_then(|drop| match drop.indicator {
                    Indicator::Project { space, insertion } => Some((space, insertion)),
                    Indicator::Line(_) => None,
                });
            project::Paint {
                content: self.content.as_widget(),
                tree: &tree.children[0],
                layout,
                theme,
                style,
                viewport: *viewport,
            }
            .draw(
                renderer,
                source,
                group.bounds(),
                destination,
                position.map(|position| position - drag.grab_offset),
            );
            return;
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            if drag.is_some() {
                mouse::Cursor::Unavailable
            } else {
                cursor
            },
            viewport,
        );
        if let Some(drag) = drag
            && let Some(clip) = layout.bounds().intersection(viewport)
            && let Some(source) = self.source_bounds(layout, drag.source)
        {
            renderer.with_layer(clip, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: source,
                        border: Border {
                            color: theme::BLUE.resolve(theme),
                            width: 1.,
                            radius: theme.control_radius().into(),
                        },
                        ..Default::default()
                    },
                    theme::BLUE.resolve(theme).scale_alpha(0.12),
                );
                if let Some(Drop {
                    indicator: Indicator::Line(mut bounds),
                    ..
                }) = self.drop_at(layout, cursor, viewport, drag.source)
                {
                    bounds.y = bounds
                        .y
                        .clamp(clip.y, (clip.y + clip.height - bounds.height).max(clip.y));
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds,
                            ..Default::default()
                        },
                        theme::BLUE.resolve(theme),
                    );
                }
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if tree
            .state
            .downcast_ref::<State>()
            .drag
            .as_ref()
            .is_some_and(|drag| drag.active)
        {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests;
