//! The few VTE calls its Rust bindings do not cover or do not cover safely.

use std::ffi::{CString, OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use gtk::glib;
use gtk::glib::translate::*;
use vte::ffi;
use vte::prelude::*;

use crate::options::Environment;

// Sent by the files in shell/ so the app knows when commands start and end.
pub const RUN: &str = "vte.ext.xorez.run";
pub const OK: &str = "vte.ext.xorez.ok";
pub const FAIL: &str = "vte.ext.xorez.fail";
pub const PROMPT: &str = "vte.ext.xorez.prompt";
pub const STATUS: &str = "vte.ext.xorez.status";
pub const COMMAND: &str = "vte.ext.xorez.command";
/// VTE's own names for the shell's folder and the title a program sets.
pub const FOLDER: &str = "vte.cwd";
pub const TITLE: &str = "xterm.title";

/// The folder the shell last reported, as a URI.
pub fn reported_folder(vte: &vte::Terminal) -> Option<glib::GString> {
    // The property replacing this has no Rust binding.
    #[allow(deprecated)]
    vte.current_directory_uri()
}

/// Tell VTE about the marks. Once, before the first terminal is made.
pub fn install_marks() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for (name, kind) in [
            (RUN, ffi::VTE_PROPERTY_VALUELESS),
            (OK, ffi::VTE_PROPERTY_VALUELESS),
            (FAIL, ffi::VTE_PROPERTY_VALUELESS),
            (PROMPT, ffi::VTE_PROPERTY_VALUELESS),
            (STATUS, ffi::VTE_PROPERTY_UINT),
            (COMMAND, ffi::VTE_PROPERTY_DATA),
        ] {
            // SAFETY: VTE copies the name.
            unsafe {
                ffi::vte_install_termprop(name.to_glib_none().0, kind, ffi::VTE_PROPERTY_FLAG_NONE);
            }
        }
    });
}

type Started = Box<dyn FnOnce(Result<i32, String>)>;

unsafe extern "C" fn started(
    terminal: *mut ffi::VteTerminal,
    pid: glib::ffi::GPid,
    error: *mut glib::ffi::GError,
    data: glib::ffi::gpointer,
) {
    // SAFETY: `data` is the box made in `spawn`, and VTE calls this once.
    let then: Box<Started> = Box::from_raw(data.cast());
    if error.is_null() {
        if terminal.is_null() {
            // The terminal has gone, so VTE will not collect the process.
            glib::child_watch_add_local(glib::Pid(pid), |_, _| {});
        }
        then(Ok(pid));
    } else {
        // VTE keeps the error, so copy it.
        let error: glib::Error = from_glib_none(error);
        then(Err(error.message().to_string()));
    }
}

fn c_string(text: &OsStr) -> Option<CString> {
    CString::new(text.as_bytes()).ok()
}

/// Start a program in the terminal and pass on its process id.
///
/// The bindings' own version always runs a callback in the new process, where
/// freeing memory can hang. This one runs nothing there.
pub fn spawn(
    terminal: &vte::Terminal,
    folder: &Path,
    command: &[OsString],
    environment: &Environment,
    then: impl FnOnce(Result<i32, String>) + 'static,
) {
    let Some(command) = command
        .iter()
        .map(|word| c_string(word))
        .collect::<Option<Vec<_>>>()
    else {
        return then(Err("The command contains a null character".into()));
    };
    let environment: Vec<CString> = environment
        .iter()
        .filter_map(|(name, value)| {
            let mut word = name.clone();
            word.push("=");
            word.push(value);
            c_string(&word)
        })
        .collect();
    let pointers = |words: &[CString]| -> Vec<*mut libc::c_char> {
        let words = words.iter().map(|word| word.as_ptr().cast_mut());
        words.chain([ptr::null_mut()]).collect()
    };
    let folder = c_string(folder.as_os_str());
    let mut arguments = pointers(&command);
    let mut variables = pointers(&environment);
    let then: Box<Started> = Box::new(Box::new(then));
    // SAFETY: VTE copies every string before returning. `started` takes back
    // the box, exactly once.
    unsafe {
        ffi::vte_terminal_spawn_async(
            terminal.to_glib_none().0,
            ffi::VTE_PTY_DEFAULT,
            folder.as_ref().map_or(ptr::null(), |f| f.as_ptr()),
            arguments.as_mut_ptr(),
            variables.as_mut_ptr(),
            glib::ffi::G_SPAWN_SEARCH_PATH_FROM_ENVP,
            None,
            ptr::null_mut(),
            None,
            -1,
            ptr::null_mut(),
            Some(started),
            Box::into_raw(then).cast(),
        );
    }
}

/// Call `opening` when the right-click menu is about to open. VTE sends the
/// same signal without a context when it closes.
pub fn connect_menu_opening(
    terminal: &vte::Terminal,
    opening: impl Fn() + 'static,
) -> glib::SignalHandlerId {
    use gtk::glib::prelude::*;
    terminal.connect_local("setup-context-menu", false, move |values| {
        // SAFETY: the second value holds a pointer and is only compared.
        let context = unsafe {
            values.get(1).map_or(ptr::null_mut(), |v| {
                glib::gobject_ffi::g_value_peek_pointer(v.as_ptr())
            })
        };
        if !context.is_null() {
            opening();
        }
        None
    })
}
