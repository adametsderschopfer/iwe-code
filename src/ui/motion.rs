//! Share the current window's animation preferences with its view components.

use std::{cell::Cell, time::Instant};

#[derive(Clone, Copy)]
pub(crate) struct Presentation {
    pub animate: bool,
    pub dialog_closing: Option<Instant>,
}

thread_local! {
    static PRESENTATION: Cell<Option<Presentation>> = const { Cell::new(None) };
}

pub(crate) fn with_presentation<T>(presentation: Presentation, view: impl FnOnce() -> T) -> T {
    struct Restore(Option<Presentation>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRESENTATION.set(self.0);
        }
    }
    let _restore = Restore(PRESENTATION.replace(Some(presentation)));
    view()
}

pub(crate) fn current() -> Option<Presentation> {
    PRESENTATION.get()
}

pub(crate) fn eased(progress: f32) -> f32 {
    let time = progress.clamp(0., 1.);
    time * time * (3. - 2. * time)
}
