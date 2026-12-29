use std::ffi::c_void;

unsafe extern "C" {
    pub fn register_theme_provider(engine: *mut c_void);
    pub fn create_gui_backend() -> *mut c_void;
    pub fn install_backend(engine: *mut c_void, backend: *mut c_void);
    /// Single-instance guard (QLockFile): true for the first process.
    pub fn try_single_instance_lock() -> bool;
    /// Suppress the unconditional startup show when a daemon command
    /// (toggle/open/hide argv) already drove visibility.
    pub fn set_startup_show(show: bool);
}
