//! The contents of one tab: up to four terminals side by side or stacked.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::store::{Layout, MAX_PANES};
use crate::terminal::{Event, Session};
use crate::window::Window;

const RESIZE_STEP: i32 = 40;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Split {
        /// In reading order.
        pub panes: RefCell<Vec<Session>>,
        pub focused: RefCell<Option<Session>>,
        pub custom_title: RefCell<String>,
        /// How a command ended while the tab was out of view.
        pub finished: Cell<Option<bool>>,
        pub enlarged: Cell<bool>,
        pub broadcast: Cell<bool>,
        pub forwarding: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Split {
        const NAME: &'static str = "SlashSplit";
        type Type = super::Split;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for Split {}
    impl WidgetImpl for Split {}
    impl BoxImpl for Split {}
}

glib::wrapper! {
    pub struct Split(ObjectSubclass<imp::Split>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Split {
    pub fn new(session: &Session, title: &str) -> Self {
        let split: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        split.imp().custom_title.replace(title.to_string());
        split.imp().focused.replace(Some(session.clone()));
        split.adopt(session, 0);
        split.append(session);
        split
    }

    pub fn panes(&self) -> Vec<Session> {
        self.imp().panes.borrow().clone()
    }

    pub fn is_divided(&self) -> bool {
        self.imp().panes.borrow().len() > 1
    }

    pub fn focused(&self) -> Session {
        let focused = self.imp().focused.borrow().clone();
        focused.expect("a tab always has a terminal")
    }

    pub fn focused_index(&self) -> usize {
        self.position(&self.focused()).unwrap_or(0)
    }

    fn position(&self, session: &Session) -> Option<usize> {
        self.imp().panes.borrow().iter().position(|p| p == session)
    }

    pub fn custom_title(&self) -> String {
        self.imp().custom_title.borrow().clone()
    }

    pub fn set_custom_title(&self, title: &str) {
        self.imp().custom_title.replace(title.trim().to_string());
    }

    pub fn finished(&self) -> Option<bool> {
        self.imp().finished.get()
    }

    pub fn set_finished(&self, ok: Option<bool>) {
        self.imp().finished.set(ok);
    }

    fn adopt(&self, session: &Session, index: usize) {
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = split)]
            self,
            #[weak]
            session,
            move |_| split.focus_entered(&session)
        ));
        session.add_controller(focus.clone());
        session.imp().focus.replace(Some(focus));
        self.imp().panes.borrow_mut().insert(index, session.clone());
    }

    /// Something happened in one of the terminals.
    pub fn on_event(&self, session: &Session, event: Event) {
        match &event {
            Event::Typed(text) => return self.typed(session, text),
            Event::PasteRequest(_) => self.focus_pane(session),
            _ => {}
        }
        if let Some(window) = self.root().and_downcast::<Window>() {
            window.on_terminal_event(self, session, event);
        }
    }

    fn changed(&self) {
        self.on_event(&self.focused(), Event::Changed);
    }

    /// With broadcasting on, what is typed in one pane goes to all.
    fn typed(&self, session: &Session, text: &str) {
        let imp = self.imp();
        if !imp.broadcast.get() || imp.forwarding.get() || *session != self.focused() {
            return;
        }
        imp.forwarding.set(true);
        for pane in self.panes().iter().filter(|pane| *pane != session) {
            pane.type_text(text);
        }
        imp.forwarding.set(false);
    }

    fn focus_entered(&self, session: &Session) {
        if *session != self.focused() && self.position(session).is_some() {
            self.imp().focused.replace(Some(session.clone()));
            self.mark();
            self.changed();
        }
    }

    fn mark(&self) {
        let many = self.is_divided();
        let focused = self.focused();
        for pane in self.panes() {
            pane.set_is_split(many);
            for (name, wanted) in [
                ("active-pane", many && pane == focused),
                ("broadcast-pane", many && self.is_broadcasting()),
            ] {
                if wanted {
                    pane.add_css_class(name);
                } else {
                    pane.remove_css_class(name);
                }
            }
        }
    }

    // The layout is a tree of gtk::Paned with terminals at the ends.

    /// The divider a widget is in, or None if it fills the tab.
    fn divider_of(&self, widget: &gtk::Widget) -> Option<gtk::Paned> {
        let mut parent = widget.parent();
        while let Some(above) = parent {
            if &above == self.upcast_ref::<gtk::Widget>() {
                return None;
            }
            match above.downcast::<gtk::Paned>() {
                Ok(paned) => return Some(paned),
                Err(other) => parent = other.parent(),
            }
        }
        None
    }

    /// Put `new` where `old` is in the tree.
    fn replace(&self, old: &gtk::Widget, new: &gtk::Widget) {
        match self.divider_of(old) {
            None => {
                self.remove(old);
                self.append(new);
            }
            Some(paned) if paned.start_child().as_ref() == Some(old) => {
                paned.set_start_child(Some(new));
            }
            Some(paned) => paned.set_end_child(Some(new)),
        }
    }

    /// GTK complains if a focused terminal is moved inside a Paned.
    fn release_focus(&self) {
        if let Some(root) = self.root() {
            root.set_focus(gtk::Widget::NONE);
        }
    }

    /// Split the focused terminal. False when the tab is full.
    pub fn add(&self, session: &Session, vertical: bool) -> bool {
        if self.imp().panes.borrow().len() >= MAX_PANES {
            return false;
        }
        self.restore();
        let current = self.focused();
        let (orientation, size) = if vertical {
            (gtk::Orientation::Vertical, current.height())
        } else {
            (gtk::Orientation::Horizontal, current.width())
        };
        let paned = gtk::Paned::builder()
            .orientation(orientation)
            .hexpand(true)
            .vexpand(true)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .build();
        self.release_focus();
        self.replace(current.upcast_ref(), paned.upcast_ref());
        paned.set_start_child(Some(&current));
        paned.set_end_child(Some(session));
        self.adopt(session, self.focused_index() + 1);
        if size > 0 {
            paned.set_position(size / 2);
        }
        self.focus_pane(session);
        true
    }

    /// Close one terminal and give its room to its neighbour.
    pub fn close_pane(&self, session: &Session) {
        let Some(index) = self.position(session).filter(|_| self.is_divided()) else {
            return;
        };
        self.restore();
        self.release_focus();
        session.close();
        if let Some(focus) = session.imp().focus.take() {
            session.remove_controller(&focus);
        }
        self.imp().panes.borrow_mut().remove(index);
        if let Some(paned) = self.divider_of(session.upcast_ref()) {
            let (start, end) = (paned.start_child(), paned.end_child());
            paned.set_start_child(gtk::Widget::NONE);
            paned.set_end_child(gtk::Widget::NONE);
            let session: &gtk::Widget = session.upcast_ref();
            let sibling = if start.as_ref() == Some(session) {
                end
            } else {
                start
            };
            if let Some(sibling) = sibling {
                self.replace(paned.upcast_ref(), &sibling);
            }
        }
        if !self.is_divided() {
            self.imp().broadcast.set(false);
        }
        let next = self.imp().panes.borrow()[index.saturating_sub(1)].clone();
        self.focus_pane(&next);
    }

    /// Exchange the focused terminal with the next one.
    pub fn swap(&self) -> bool {
        if !self.is_divided() {
            return false;
        }
        self.restore();
        let panes = self.panes();
        let i = self.focused_index();
        let j = (i + 1) % panes.len();
        let (first, second) = (&panes[i], &panes[j]);
        self.release_focus();
        let (here, there) = (gtk::Box::default(), gtk::Box::default());
        self.replace(first.upcast_ref(), here.upcast_ref());
        self.replace(second.upcast_ref(), there.upcast_ref());
        self.replace(here.upcast_ref(), second.upcast_ref());
        self.replace(there.upcast_ref(), first.upcast_ref());
        self.imp().panes.borrow_mut().swap(i, j);
        self.focus_pane(first);
        true
    }

    /// Move the nearest divider that runs across the given direction.
    pub fn resize(&self, orientation: gtk::Orientation, steps: i32) -> bool {
        let mut widget: gtk::Widget = self.focused().upcast();
        while let Some(paned) = self.divider_of(&widget) {
            if paned.orientation() == orientation {
                paned.set_position(paned.position() + steps * RESIZE_STEP);
                return true;
            }
            widget = paned.upcast();
        }
        false
    }

    // Enlarging one pane for a moment

    fn dividers(&self) -> Vec<gtk::Paned> {
        let mut found = Vec::new();
        let mut waiting: Vec<gtk::Widget> = self.first_child().into_iter().collect();
        while let Some(widget) = waiting.pop() {
            if let Ok(paned) = widget.downcast::<gtk::Paned>() {
                waiting.extend(paned.start_child());
                waiting.extend(paned.end_child());
                found.push(paned);
            }
        }
        found
    }

    pub fn is_enlarged(&self) -> bool {
        self.imp().enlarged.get()
    }

    /// Enlarge the focused pane, or bring the others back.
    pub fn toggle_enlarged(&self) -> bool {
        let focused = self.focused();
        if self.is_enlarged() {
            self.restore();
        } else if self.is_divided() {
            self.imp().enlarged.set(true);
            for paned in self.dividers() {
                let children = [paned.start_child(), paned.end_child()];
                for child in children.into_iter().flatten() {
                    let holds = &child == focused.upcast_ref::<gtk::Widget>()
                        || focused.is_ancestor(&child);
                    child.set_visible(holds);
                }
            }
        }
        focused.vte().grab_focus();
        self.is_enlarged()
    }

    fn restore(&self) {
        if !self.imp().enlarged.replace(false) {
            return;
        }
        for paned in self.dividers() {
            let children = [paned.start_child(), paned.end_child()];
            for child in children.into_iter().flatten() {
                child.set_visible(true);
            }
        }
    }

    pub fn is_broadcasting(&self) -> bool {
        self.imp().broadcast.get()
    }

    pub fn set_broadcasting(&self, value: bool) {
        self.imp().broadcast.set(value && self.is_divided());
        self.mark();
    }

    /// The tree as plain data, for saving.
    pub fn layout(&self) -> Layout {
        fn read(widget: Option<gtk::Widget>) -> Layout {
            match widget.map(|widget| widget.downcast::<gtk::Paned>()) {
                Some(Ok(paned)) => Layout::split(
                    paned.orientation() == gtk::Orientation::Vertical,
                    read(paned.start_child()),
                    read(paned.end_child()),
                ),
                Some(Err(widget)) => {
                    let session = widget.downcast::<Session>();
                    Layout::Pane(session.map_or_else(|_| "/".into(), |s| s.folder()))
                }
                None => Layout::Pane("/".into()),
            }
        }
        read(self.first_child())
    }

    pub fn focus_pane(&self, session: &Session) {
        if self.is_enlarged() && *session != self.focused() {
            self.restore();
        }
        self.imp().focused.replace(Some(session.clone()));
        self.mark();
        session.vte().grab_focus();
        self.changed();
    }

    pub fn label(&self) -> String {
        let title = self.custom_title();
        if title.is_empty() {
            self.focused().automatic_label()
        } else {
            title
        }
    }

    pub fn has_jobs(&self) -> bool {
        self.panes().iter().any(Session::has_jobs)
    }

    pub fn running_command(&self) -> Option<String> {
        self.panes().iter().find_map(Session::running_command)
    }

    pub fn is_closed(&self) -> bool {
        self.panes().iter().all(Session::is_closed)
    }

    pub fn close(&self) {
        for pane in self.panes() {
            pane.close();
        }
    }
}
