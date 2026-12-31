//! Adds "Open in Slash Terminal" to the right-click menu in Files.
//!
//! Files loads this library by itself. The few functions used from it are
//! declared here, because it has no Rust bindings.

use std::ffi::{c_char, c_int, c_void, CStr, OsStr};
use std::mem;
use std::process::{Command, Stdio};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use gio::prelude::*;
use glib::ffi::{gpointer, GList, GType};
use glib::gobject_ffi::{self, GObject, GObjectClass, GTypeInterface, GTypeModule};
use glib::translate::from_glib_full;

const PROGRAM: &str = "slash-terminal";

/// `NautilusMenuProviderInterface`
#[repr(C)]
struct MenuProvider {
    parent: GTypeInterface,
    file_items: unsafe extern "C" fn(*mut GObject, *mut GList) -> *mut GList,
    background_items: unsafe extern "C" fn(*mut GObject, *mut GObject) -> *mut GList,
}

extern "C" {
    fn nautilus_menu_provider_get_type() -> GType;
    fn nautilus_menu_item_new(
        name: *const c_char,
        label: *const c_char,
        tip: *const c_char,
        icon: *const c_char,
    ) -> *mut GObject;
    fn nautilus_file_info_is_directory(file: *mut GObject) -> c_int;
    fn nautilus_file_info_get_location(file: *mut GObject) -> *mut gio::ffi::GFile;
}

fn installed() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|folder| folder.join(PROGRAM).is_file())
}

fn open(folder: &OsStr) {
    let mut option = std::ffi::OsString::from("--working-directory=");
    option.push(folder);
    let child = Command::new(PROGRAM)
        .arg(option)
        .stdin(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        // Collect it when it ends, without holding up Files.
        std::thread::spawn(move || child.wait());
    }
}

/// The menu entry for a folder, or an empty list for one that is not on this
/// computer.
///
/// # Safety
/// `folder` must be a `NautilusFileInfo`.
unsafe fn entry_for(folder: *mut GObject) -> *mut GList {
    let place: gio::File = from_glib_full(nautilus_file_info_get_location(folder));
    let Some(path) = place.path().filter(|_| installed()) else {
        return ptr::null_mut();
    };
    let item = nautilus_menu_item_new(
        c"SlashTerminal::open".as_ptr(),
        c"Open in Slash Terminal".as_ptr(),
        c"".as_ptr(),
        ptr::null(),
    );
    let borrowed: glib::translate::Borrowed<glib::Object> = glib::translate::from_glib_borrow(item);
    borrowed.connect_local("activate", false, move |_| {
        open(path.as_os_str());
        None
    });
    glib::ffi::g_list_append(ptr::null_mut(), item.cast())
}

unsafe extern "C" fn file_items(_this: *mut GObject, files: *mut GList) -> *mut GList {
    // One folder is selected, and nothing else.
    if files.is_null() || !(*files).next.is_null() {
        return ptr::null_mut();
    }
    let file: *mut GObject = (*files).data.cast();
    if nautilus_file_info_is_directory(file) == 0 {
        return ptr::null_mut();
    }
    entry_for(file)
}

unsafe extern "C" fn background_items(_this: *mut GObject, folder: *mut GObject) -> *mut GList {
    if folder.is_null() {
        return ptr::null_mut();
    }
    entry_for(folder)
}

unsafe extern "C" fn fill_in(provider: gpointer, _data: gpointer) {
    let provider: *mut MenuProvider = provider.cast();
    (*provider).file_items = file_items;
    (*provider).background_items = background_items;
}

static TYPE: AtomicUsize = AtomicUsize::new(0);

/// Files calls this once, right after loading the library.
///
/// # Safety
/// `module` must be a live `GTypeModule`.
#[no_mangle]
pub unsafe extern "C" fn nautilus_module_initialize(module: *mut GTypeModule) {
    let about = gobject_ffi::GTypeInfo {
        class_size: mem::size_of::<GObjectClass>() as u16,
        base_init: None,
        base_finalize: None,
        class_init: None,
        class_finalize: None,
        class_data: ptr::null(),
        instance_size: mem::size_of::<GObject>() as u16,
        n_preallocs: 0,
        instance_init: None,
        value_table: ptr::null(),
    };
    let name: &CStr = c"SlashTerminalMenu";
    let kind = gobject_ffi::g_type_module_register_type(
        module,
        gobject_ffi::G_TYPE_OBJECT,
        name.as_ptr(),
        &about,
        0,
    );
    let interface = gobject_ffi::GInterfaceInfo {
        interface_init: Some(fill_in),
        interface_finalize: None,
        interface_data: ptr::null_mut::<c_void>(),
    };
    let provider = nautilus_menu_provider_get_type();
    gobject_ffi::g_type_module_add_interface(module, kind, provider, &interface);
    TYPE.store(kind, Ordering::Relaxed);
}

#[no_mangle]
pub extern "C" fn nautilus_module_shutdown() {}

/// # Safety
/// Both pointers must be valid.
#[no_mangle]
pub unsafe extern "C" fn nautilus_module_list_types(types: *mut *const GType, count: *mut c_int) {
    // An atomic number is stored like a plain one.
    *types = TYPE.as_ptr().cast_const();
    *count = 1;
}
