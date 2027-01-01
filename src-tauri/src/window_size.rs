//! The window's size. Until the user picks one, the window fits the strips and
//! buses (the frontend measures them, `fit`). A size the user dragged, or
//! maximizing, is kept in `app.toml` and used again; `reset` goes back to the fit.
//!
//! GTK does not say who resized a window. So sizes we ask for are taken as they
//! turn out once the window has been quiet for `QUIET`, and a later change to
//! another size was made by the user. Sizes while maximized or tiled belong to
//! the desktop and are not remembered.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk::WindowState;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::Emitter;

const QUIET: Duration = Duration::from_millis(400);
/// Smallest size by hand.
const MIN: Size = (760, 480);
/// The fit is never narrower than the width in `tauri.conf.json`.
const FIT_MIN_WIDTH: i32 = 1136;

type Size = (i32, i32);

/// What `app.toml` keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// Chosen by the user; none: fit the strips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    #[serde(default)]
    pub maximized: bool,
}

/// What the frontend shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Shown {
    maximized: bool,
    /// The window follows the strips and buses.
    fitted: bool,
}

#[derive(Debug, Default)]
struct Sizer {
    saved: Saved,
    fit: Option<Size>,
    /// Size the window had when it last came to rest.
    rest: Option<Size>,
    /// The next size to come to rest is our doing.
    ours: bool,
    /// Asked a second time already.
    insisted: bool,
    /// On its way to the screen: not being maximized yet means nothing.
    appearing: bool,
}

impl Sizer {
    /// The size to ask for while the window floats.
    fn wanted(&mut self) -> Option<Size> {
        self.ours = true;
        self.saved.size.or(self.fit)
    }

    /// The window has stopped changing, neither maximized nor tiled. Returns
    /// whether to ask once more: on Wayland GTK takes its shadow off a size set
    /// before the compositor's first answer.
    fn at_rest(&mut self, size: Size) -> bool {
        self.appearing = false;
        if self.ours && !self.insisted && self.saved.size.or(self.fit).is_some_and(|w| w != size) {
            self.insisted = true;
            return true;
        }
        let ours = std::mem::take(&mut self.ours);
        if self.rest.replace(size) != Some(size) && !ours {
            self.saved.size = Some(size);
        }
        false
    }

    fn maximized(&mut self, on: bool) {
        if on || !self.appearing {
            self.appearing = false;
            self.saved.maximized = on;
        }
    }
}

struct Keeper {
    window: gtk::ApplicationWindow,
    app: tauri::AppHandle,
    sizer: RefCell<Sizer>,
    /// Counts changes, so that only the last one's timer acts.
    change: Cell<u64>,
    pending: Cell<bool>,
    shown: Cell<Shown>,
}

thread_local! {
    static KEEPER: RefCell<Option<Rc<Keeper>>> = const { RefCell::new(None) };
}

/// Maximized, tiled or fullscreen: the desktop decides the size.
fn placed(state: WindowState) -> bool {
    state.intersects(WindowState::MAXIMIZED | WindowState::TILED | WindowState::FULLSCREEN)
}

impl Keeper {
    fn state(&self) -> WindowState {
        self.window.window().map_or(WindowState::empty(), |w| w.state())
    }

    fn floats(&self) -> bool {
        self.window.is_mapped() && !placed(self.state())
    }

    fn apply(self: &Rc<Self>) {
        self.sizer.borrow_mut().insisted = false;
        self.ask();
    }

    fn ask(self: &Rc<Self>) {
        if !self.floats() {
            return;
        }
        let wanted = self.sizer.borrow_mut().wanted();
        if let Some((w, h)) = wanted {
            self.window.resize(w, h);
        }
        self.changed();
    }

    fn changed(self: &Rc<Self>) {
        let change = self.change.get() + 1;
        self.change.set(change);
        self.pending.set(true);
        let me = self.clone();
        gtk::glib::timeout_add_local_once(QUIET, move || {
            if me.change.get() == change {
                me.settle();
            }
        });
    }

    fn settle(self: &Rc<Self>) {
        if self.pending.take() && self.floats() {
            let again = self.sizer.borrow_mut().at_rest(self.window.size());
            if again {
                self.ask();
            }
        }
        self.publish();
    }

    fn publish(&self) {
        let saved = self.sizer.borrow().saved;
        if crate::settings::get().window != saved {
            if let Err(e) = crate::settings::update(|s| s.window = saved) {
                tracing::warn!("window size not saved: {e}");
            }
        }
        let shown = Shown {
            maximized: self.state().contains(WindowState::MAXIMIZED),
            fitted: saved == Saved::default(),
        };
        if self.shown.replace(shown) != shown {
            let _ = self.app.emit("window_state", shown);
        }
    }

    fn appeared(self: &Rc<Self>) {
        self.sizer.borrow_mut().appearing = true;
        self.apply();
        if self.sizer.borrow().saved.maximized {
            self.window.maximize();
        }
    }
}

