// DiskWizard desktop entry point. The UI (ui/) speaks to this shell via the
// typed command surface in lib.rs; every command maps to the real engine —
// there is no mocked data anywhere in this shell.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    diskwizard_lib::run();
}
