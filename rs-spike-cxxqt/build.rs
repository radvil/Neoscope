use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    let builder = CxxQtBuilder::new_qml_module(
        QmlModule::new("com.example.neoscope_spike")
            .qml_files(["qml/Main.qml", "qml/PluginPanel.qml"]),
    )
    .files(["src/cxxqt_object.rs", "src/provider_bridge.rs"])
    .qt_module("Quick");

    // Compile the hand-written C++ theme image provider alongside the
    // generated QObject code.
    unsafe {
        builder
            .cc_builder(|cc| {
                cc.file("src/theme_provider.cpp");
            })
            .build();
    }
}
