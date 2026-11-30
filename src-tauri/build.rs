fn main() {
    // Elevation contract: docs/ADR/0002-privilege-model.md — the app's entry
    // point is raw device enumeration, which Windows gates behind
    // administrative privileges; requireAdministrator is the single
    // elevation point (one UAC prompt at launch; no runas, no retry loops
    // anywhere — see the ADR's boundary-discipline section).
    let windows = tauri_build::WindowsAttributes::new()
        .app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run tauri build script");
}
