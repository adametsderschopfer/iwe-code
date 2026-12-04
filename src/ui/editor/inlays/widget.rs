use super::{Geometry, LayoutMap};
use crate::ui::theme::Theme;
use crate::{
    app::Message,
    ui::theme::{self, iced},
};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        renderer::Renderer as _,
        text::{Paragraph as _, Renderer as _},
        widget::{Operation, Tree},
    },
};
use std::rc::Rc;

pub(in crate::ui::editor) fn wrap<'a>(
    base: impl Into<Element<'a, Message>>,
    map: Rc<LayoutMap<'a>>,
) -> Element<'a, Message> {
    Element::new(Inlays {
        base: base.into(),
        map,
    })
}

struct Inlays<'a> {
    base: Element<'a, Message>,
    map: Rc<LayoutMap<'a>>,
}

fn translate(cursor: mouse::Cursor, bounds: Rectangle, geometry: &Geometry) -> mouse::Cursor {
    let origin = bounds.position();
    let point = |p: Point| {
        if !bounds.contains(p) {
            return p;
        }
        let local = Point::new(p.x - origin.x, p.y - origin.y);
        let p = geometry.source(local);
        Point::new(origin.x + p.x, origin.y + p.y)
    };
    match cursor {
        mouse::Cursor::Available(p) => mouse::Cursor::Available(point(p)),
        mouse::Cursor::Levitating(p) => mouse::Cursor::Levitating(point(p)),
        mouse::Cursor::Unavailable => cursor,
    }
}

impl Widget<Message, Theme, Renderer> for Inlays<'_> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.base));
    }
    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.base
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.base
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
        let geometry = self.map.geometry();
        let bounds = layout.bounds();
        let point = |p: Point| {
            translate(mouse::Cursor::Available(p), bounds, &geometry)
                .position()
                .unwrap_or(p)
        };
        let translated = match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(Event::Mouse(mouse::Event::CursorMoved {
                    position: point(*position),
                }))
            }
            Event::Touch(touch) => {
                use iced::touch::Event::*;
                Some(Event::Touch(match *touch {
                    FingerPressed { id, position } => FingerPressed {
                        id,
                        position: point(position),
                    },
                    FingerMoved { id, position } => FingerMoved {
                        id,
                        position: point(position),
                    },
                    FingerLifted { id, position } => FingerLifted {
                        id,
                        position: point(position),
                    },
                    FingerLost { id, position } => FingerLost {
                        id,
                        position: point(position),
                    },
                }))
            }
            _ => None,
        };
        self.base.as_widget_mut().update(
            &mut tree.children[0],
            translated.as_ref().unwrap_or(event),
            layout,
            translate(cursor, bounds, &geometry),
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
        self.base.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            translate(cursor, layout.bounds(), &self.map.geometry()),
            viewport,
            renderer,
        )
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
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let geometry = self.map.geometry();
        let source_cursor = translate(cursor, bounds, &geometry);
        let draw = |renderer: &mut Renderer, area: Rectangle, delta: f32| {
            if let Some(area) = area.intersection(&clip) {
                renderer.with_layer(area, |renderer| {
                    renderer.with_translation(Vector::new(delta, 0.), |renderer| {
                        self.base.as_widget().draw(
                            &tree.children[0],
                            renderer,
                            theme,
                            style,
                            layout,
                            source_cursor,
                            &(area - Vector::new(delta, 0.)),
                        )
                    })
                });
            }
        };
        if geometry.rows.is_empty() {
            self.base.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
            return;
        }
        let background =
            theme::code_editor(theme, iced::widget::text_editor::Status::Active).background;
        renderer.fill_quad(
            renderer::Quad {
                bounds: clip,
                ..Default::default()
            },
            background,
        );
        let content = bounds.shrink(super::TEXT_PADDING);
        let mut previous_bottom = bounds.y;
        for row in &geometry.rows {
            let y = bounds.y + row.y;
            let bottom = (y + row.height).min(content.y + content.height);
            let top = y.max(content.y);
            if bottom <= top {
                continue;
            }
            if previous_bottom < top {
                draw(
                    renderer,
                    Rectangle {
                        y: previous_bottom,
                        height: top - previous_bottom,
                        ..bounds
                    },
                    -geometry.pan,
                );
            }
            previous_bottom = bottom;
            let strip = Rectangle {
                y: top,
                height: bottom - top,
                ..content
            };
            let mut left = strip.x;
            let mut delta = -geometry.pan;
            for label in &row.labels {
                let x = bounds.x + label.source_x + delta;
                if x > left {
                    draw(
                        renderer,
                        Rectangle {
                            x: left,
                            width: x.min(strip.x + strip.width) - left,
                            ..strip
                        },
                        delta,
                    );
                }
                let area = Rectangle {
                    x,
                    width: label.width,
                    ..strip
                };
                if let Some(visible) = area
                    .intersection(&strip)
                    .and_then(|r| r.intersection(&clip))
                {
                    let top = y + (row.height - label.paragraph.min_height()) / 2.;
                    renderer.fill_paragraph(
                        &label.paragraph,
                        Point::new(x + 2., top),
                        theme::MUTED.resolve(theme),
                        visible,
                    );
                }
                delta += label.width;
                left = (x + label.width).clamp(strip.x, strip.x + strip.width);
            }
            if left < strip.x + strip.width {
                draw(
                    renderer,
                    Rectangle {
                        x: left,
                        width: strip.x + strip.width - left,
                        ..strip
                    },
                    delta,
                );
            }
        }
        if previous_bottom < bounds.y + bounds.height {
            draw(
                renderer,
                Rectangle {
                    y: previous_bottom,
                    height: bounds.y + bounds.height - previous_bottom,
                    ..bounds
                },
                -geometry.pan,
            );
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
        self.base.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
