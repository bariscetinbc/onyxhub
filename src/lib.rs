pub mod android_bridge;
pub mod app;
pub mod desktop_services;
pub mod emoji;
pub mod live;
pub mod model;
pub mod search;
pub mod teams;
pub mod theme;
pub mod ui;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    // winit's Android event loop can only be created once per process; OnyxMainActivity
    // uses OnyxRelaunchActivity to restart in a fresh process if reopened after onDestroy.
    // Never reset ANDROID_UI_STARTED back to false or winit will panic on recreation.
    static ANDROID_UI_STARTED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if ANDROID_UI_STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    if let Some(dir) = android_app.internal_data_path() {
        model::set_android_data_dir(dir);
    }
    static PANIC_HOOK_SET: std::sync::Once = std::sync::Once::new();
    PANIC_HOOK_SET.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let log_path = model::app_data_dir().join("android_crash.log");
            let msg = format!("{}\n", info);
            let _ = model::write_private_file(&log_path, msg.as_bytes());
            prev(info);
        }));
    });
    android_bridge::init(android_app.clone());
    android_bridge::set_activity_waker(android_app.create_waker());
    let options = eframe::NativeOptions {
        android_app: Some(android_app),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "OnyxHub",
        options,
        Box::new(|cc| {
            android_bridge::register_egui_ctx(cc.egui_ctx.clone());
            android_bridge::install_android_system_fonts(&cc.egui_ctx);
            Ok(Box::new(app::ObsidianApp::new(None)))
        }),
    );
    live::mark_ui_detached();
    emoji::clear_texture_cache();
}
