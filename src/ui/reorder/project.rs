use super::{
    Layout, Point, Rectangle, Renderer, Theme, Tree, Vector, Widget, mouse, renderer, theme,
};
use crate::ui::theme::iced::{Border, Color, Shadow, advanced::Renderer as _};

pub(super) struct Paint<'a, Message> {
    pub content: &'a dyn Widget<Message, Theme, Renderer>,
    pub tree: &'a Tree,
    pub layout: Layout<'a>,
    pub theme: &'a Theme,
    pub style: &'a renderer::Style,
    pub viewport: Rectangle,
}

/// Convert a point in the compacted list to the original row coordinates.
pub(super) fn original_position(source: Rectangle, position: Point) -> Point {
    if position.y >= source.y {
        position + Vector::new(0., source.height)
    } else {
        position
    }
}

pub(super) fn row_offset(source: Rectangle, edge: Option<f32>, y: f32) -> f32 {
    let removed = if y >= source.y + source.height {
        source.height
    } else {
        0.
    };
    let inserted = if edge.is_some_and(|edge| y >= edge) {
        source.height
    } else {
        0.
    };
    inserted - removed
}

pub(super) fn insertion_frame(source: Rectangle, insertion: Rectangle) -> Rectangle {
    Rectangle {
        y: insertion.y + row_offset(source, None, insertion.y) + 1.,
        height: insertion.height - 2.,
        ..insertion
    }
}

impl<Message> Paint<'_, Message> {
    pub fn draw(
        &self,
        renderer: &mut Renderer,
        source: Rectangle,
        source_space: Rectangle,
        destination: Option<(Rectangle, Option<Rectangle>)>,
        ghost: Option<Point>,
    ) {
        let bounds = self.layout.bounds();
        let source_bottom = source.y + source.height;
        let insertion = destination.and_then(|(_, insertion)| insertion);
        let edge = insertion.map(|insertion| insertion.y);
        let offset = |y| row_offset(source, edge, y);
        let mut cuts = [
            bounds.y,
            source.y,
            source_bottom,
            bounds.y + bounds.height,
            edge.unwrap_or(bounds.y),
        ];
        self.draw_list(renderer, &mut cuts, source, offset);

        let accent = theme::BLUE.resolve(self.theme);
        let space_bounds = |space: Rectangle| {
            let top = space.y + offset(space.y);
            let bottom = space.y + space.height;
            Rectangle {
                y: top,
                height: bottom + offset(bottom) - top,
                ..space
            }
        };
        if let Some((space, _)) = destination.filter(|(space, _)| *space != source_space) {
            frame(
                renderer,
                space_bounds(source_space),
                self.viewport,
                accent.scale_alpha(0.55),
            );
            frame(renderer, space_bounds(space), self.viewport, accent);
        } else {
            frame(renderer, space_bounds(source_space), self.viewport, accent);
        }
        if let Some(insertion) = insertion {
            frame(
                renderer,
                insertion_frame(source, insertion),
                self.viewport,
                accent,
            );
        }

        let Some(ghost) = ghost else { return };
        let translation = ghost - source.position();
        let ghost = source + translation;
        if let Some(visible) = ghost.intersection(&self.viewport) {
            renderer.with_layer(self.viewport, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: ghost,
                        border: Border {
                            color: accent,
                            width: 1.,
                            radius: self.theme.control_radius().into(),
                        },
                        shadow: Shadow {
                            color: Color::BLACK.scale_alpha(0.3),
                            offset: Vector::new(0., 3.),
                            blur_radius: 8.,
                        },
                        ..Default::default()
                    },
                    theme::ELEVATED.resolve(self.theme),
                );
                self.draw_region(renderer, visible, translation);
            });
        }
    }

    fn draw_list(
        &self,
        renderer: &mut Renderer,
        cuts: &mut [f32],
        source: Rectangle,
        offset: impl Fn(f32) -> f32,
    ) {
        cuts.sort_by(f32::total_cmp);
        for band in cuts.windows(2) {
            let (top, bottom) = (band[0], band[1]);
            if top == bottom || (top >= source.y && top < source.y + source.height) {
                continue;
            }
            let translation = Vector::new(0., offset(top));
            let painted = Rectangle {
                y: top + translation.y,
                height: bottom - top,
                ..self.layout.bounds()
            };
            if let Some(visible) = painted.intersection(&self.viewport) {
                self.draw_region(renderer, visible, translation);
            }
        }
    }

    fn draw_region(&self, renderer: &mut Renderer, visible: Rectangle, translation: Vector) {
        renderer.with_layer(visible, |renderer| {
            renderer.with_translation(translation, |renderer| {
                self.content.draw(
                    self.tree,
                    renderer,
                    self.theme,
                    self.style,
                    self.layout,
                    mouse::Cursor::Unavailable,
                    &(visible - translation),
                );
            });
        });
    }
}

fn frame(renderer: &mut Renderer, bounds: Rectangle, clip: Rectangle, color: Color) {
    const DASH: f32 = 4.;
    const PERIOD: f32 = 7.;
    const THICKNESS: f32 = 1.;
    if bounds.intersection(&clip).is_none() {
        return;
    }
    renderer.with_layer(clip, |renderer| {
        for horizontal in [true, false] {
            let (start, length, clip_start, clip_length) = if horizontal {
                (bounds.x, bounds.width, clip.x, clip.width)
            } else {
                (bounds.y, bounds.height, clip.y, clip.height)
            };
            let mut position = ((clip_start - start).max(0.) / PERIOD).floor() * PERIOD;
            let end = length.min(clip_start + clip_length - start);
            while position < end {
                let dash_length = DASH.min(length - position);
                for far in [false, true] {
                    let bounds = if horizontal {
                        Rectangle {
                            x: bounds.x + position,
                            y: bounds.y + if far { bounds.height - THICKNESS } else { 0. },
                            width: dash_length,
                            height: THICKNESS,
                        }
                    } else {
                        Rectangle {
                            x: bounds.x + if far { bounds.width - THICKNESS } else { 0. },
                            y: bounds.y + position,
                            width: THICKNESS,
                            height: dash_length,
                        }
                    };
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds,
                            ..Default::default()
                        },
                        color,
                    );
                }
                position += PERIOD;
            }
        }
    });
}
