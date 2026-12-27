pub mod cxxqt_object;
pub mod provider_bridge;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();

    if let Some(engine_mut) = engine.as_mut() {
        // Register the image://theme provider before loading any QML.
        let engine_ptr = engine_mut.as_ref().get_ref() as *const QQmlApplicationEngine
            as *mut QQmlApplicationEngine;
        unsafe {
            provider_bridge::ffi::register_theme_provider(
                engine_ptr as *mut provider_bridge::ffi::QQmlApplicationEngine,
            );
        }
        engine_mut.load(&QUrl::from(
            "qrc:/qt/qml/com/example/neoscope_spike/qml/Main.qml",
        ));
    }

    if let Some(app_mut) = app.as_mut() {
        app_mut.exec();
    }
}
