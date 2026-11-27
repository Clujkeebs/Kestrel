//! Tauri v2 host. This file only *wires* IPC commands and events to
//! `kestrel-core`; it holds no business logic of its own.
//!
//! IPC contract (Sprint 0):
//!   - `kestrel_boot_info` (UI -> Rust) -> `BootInfo`
//!
//! Streaming rule for later sprints: never buffer an LLM response in an
//! `invoke` return value — emit chunks with `app.emit("kestrel:token", ..)`.

use kestrel_core::BootInfo;

#[tauri::command]
fn kestrel_boot_info() -> BootInfo {
    kestrel_core::boot_info()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    kestrel_core::system::mark_boot();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![kestrel_boot_info])
        .run(tauri::generate_context!())
        .expect("failed to launch Kestrel OS shell");
}
