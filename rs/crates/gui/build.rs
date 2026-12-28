use std::path::PathBuf;
use std::process::Command;

use cxx_qt_build::CxxQtBuilder;

fn run_moc(header: &str, out_name: &str) -> PathBuf {
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let out = out_dir.join(out_name);
    let status = Command::new("moc-qt6")
        .args(["-o"])
        .arg(&out)
        .arg(header)
        .status()
        .or_else(|_| {
            Command::new("/usr/lib64/qt6/libexec/moc")
                .args(["-o"])
                .arg(&out)
                .arg(header)
                .status()
        })
        .or_else(|_| {
            Command::new("moc")
                .args(["-o"])
                .arg(&out)
                .arg(header)
                .status()
        })
        .expect("failed to run moc");
    assert!(status.success(), "moc failed for {header}");
    println!("cargo:rerun-if-changed={header}");
    out
}

fn main() {
    let moc_backend = run_moc("src/gui_backend.h", "moc_gui_backend.cpp");
    println!("cargo:rerun-if-changed=src/gui_backend.cpp");
    println!("cargo:rerun-if-changed=src/gui_backend.h");
    println!("cargo:rerun-if-changed=src/theme_provider.cpp");
    println!("cargo:rerun-if-changed=src/theme_provider.h");
    println!("cargo:rerun-if-changed=src/bridge.rs");

    let mut builder = CxxQtBuilder::new();
    builder = builder
        .qt_module("Quick")
        .qt_module("Qml")
        .qt_module("Concurrent");
    unsafe {
        builder
            .cc_builder(|cc| {
                cc.file("src/gui_backend.cpp");
                cc.file(&moc_backend);
                cc.file("src/theme_provider.cpp");
                cc.include("src");
            })
            .build();
    }
}
