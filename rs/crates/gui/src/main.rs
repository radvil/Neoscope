mod bridge;
mod ipc_bridge;

use std::ffi::c_void;
use std::path::PathBuf;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn resolve_qml_path() -> PathBuf {
    if let Ok(dir) = std::env::var("NEO_SCOPE_UI_DIR") {
        let p = PathBuf::from(dir).join("Main.qml");
        if p.exists() {
            return p;
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let candidate = cwd.join("assets/ui/Main.qml");
    if candidate.exists() {
        return candidate;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let p = parent.join("../../../../assets/ui/Main.qml");
            if p.exists() {
                return p;
            }
        }
    }
    if let Ok(dir) = std::env::var("NEO_SCOPE_DIR") {
        let p = PathBuf::from(dir).join("ui/Main.qml");
        if p.exists() {
            return p;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let xdg = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".local/share"));
        let p = xdg.join("neoscope/ui/Main.qml");
        if p.exists() {
            return p;
        }
    }
    let system = PathBuf::from("/usr/share/neoscope/ui/Main.qml");
    if system.exists() {
        return system;
    }
    candidate
}

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();

    if let Some(engine_mut) = engine.as_mut() {
        let engine_ptr = engine_mut.as_ref().get_ref() as *const QQmlApplicationEngine
            as *mut QQmlApplicationEngine as *mut c_void;
        unsafe {
            let backend = bridge::create_gui_backend();
            bridge::install_backend(engine_ptr, backend);
            bridge::register_theme_provider(engine_ptr);
        }

        let qml_path = resolve_qml_path();
        eprintln!("neoscope-gui: loading {}", qml_path.display());
        let url = QUrl::from_local_file(&QString::from(qml_path.to_string_lossy().as_ref()));
        engine_mut.load(&url);
    }

    if let Some(app_mut) = app.as_mut() {
        app_mut.exec();
    }
}
