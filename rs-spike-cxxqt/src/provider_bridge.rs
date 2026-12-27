#[allow(clippy::missing_safety_doc)]
#[cxx::bridge]
pub mod ffi {
    extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        include!("theme_provider.h");

        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;

        /// # Safety
        ///
        /// `engine` must point to a valid `QQmlApplicationEngine` that outlives the call.
        unsafe fn register_theme_provider(engine: *mut QQmlApplicationEngine);
    }
}
