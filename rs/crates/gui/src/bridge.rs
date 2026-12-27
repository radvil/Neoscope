use std::ffi::c_void;

unsafe extern "C" {
    pub fn register_theme_provider(engine: *mut c_void);
    pub fn create_gui_backend() -> *mut c_void;
    pub fn install_backend(engine: *mut c_void, backend: *mut c_void);
}
