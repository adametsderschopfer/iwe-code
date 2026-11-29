//! Reveal row actions when the pointer enters the row.

use super::theme;
use crate::ui::theme::iced;
use iced::{
    Animation, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{self, Renderer as _},
        widget::{
            Operation, Tree,
            operation::{self, focusable},
            tree,
        },
    },
    window,
};
use std::time::{Duration, Instant};

pub(crate) fn sides<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    leading: impl Into<Element<'a, Message>>,
    trailing: impl Into<Element<'a, Message>>,
    animate: bool,
) -> Element<'a, Message> {
    Element::new(Actions {
        children: vec![content.into(), trailing.into(), leading.into()],
        animate,
        reserve: false,
        selected: false,
    })
}

/// Keep columns aligned while a row action is hidden.
pub(crate) fn reserved_trailing<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    action: impl Into<Element<'a, Message>>,
    selected: bool,
) -> Element<'a, Message> {
    Element::new(Actions {
        children: vec![content.into(), action.into()],
        animate: false,
        reserve: true,
        selected,
    })
}

struct Actions<'a, Message> {
    children: Vec<Element<'a, Message>>,
    animate: bool,
    reserve: bool,
    selected: bool,
}

struct State {
    animation: Animation<bool>,
    progress: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            animation: Animation::new(false).duration(theme::SPACE_ACTION_TRANSITION),
            progress: 0.,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Actions<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        self.children[0].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        const GAP: f32 = 4.;
        let width = limits.width(Length::Fill).max().width;
        let action_limits = layout::Limits::new(Size::ZERO, limits.max());
        let trailing = self.children[1].as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &action_limits,
        );
        let leading = self.children.get_mut(2).map(|child| {
            child
                .as_widget_mut()
                .layout(&mut tree.children[2], renderer, &action_limits)
        });
        let progress = tree.state.downcast_ref::<State>().progress;
        let trailing_inset =
            (trailing.size().width + GAP) * if self.reserve { 1. } else { progress };
        let leading_inset = leading
            .as_ref()
            .map_or(0., |node| node.size().width * progress);
        let content_limits = if self.reserve {
            limits.shrink(Size::new(trailing_inset, 0.))
        } else {
            limits.width((width - leading_inset - trailing_inset).max(0.))
        };
        let content = self.children[0].as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &content_limits,
        );
        let height = content
            .size()
            .height
            .max(trailing.size().height)
            .max(leading.as_ref().map_or(0., |node| node.size().height));
        let trailing_y = (height - trailing.size().height) / 2.;
        let mut children = vec![
            content.move_to(Point::new(leading_inset, 0.)),
            trailing.move_to(Point::new(width - trailing_inset + GAP, trailing_y)),
        ];
        if let Some(leading) = leading {
            let x = leading_inset - leading.size().width;
            let y = (height - leading.size().height) / 2.;
            children.push(leading.move_to(Point::new(x, y)));
        }
        layout::Node::with_children(Size::new(width, height), children)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child
                .as_widget_mut()
                .operate(tree, layout, renderer, operation);
        }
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
        let visible = layout.bounds().intersection(viewport);
        let active = visible.is_some_and(|bounds| cursor.is_over(bounds));
        let focused = self.reserve && !active && !self.selected && {
            let mut count = focusable::count();
            self.operate(
                tree,
                layout,
                renderer,
                &mut operation::black_box(&mut count),
            );
            matches!(count.finish(), operation::Outcome::Some(count) if count.focused.is_some())
        };
        let reveal = active || focused || self.selected;
        let state = tree.state.downcast_mut::<State>();
        let now = match event {
            Event::Window(window::Event::RedrawRequested(now)) => *now,
            _ => Instant::now(),
        };
        if reveal != state.animation.value() {
            state.animation.go_mut(reveal, now);
            shell.request_redraw();
        }
        let redraw = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if redraw || !self.animate {
            let progress = if self.animate {
                state.animation.interpolate(0., 1., now)
            } else {
                f32::from(reveal)
            };
            if progress != state.progress {
                state.progress = progress;
                if !self.reserve {
                    shell.invalidate_layout();
                }
                shell.request_redraw();
            }
            if self.animate && state.animation.is_animating(now) {
                shell.request_redraw_at(now + Duration::from_millis(16));
            }
        }

        // Forward release events even after the pointer leaves so pressed buttons reset.
        for ((child, tree), child_layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .rev()
        {
            let child_cursor = if active {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
            child.as_widget_mut().update(
                tree,
                event,
                child_layout,
                child_cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if shell.is_event_captured() {
                return;
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !layout
            .bounds()
            .intersection(viewport)
            .is_some_and(|bounds| cursor.is_over(bounds))
        {
            return mouse::Interaction::None;
        }
        let show_actions =
            !self.reserve || self.selected || tree.state.downcast_ref::<State>().progress > 0.;
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
            .rev()
            .filter(|(index, _)| *index == 0 || show_actions)
            .map(|(_, ((child, tree), layout))| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .find(|interaction| *interaction != mouse::Interaction::None)
            .unwrap_or_default()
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
        let Some(clip) = layout.bounds().intersection(viewport) else {
            return;
        };
        let show_actions =
            !self.reserve || self.selected || tree.state.downcast_ref::<State>().progress > 0.;
        renderer.with_layer(clip, |renderer| {
            for (index, ((child, tree), layout)) in self
                .children
                .iter()
                .zip(&tree.children)
                .zip(layout.children())
                .enumerate()
            {
                if (index == 0 || show_actions) && layout.bounds().intersects(&clip) {
                    child
                        .as_widget()
                        .draw(tree, renderer, theme, style, layout, cursor, &clip);
                }
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
