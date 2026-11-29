use crate::ui::{motion, theme, theme::iced};
use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{self, Renderer as _},
        widget::{Operation, Tree, tree},
    },
    window,
};
use std::time::Instant;

pub(super) fn layer<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Transition {
        content,
        presentation: motion::current(),
        backdrop: true,
    })
}

pub(super) fn card<'a, Message: 'a>(
    content: Element<'a, Message>,
    presentation: Option<motion::Presentation>,
) -> Element<'a, Message> {
    Element::new(Transition {
        content,
        presentation,
        backdrop: false,
    })
}

struct Transition<'a, Message> {
    content: Element<'a, Message>,
    presentation: Option<motion::Presentation>,
    backdrop: bool,
}

#[derive(Clone, Copy)]
struct State(Instant);

impl<Message> Transition<'_, Message> {
    fn phase(&self, tree: &Tree, now: Instant) -> (f32, bool) {
        let Some(presentation) = self.presentation.filter(|motion| motion.animate) else {
            return (1., false);
        };
        let opened = tree.state.downcast_ref::<State>().0;
        let start = presentation.dialog_closing.unwrap_or(opened);
        let time = now.saturating_duration_since(start).as_secs_f32()
            / theme::DIALOG_TRANSITION.as_secs_f32();
        let progress = motion::eased(time);
        let opacity = if let Some(closing) = presentation.dialog_closing {
            let opening = closing.saturating_duration_since(opened).as_secs_f32()
                / theme::DIALOG_TRANSITION.as_secs_f32();
            motion::eased(opening) * (1. - progress)
        } else {
            progress
        };
        (opacity, time < 1.)
    }

    fn closing(&self) -> bool {
        self.presentation
            .is_some_and(|motion| motion.dialog_closing.is_some())
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Transition<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State(Instant::now()))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        if self.backdrop {
            Size::new(Length::Fill, Length::Fill)
        } else {
            self.content.as_widget().size()
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let limits = if self.backdrop {
            limits.width(Length::Fill).height(Length::Fill)
        } else {
            *limits
        };
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &limits)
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && self.phase(tree, *now).1
        {
            shell.request_redraw_at(*now + std::time::Duration::from_millis(16));
        }
        if self.closing() {
            return;
        }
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
        let (progress, _) = self.phase(tree, Instant::now());
        let bounds = layout.bounds();
        if self.backdrop {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    ..Default::default()
                },
                Color::BLACK.scale_alpha(theme.backdrop_opacity() * progress),
            );
        }
        let draw = |renderer: &mut Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        };
        if self.backdrop || progress == 1. {
            draw(renderer);
        } else {
            let offset = Vector::new(0., 6. * (1. - progress));
            let reveal = (progress / 0.6).min(1.);
            let inset = bounds.height * (1. - reveal) / 2.;
            let clip = Rectangle {
                y: bounds.y + inset,
                height: bounds.height * reveal,
                ..bounds
            } + offset;
            if let Some(clip) = clip.intersection(viewport) {
                renderer.with_layer(clip, |renderer| renderer.with_translation(offset, draw));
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
        if self.closing() {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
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
        if self.closing() {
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
