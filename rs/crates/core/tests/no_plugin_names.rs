use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn core_does_not_name_any_plugin() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("repo root");

    let mut plugin_names = BTreeSet::new();
    for entry in std::fs::read_dir(repo_root.join("rs/plugins"))
        .expect("read rs/plugins")
        .filter_map(Result::ok)
    {
        if entry.path().is_dir() {
            if let Some(name) = entry.file_name().to_str() {
                plugin_names.insert(name.to_string());
            }
        }
    }
    for dir in ["extras", "builtin"] {
        for entry in std::fs::read_dir(repo_root.join(dir))
            .expect("read plugin dir")
            .filter_map(Result::ok)
        {
            let manifest = entry.path().join("plugin.json");
            if manifest.is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    plugin_names.insert(name.to_string());
                }
            }
        }
    }
    assert!(
        plugin_names.len() >= 10,
        "expected >= 10 discovered plugins, found {}",
        plugin_names.len()
    );

    let mut core_files = Vec::new();
    collect_rs_files(&manifest_dir.join("src"), &mut core_files);
    assert!(!core_files.is_empty(), "expected core source files");

    let mut violations = Vec::new();
    for file in core_files {
        // Protocol enum value for launch completion, not the plugin id.
        let text = std::fs::read_to_string(&file)
            .expect("read core source")
            .replace("\"completion\": \"window\"", "")
            .replace("\"completion\":\"window\"", "");
        for plugin in &plugin_names {
            let needle = format!("\"{plugin}\"");
            if text.contains(&needle) {
                violations.push(format!("{}: mentions {needle}", file.display()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "core must not hardcode plugin names:\n{}",
        violations.join("\n")
    );
}
