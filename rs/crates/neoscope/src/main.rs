fn main() {
    // P0-T01 skeleton: proves the workspace builds and links. Real
    // daemon/CLI behaviour lands in later phases.
    println!(
        "{} (Rust rewrite) - workspace skeleton, plugin api {}",
        neoscope_core::PROGRAM_NAME,
        neoscope_plugin_sdk::API_VERSION
    );
}