/// Take charge of the window's size. Like everything here, on the GTK main thread.
pub fn watch(window: gtk::ApplicationWindow, app: tauri::AppHandle) {
    let keeper = Rc::new(Keeper {
        sizer: RefCell::new(Sizer { saved: crate::settings::get().window, ..Default::default() }),
        window: window.clone(),
        app,
        change: Cell::new(0),
        pending: Cell::new(false),
        shown: Cell::default(),
    });
    KEEPER.set(Some(keeper.clone()));

    let k = keeper.clone();
    window.connect_map(move |_| k.appeared());
    let k = keeper.clone();
    let last = Cell::new((0, 0));
    window.connect_size_allocate(move |w, _| {
        if last.replace(w.size()) != w.size() {
            k.changed();
        }
    });
    let k = keeper.clone();
    window.connect_window_state_event(move |w, e| {
        let (changed, now) = (e.changed_mask(), e.new_window_state());
        // Hiding the window clears its state; that is not the user's doing.
        if w.is_mapped() && !now.contains(WindowState::WITHDRAWN) && placed(changed) {
            if changed.contains(WindowState::MAXIMIZED) {
                k.sizer.borrow_mut().maximized(now.contains(WindowState::MAXIMIZED));
            }
            if placed(now) {
                k.changed();
            } else {
                k.apply();
            }
            k.publish();
        }
        gtk::glib::Propagation::Proceed
    });
    if window.is_mapped() {
        keeper.appeared();
    }
}

fn with(f: impl FnOnce(&Rc<Keeper>)) {
    let keeper = KEEPER.with_borrow(|k| k.clone());
    if let Some(k) = keeper {
        f(&k);
    }
}

/// The strips and buses need this much room now.
pub fn fit(width: i32, height: i32) {
    with(|k| {
        k.settle();
        k.sizer.borrow_mut().fit = Some((width.max(FIT_MIN_WIDTH), height));
        let min = gtk::gdk::Geometry::new(
            MIN.0, MIN.1, 0, 0, 0, 0, 0, 0, 0.0, 0.0,
            gtk::gdk::Gravity::NorthWest,
        );
        k.window.set_geometry_hints(None::<&gtk::Widget>, Some(&min), gtk::gdk::WindowHints::MIN_SIZE);
        if k.sizer.borrow().saved.size.is_none() {
            k.apply();
        }
    });
}

/// Forget the user's size and follow the strips again.
pub fn reset() {
    with(|k| {
        k.sizer.borrow_mut().saved = Saved::default();
        if k.state().contains(WindowState::MAXIMIZED) {
            // Leaving that state applies the size. Only then: a compositor answers
            // with the size it knows, which would undo a resize.
            k.window.unmaximize();
        } else {
            k.apply();
        }
        k.publish();
    });
}

/// Before quitting: a size changed just now counts too.
pub fn flush() {
    with(|k| k.settle());
}

pub fn shown() -> Shown {
    let mut shown = Shown::default();
    with(|k| shown = k.shown.get());
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIT: Size = (1136, 800);

    fn fitted() -> Sizer {
        let mut s = Sizer { fit: Some(FIT), ..Default::default() };
        assert_eq!(s.wanted(), Some(FIT));
        s.at_rest(FIT);
        s
    }

    #[test]
    fn follows_the_strips_until_the_user_resizes() {
        let mut s = fitted();
        s.fit = Some((1272, 800));
        assert_eq!(s.wanted(), Some((1272, 800)));
        s.at_rest((1272, 800));
        assert_eq!(s.saved, Saved::default());

        s.at_rest((1000, 700));
        assert_eq!(s.saved.size, Some((1000, 700)));
        s.fit = Some(FIT);
        assert_eq!(s.wanted(), Some((1000, 700)));
    }

    #[test]
    fn a_desktop_that_gives_another_size_is_not_the_user() {
        let mut s = Sizer { fit: Some((3000, 800)), ..Default::default() };
        s.wanted();
        assert!(s.at_rest((1920, 800)));
        s.wanted();
        assert!(!s.at_rest((1920, 800)));
        assert!(!s.at_rest((1920, 800)));
        assert_eq!(s.saved.size, None);
    }

    #[test]
    fn maximizing_keeps_the_size_below_it() {
        let mut s = fitted();
        s.maximized(true);
        assert_eq!(s.saved, Saved { size: None, maximized: true });
        s.maximized(false);
        assert_eq!(s.wanted(), Some(FIT));
        assert_eq!(s.saved, Saved::default());
    }

    #[test]
    fn appearing_does_not_lose_the_maximized_state() {
        let mut s = Sizer {
            saved: Saved { size: None, maximized: true },
            appearing: true,
            ..Default::default()
        };
        s.maximized(false);
        assert!(s.saved.maximized);
        s.maximized(true);
        s.maximized(false);
        assert!(!s.saved.maximized);
    }

    #[test]
    fn saved_as_toml_and_absent_in_older_files() {
        let saved = Saved { size: Some((900, 600)), maximized: true };
        let s = crate::settings::Settings { window: saved, ..Default::default() };
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(toml::from_str::<crate::settings::Settings>(&text).unwrap().window, saved);
        assert_eq!(toml::from_str::<crate::settings::Settings>("").unwrap().window, Saved::default());
    }
}
