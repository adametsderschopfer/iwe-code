//! Anchor keyboard and pointer actions to the Docker row that owns them.
use super::{Event, iced};
use iced::{Element, Point, widget::Id};
pub(super) fn view<'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, Event>>,
    action: Option<Event>,
    scroll: f32,
) -> Element<'a, Event> {
    crate::ui::focus::control(
        id,
        content,
        action,
        Event::Focus,
        move |event, bounds| match event {
            Event::Menu(id, _) => {
                Event::Menu(id, Point::new(bounds.x, bounds.y + bounds.height - scroll))
            }
            other => other,
        },
    )
}
