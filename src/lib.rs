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
    static ANDROID_UI_STARTED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if ANDROID_UI_STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    if let Some(dir) = android_app.internal_data_path() {
        model::set_android_data_dir(dir);
    }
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
    ANDROID_UI_STARTED.store(false, std::sync::atomic::Ordering::Release);
}
