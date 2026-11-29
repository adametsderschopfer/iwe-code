//! Reveal a full-size workspace panel through a viewport attached to its edge.

use super::theme::iced;
use iced::{
    Element, Length,
    widget::{container, scrollable, scrollable::Scrollable},
};

#[derive(Clone, Copy)]
pub(crate) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

pub(crate) fn viewport<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    edge: Edge,
    full: f32,
    visible: impl Into<Length>,
) -> Scrollable<'a, Message, super::theme::Theme> {
    let bar = scrollable::Scrollbar::hidden();
    let content = container(content);
    match edge {
        Edge::Left | Edge::Right => {
            let viewport = scrollable(content.width(full).height(Length::Fill))
                .direction(scrollable::Direction::Horizontal(bar))
                .width(visible)
                .height(Length::Fill);
            match edge {
                Edge::Left => viewport.anchor_right(),
                _ => viewport.anchor_left(),
            }
        }
        Edge::Top | Edge::Bottom => {
            let viewport = scrollable(content.width(Length::Fill).height(full))
                .direction(scrollable::Direction::Vertical(bar))
                .width(Length::Fill)
                .height(visible);
            match edge {
                Edge::Top => viewport.anchor_bottom(),
                _ => viewport.anchor_top(),
            }
        }
    }
    .wheel_scroll_scale(0.)
}

// PaneGrid assigns the viewport height. Lay out its child at the expanded height.
pub(crate) fn bottom_pane<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    progress: f32,
) -> Element<'a, Message> {
    Element::new(BottomPane {
        content: content.into(),
        progress,
    })
}

use iced::{
    Event, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{self, Renderer as _},
        widget::{Operation, Tree},
    },
};

struct BottomPane<'a, Message> {
    content: Element<'a, Message>,
    progress: f32,
}

impl<Message> Widget<Message, Theme, Renderer> for BottomPane<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let full = if self.progress > 0. {
            Size::new(size.width, size.height / self.progress)
        } else {
            size
        };
        let child = self.content.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(full, full),
        );
        layout::Node::with_children(size, vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.child(0),
            renderer,
            operation,
        );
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
        if self.progress == 1. {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout.child(0),
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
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
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout.child(0),
                cursor,
                &bounds,
            );
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.progress < 1. {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.child(0),
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if self.progress < 1. {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.child(0),
            renderer,
            viewport,
            translation,
        )
    }
}
