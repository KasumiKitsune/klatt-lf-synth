// Zero custom Rust business logic: standard Tauri v2 plugin shell only.
// All synthesis, DSL/MIDI parsing, audio scheduling, and code generation
// execute in the TypeScript/React frontend via klatt-lf-synth WebAssembly.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .run(tauri::generate_context!())
        .expect("error while running Shiroko Vox");
}
