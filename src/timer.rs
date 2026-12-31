//! A single pending timer that can be replaced or cancelled safely.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;

#[derive(Default, Clone)]
pub struct Timer(Rc<RefCell<Option<glib::SourceId>>>);

impl Timer {
    pub fn is_waiting(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// Run `then` once after the delay. A timer already waiting is replaced.
    pub fn start(&self, milliseconds: u64, then: impl FnOnce() + 'static) {
        self.cancel();
        let slot = self.0.clone();
        let delay = Duration::from_millis(milliseconds);
        let source = glib::timeout_add_local_once(delay, move || {
            // It has fired, so it must not be removed later.
            slot.borrow_mut().take();
            then();
        });
        self.0.borrow_mut().replace(source);
    }

    /// Like `start`, but keep one that is already waiting.
    pub fn start_unless_waiting(&self, milliseconds: u64, then: impl FnOnce() + 'static) {
        if !self.is_waiting() {
            self.start(milliseconds, then);
        }
    }

    pub fn cancel(&self) {
        if let Some(source) = self.0.borrow_mut().take() {
            source.remove();
        }
    }
}
