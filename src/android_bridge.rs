//! Android platform bridge: soft keyboard IME, safe display insets, native JNI clipboard,
//! direct app/URL launcher, partial pairing wake lock, and in-app embedded Android WebView.
//!
//! On non-Android platforms every function compiles to a lightweight no-op so desktop code
//! can call this module uniformly without scattered `#[cfg]` blocks.

#[derive(Clone, Debug)]
pub enum AndroidWebNav {
    Back,
    Forward,
    Reload,
    LoadUrl(String),
    Close,
}

#[derive(Clone, Debug)]
pub enum AndroidNotifAction {
    Reply {
        account_id: u64,
        chat_id: u64,
        chat_jid: String,
        text: String,
        already_sent_headless: bool,
    },
    MarkRead {
        account_id: u64,
        chat_id: u64,
        chat_jid: String,
        already_sent_headless: bool,
    },
}

#[derive(Clone, Debug)]
pub struct IncomingShare {
    pub text: String,
    pub file_path: Option<String>,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct NativeComposerSpec {
    pub chat_id: u64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hint: String,
    pub font_size_px: f32,
    pub text_argb: i32,
    pub hint_argb: i32,
    pub accent_argb: i32,
    pub enter_to_send: bool,
    pub draft_text: String,
    pub push_text: bool,
    pub expected_edit_seq: u64,
    pub focus_request_gen: u32,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct NativeComposerEvent {
    pub chat_id: u64,
    pub edit_seq: u64,
    pub text: String,
    pub height_px: i32,
}

pub fn color32_to_argb(c: egui::Color32) -> i32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    (((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)) as i32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AndroidDisplayMetrics {
    pub density: f32,
    pub font_scale: f32,
    pub window_w_px: f32,
    pub window_h_px: f32,
    pub surface_w_px: f32,
    pub surface_h_px: f32,
}

pub fn compute_android_target_ppp(m: AndroidDisplayMetrics, user_zoom: f32) -> f32 {
    let short_surface = m.surface_w_px.min(m.surface_h_px);
    let mut density = if m.density.is_finite() && (0.75..=6.0).contains(&m.density) {
        m.density
    } else if short_surface > 64.0 {
        (short_surface / 400.0).clamp(1.0, 5.0)
    } else {
        1.0
    };
    if short_surface >= 1000.0 && density <= 1.25 {
        density = (short_surface / 400.0).clamp(2.0, 4.0);
    }
    let surface_ratio = if m.window_w_px > 64.0 && m.surface_w_px > 64.0 {
        (m.surface_w_px / m.window_w_px).clamp(0.4, 2.5)
    } else {
        1.0
    };
    let mut base_ppp = density * surface_ratio;
    if short_surface >= 1000.0 {
        base_ppp = base_ppp.min(short_surface / 360.0);
    }
    let font_mul = if m.font_scale.is_finite() && m.font_scale > 0.25 {
        m.font_scale.clamp(0.85, 1.30)
    } else {
        1.0
    };
    (base_ppp * font_mul * user_zoom.clamp(0.50, 2.00)).clamp(0.75, 8.0)
}

pub fn compute_android_window_scales(m: AndroidDisplayMetrics) -> (f32, f32) {
    let sx = if m.window_w_px > 64.0 && m.surface_w_px > 64.0 {
        (m.window_w_px / m.surface_w_px).clamp(0.4, 2.5)
    } else {
        1.0
    };
    let sy = if m.window_h_px > 64.0 && m.surface_h_px > 64.0 {
        (m.window_h_px / m.surface_h_px).clamp(0.4, 2.5)
    } else {
        sx
    };
    (sx, sy)
}

pub fn map_egui_rect_to_android_px(
    rect: egui::Rect,
    ppp: f32,
    m: AndroidDisplayMetrics,
) -> (i32, i32, i32, i32) {
    let (sx, sy) = compute_android_window_scales(m);
    let px_x = ppp.max(0.5) * sx;
    let px_y = ppp.max(0.5) * sy;
    (
        (rect.min.x * px_x).round().max(0.0) as i32,
        (rect.min.y * px_y).round().max(0.0) as i32,
        (rect.width() * px_x).round().max(1.0) as i32,
        (rect.height() * px_y).round().max(1.0) as i32,
    )
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Debug, PartialEq)]
enum DecodedImeAction {
    Egui(egui::Event),
    SetSelection { start: usize, end: usize },
}

#[cfg(any(target_os = "android", test))]
fn decode_ime_event(kind: i32, arg1: i32, arg2: i32, text: String) -> Option<DecodedImeAction> {
    const KIND_PREEDIT: i32 = 1;
    const KIND_COMMIT: i32 = 2;
    const KIND_DELETE_SURROUNDING: i32 = 3;
    const KIND_KEY: i32 = 4;
    const KIND_SELECTION: i32 = 5;
    const KIND_ACTION: i32 = 6;

    const ACTION_SELECT_ALL: i32 = 1;
    const ACTION_COPY: i32 = 2;
    const ACTION_CUT: i32 = 3;
    const ACTION_PASTE: i32 = 4;

    const MOD_SHIFT: i32 = 1;
    const MOD_CTRL: i32 = 2;
    const MOD_ALT: i32 = 4;

    match kind {
        KIND_PREEDIT => Some(DecodedImeAction::Egui(egui::Event::Ime(
            egui::ImeEvent::Preedit {
                text,
                active_range_chars: None,
            },
        ))),
        KIND_COMMIT => Some(DecodedImeAction::Egui(egui::Event::Ime(
            egui::ImeEvent::Commit(text),
        ))),
        KIND_DELETE_SURROUNDING => {
            if arg1 > 0 || arg2 > 0 {
                Some(DecodedImeAction::Egui(egui::Event::Ime(
                    egui::ImeEvent::DeleteSurrounding {
                        before_chars: arg1.max(0) as usize,
                        after_chars: arg2.max(0) as usize,
                    },
                )))
            } else {
                None
            }
        }
        KIND_KEY => {
            let key = match arg1 {
                1 => egui::Key::Backspace,
                2 => egui::Key::Delete,
                3 => egui::Key::Enter,
                4 => egui::Key::Tab,
                5 => egui::Key::ArrowLeft,
                6 => egui::Key::ArrowRight,
                7 => egui::Key::ArrowUp,
                8 => egui::Key::ArrowDown,
                9 => egui::Key::Home,
                10 => egui::Key::End,
                _ => return None,
            };
            let shift = (arg2 & MOD_SHIFT) != 0;
            let ctrl = (arg2 & MOD_CTRL) != 0;
            let alt = (arg2 & MOD_ALT) != 0;
            let modifiers = egui::Modifiers {
                alt,
                ctrl,
                shift,
                mac_cmd: false,
                command: ctrl,
            };
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }))
        }
        KIND_SELECTION => Some(DecodedImeAction::SetSelection {
            start: arg1.max(0) as usize,
            end: arg2.max(0) as usize,
        }),
        KIND_ACTION => match arg1 {
            ACTION_SELECT_ALL => Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            })),
            ACTION_COPY => Some(DecodedImeAction::Egui(egui::Event::Copy)),
            ACTION_CUT => Some(DecodedImeAction::Egui(egui::Event::Cut)),
            ACTION_PASTE => {
                (!text.is_empty()).then_some(DecodedImeAction::Egui(egui::Event::Paste(text)))
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(any(target_os = "android", test))]
fn parse_rgba_blob(bytes: &[u8]) -> Option<egui::ColorImage> {
    if bytes.len() < 8 {
        return None;
    }
    let w = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let h = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let expected = 8usize.checked_add(w.checked_mul(h)?.checked_mul(4)?)?;
    if bytes.len() != expected {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w, h],
        &bytes[8..],
    ))
}

#[cfg(target_os = "android")]
mod imp {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, RwLock};
    use std::time::{Duration, Instant};

    use jni::objects::{Global, JByteArray, JClass, JObject, JObjectArray, JString, JValue};
    use jni::{EnvUnowned, JavaVM, NativeMethod, jni_sig, jni_str};
    use winit::platform::android::activity::AndroidApp;

    use super::{
        AndroidDisplayMetrics, AndroidNotifAction, AndroidWebNav, DecodedImeAction, IncomingShare,
        NativeComposerEvent, NativeComposerSpec, compute_android_target_ppp,
        compute_android_window_scales, decode_ime_event, map_egui_rect_to_android_px,
        parse_rgba_blob,
    };

    static ANDROID_APP: OnceLock<RwLock<Option<AndroidApp>>> = OnceLock::new();
    static EGUI_CTX: OnceLock<RwLock<Option<egui::Context>>> = OnceLock::new();
    static KEYBOARD_SHOWN: AtomicBool = AtomicBool::new(false);
    static IME_TEXT_SYNCED: AtomicBool = AtomicBool::new(false);
    static WEBVIEW_VISIBLE: AtomicBool = AtomicBool::new(false);
    static NATIVE_COMPOSER_VISIBLE: AtomicBool = AtomicBool::new(false);
    static NATIVE_COMPOSER_WIN_FOCUSED: AtomicBool = AtomicBool::new(false);
    static NATIVE_COMPOSER_REGISTERED: AtomicBool = AtomicBool::new(false);
    static NATIVE_COMPOSER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static NATIVE_COMPOSER_LAST_STATE: OnceLock<
        Mutex<Option<(u64, i32, i32, i32, i32, u64, u32, i32, i32, i32, bool, u32)>>,
    > = OnceLock::new();
    static NATIVE_COMPOSER_INCOMING: OnceLock<Mutex<Option<NativeComposerEvent>>> = OnceLock::new();
    static NATIVE_COMPOSER_SEND_CHAT: AtomicU64 = AtomicU64::new(0);
    static BIOMETRIC_AVAIL_CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
    static IME_VIEW: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static EMOJI_RENDERER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static WEBVIEW_HOST_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static IME_QUEUE: OnceLock<Mutex<Vec<DecodedImeAction>>> = OnceLock::new();
    static IME_PRE_SELECTION: OnceLock<Mutex<Option<(usize, usize)>>> = OnceLock::new();
    static IME_POST_SELECTION: OnceLock<Mutex<Option<(usize, usize)>>> = OnceLock::new();
    static IME_NATIVE_REGISTERED: AtomicBool = AtomicBool::new(false);
    static IME_VIEW_READY: AtomicBool = AtomicBool::new(false);
    static LAST_FOCUSED_ID: AtomicU64 = AtomicU64::new(0);
    static INSETS_TYPE_MASK: AtomicI32 = AtomicI32::new(0);
    static INSETS_CACHE: OnceLock<Mutex<(Instant, f32, (f32, f32))>> = OnceLock::new();
    static INSETS_FAST_UNTIL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    static DISPLAY_METRICS_CACHE: OnceLock<Mutex<(Instant, (i32, i32), AndroidDisplayMetrics)>> =
        OnceLock::new();
    static APP_VM_PTR: AtomicPtr<jni::sys::JavaVM> = AtomicPtr::new(std::ptr::null_mut());
    static APP_CONTEXT: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static BG_SERVICE_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static BIOMETRIC_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static SHARE_HELPER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static FILE_PROVIDER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static NOTIF_ACTION_QUEUE: OnceLock<Mutex<Vec<AndroidNotifAction>>> = OnceLock::new();
    static BIOMETRIC_UNLOCKED: AtomicBool = AtomicBool::new(false);
    static LAST_SHARE_POLL_MS: AtomicU64 = AtomicU64::new(0);
    static PAIRING_WAKELOCK: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static WEBVIEW_ACTIVE: OnceLock<Mutex<std::collections::HashSet<u64>>> = OnceLock::new();
    static WEBVIEW_LAST_STATE: OnceLock<Mutex<Option<(u64, u64, i32, i32, i32, i32)>>> =
        OnceLock::new();
    static ANDROID_MEDIA_PLAYER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static ANDROID_MEDIA_RECORDER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static ACTIVITY_DESTROYING: AtomicBool = AtomicBool::new(false);
    static DESTROY_WAKER: OnceLock<Mutex<Option<winit::platform::android::activity::AndroidAppWaker>>> =
        OnceLock::new();
    static SOUND_HELPER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static FILE_PICKER_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<Option<PathBuf>>>>> =
        OnceLock::new();
    static MAIN_ACTIVITY_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static BATTERY_OPT_CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
    static NOTIF_PERM_CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
    static BG_RUNNING_CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();

    fn invalidate_bg_status_caches() {
        let expired = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        for slot in [&BATTERY_OPT_CACHE, &NOTIF_PERM_CACHE, &BG_RUNNING_CACHE] {
            if let Some(m) = slot.get() {
                if let Ok(mut guard) = m.lock() {
                    guard.0 = expired;
                }
            }
        }
    }

    fn ensure_app_context_and_bg_class(env: &mut jni::Env<'_>) {
        if cached_app_context(env).is_some() && cached_bg_class(env).is_some() {
            return;
        }
        if let Some(app) = get_android_app() {
            let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
            if !act_ptr.is_null() {
                let act = unsafe { JObject::from_raw(env, act_ptr) };
                cache_app_context_and_bg_class(env, &act, None);
                std::mem::forget(act);
            }
        }
    }

    pub fn set_activity_waker(waker: winit::platform::android::activity::AndroidAppWaker) {
        *DESTROY_WAKER
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(waker);
    }

    pub fn is_activity_destroying() -> bool {
        ACTIVITY_DESTROYING.load(Ordering::Acquire)
    }

    pub(crate) fn mark_activity_destroying() {
        ACTIVITY_DESTROYING.store(true, Ordering::Release);
        if let Some(slot) = ANDROID_APP.get() {
            *slot.write().unwrap_or_else(|e| e.into_inner()) = None;
        }
        if let Some(slot) = DESTROY_WAKER.get() {
            if let Some(w) = slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                w.wake();
            }
        }
    }

    pub(crate) fn push_back_navigation() -> bool {
        let Some(ctx) = get_egui_ctx() else {
            return false;
        };
        ime_queue()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::BrowserBack,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }));
        ctx.request_repaint();
        true
    }

    fn call_sound_helper(incoming: bool) {
        let Some(vm) = get_java_vm() else {
            return;
        };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let _ = (|| -> jni::errors::Result<()> {
                ensure_app_context_and_bg_class(env);
                let Some(ctx) = cached_app_context(env) else {
                    return Ok(());
                };
                let Some(cls) = load_app_class(
                    env,
                    &ctx,
                    &SOUND_HELPER_CLS,
                    "org.obsidianchat.app.OnyxSoundHelper",
                )?
                else {
                    return Ok(());
                };
                let method = if incoming {
                    jni_str!("playIncomingSound")
                } else {
                    jni_str!("playSendSound")
                };
                env.call_static_method(
                    &cls,
                    method,
                    jni_sig!("(Landroid/content/Context;)V"),
                    &[JValue::Object(&ctx)],
                )?;
                Ok(())
            })();
            clear_if_exception(env);
            Ok(())
        });
    }

    pub fn android_play_send_sound() {
        call_sound_helper(false);
    }

    pub fn android_play_incoming_sound() {
        call_sound_helper(true);
    }

    fn get_android_app() -> Option<AndroidApp> {
        if is_activity_destroying() {
            return None;
        }
        ANDROID_APP
            .get_or_init(|| RwLock::new(None))
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn get_egui_ctx() -> Option<egui::Context> {
        EGUI_CTX
            .get_or_init(|| RwLock::new(None))
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn init(app: AndroidApp) {
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if !vm_ptr.is_null() {
            APP_VM_PTR.store(vm_ptr, Ordering::Release);
        }
        *ANDROID_APP
            .get_or_init(|| RwLock::new(None))
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(app.clone());
        ACTIVITY_DESTROYING.store(false, Ordering::Release);

        // Reset Activity-bound UI/IME state cleanly when NativeActivity is recreated
        // while OnyxBackgroundService kept the process alive.
        *ime_view_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
        IME_VIEW_READY.store(false, Ordering::Release);
        KEYBOARD_SHOWN.store(false, Ordering::Release);
        IME_TEXT_SYNCED.store(false, Ordering::Release);
        LAST_FOCUSED_ID.store(0, Ordering::Release);
        WEBVIEW_VISIBLE.store(false, Ordering::Release);
        NATIVE_COMPOSER_VISIBLE.store(false, Ordering::Release);
        NATIVE_COMPOSER_WIN_FOCUSED.store(false, Ordering::Release);
        *native_composer_last_state()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *native_composer_incoming()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        NATIVE_COMPOSER_SEND_CHAT.store(0, Ordering::Release);
        *webview_last_state()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(cache) = INSETS_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.0 = Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now);
            }
        }
        if let Some(cache) = DISPLAY_METRICS_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.0 = Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now);
            }
        }
        invalidate_bg_status_caches();
        configure_system_bars(&app);
    }

    fn get_java_vm() -> Option<JavaVM> {
        let mut ptr = APP_VM_PTR.load(Ordering::Acquire);
        if ptr.is_null() {
            if let Some(app) = get_android_app() {
                ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
                if !ptr.is_null() {
                    APP_VM_PTR.store(ptr, Ordering::Release);
                }
            }
        }
        if ptr.is_null() {
            None
        } else {
            Some(unsafe { JavaVM::from_raw(ptr) })
        }
    }

    pub(crate) fn cache_app_context_and_bg_class(
        env: &mut jni::Env<'_>,
        ctx_obj: &JObject<'_>,
        known_bg_cls: Option<&JClass<'_>>,
    ) {
        if let Ok(vm) = env.get_java_vm() {
            let ptr = vm.get_raw();
            if !ptr.is_null() {
                APP_VM_PTR.store(ptr, Ordering::Release);
            }
        }
        let ctx_slot = APP_CONTEXT.get_or_init(|| Mutex::new(None));
        let need_ctx = ctx_slot.lock().unwrap_or_else(|e| e.into_inner()).is_none();
        if need_ctx {
            if let Ok(app_ctx_val) = env.call_method(
                ctx_obj,
                jni_str!("getApplicationContext"),
                jni_sig!("()Landroid/content/Context;"),
                &[],
            ) {
                if let Ok(app_ctx) = app_ctx_val.l() {
                    if !app_ctx.is_null() {
                        if let Ok(global) = env.new_global_ref(&app_ctx) {
                            *ctx_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(global);
                        }
                    }
                }
            }
            clear_if_exception(env);
        }
        if let Some(cls) = known_bg_cls {
            let cls_slot = BG_SERVICE_CLS.get_or_init(|| Mutex::new(None));
            let need_cls = cls_slot.lock().unwrap_or_else(|e| e.into_inner()).is_none();
            if need_cls {
                if let Ok(global) = env.new_global_ref(cls) {
                    *cls_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(global);
                }
            }
        } else {
            let _ = load_app_class(
                env,
                ctx_obj,
                &BG_SERVICE_CLS,
                "org.obsidianchat.app.OnyxBackgroundService",
            );
            clear_if_exception(env);
        }
    }

    pub fn register_egui_ctx(ctx: egui::Context) {
        *EGUI_CTX
            .get_or_init(|| RwLock::new(None))
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(ctx);
    }

    pub fn install_android_system_fonts(ctx: &egui::Context) {
        // Load & validate Android system fonts on a background thread so cold start
        // never blocks android_main / NativeActivity before Frame 1 (prevents startup ANR).
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("onyxhub-android-fonts".to_owned())
            .spawn(move || {
                const MAX_FONT_BYTES: u64 = 4 * 1024 * 1024;
                const FALLBACK_FONTS: &[(&str, &str)] = &[
                    ("android_roboto", "/system/fonts/Roboto-Regular.ttf"),
                    ("android_roboto_medium", "/system/fonts/Roboto-Medium.ttf"),
                    (
                        "android_arabic",
                        "/system/fonts/NotoNaskhArabic-Regular.ttf",
                    ),
                    ("android_hebrew", "/system/fonts/NotoSansHebrew-Regular.ttf"),
                    (
                        "android_devanagari",
                        "/system/fonts/NotoSansDevanagari-Regular.ttf",
                    ),
                    ("android_thai", "/system/fonts/NotoSansThai-Regular.ttf"),
                    (
                        "android_georgian",
                        "/system/fonts/NotoSansGeorgian-Regular.ttf",
                    ),
                    (
                        "android_armenian",
                        "/system/fonts/NotoSansArmenian-Regular.ttf",
                    ),
                    (
                        "android_bengali",
                        "/system/fonts/NotoSansBengali-Regular.ttf",
                    ),
                    ("android_tamil", "/system/fonts/NotoSansTamil-Regular.ttf"),
                ];

                let mut fonts = egui::FontDefinitions::default();
                let mut loaded_any = false;
                for (name, path) in FALLBACK_FONTS {
                    let Ok(meta) = std::fs::metadata(path) else {
                        continue;
                    };
                    if meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
                        continue;
                    }
                    let Ok(bytes) = std::fs::read(path) else {
                        continue;
                    };
                    if ttf_parser::Face::parse(&bytes, 0).is_err() {
                        continue;
                    }
                    fonts.font_data.insert(
                        (*name).to_owned(),
                        Arc::new(egui::FontData::from_owned(bytes)),
                    );
                    if *name == "android_roboto" {
                        fonts
                            .families
                            .entry(egui::FontFamily::Proportional)
                            .or_default()
                            .insert(0, (*name).to_owned());
                        fonts
                            .families
                            .entry(egui::FontFamily::Monospace)
                            .or_default()
                            .push((*name).to_owned());
                    } else {
                        fonts
                            .families
                            .entry(egui::FontFamily::Proportional)
                            .or_default()
                            .push((*name).to_owned());
                    }
                    loaded_any = true;
                }
                if loaded_any {
                    ctx.set_fonts(fonts);
                    ctx.request_repaint();
                }
            });
    }

    fn ime_view_slot() -> &'static Mutex<Option<Global<JObject<'static>>>> {
        IME_VIEW.get_or_init(|| Mutex::new(None))
    }

    fn ime_queue() -> &'static Mutex<Vec<DecodedImeAction>> {
        IME_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn ime_pre_selection_slot() -> &'static Mutex<Option<(usize, usize)>> {
        IME_PRE_SELECTION.get_or_init(|| Mutex::new(None))
    }

    fn ime_post_selection_slot() -> &'static Mutex<Option<(usize, usize)>> {
        IME_POST_SELECTION.get_or_init(|| Mutex::new(None))
    }

    extern "system" fn android_ime_on_event<'local>(
        mut unowned_env: EnvUnowned<'local>,
        _class: JClass<'local>,
        kind: jni::sys::jint,
        arg1: jni::sys::jint,
        arg2: jni::sys::jint,
        text: JString<'local>,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text_str = if text.is_null() {
                String::new()
            } else {
                text.try_to_string(env).unwrap_or_default()
            };
            if let Some(ev) = decode_ime_event(kind, arg1, arg2, text_str) {
                ime_queue()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(ev);
                if let Some(ctx) = get_egui_ctx() {
                    ctx.request_repaint();
                }
            }
            Ok(())
        });
        outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    fn ensure_ime_view(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        if ime_view_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
        {
            return true;
        }
        let res = (|| -> jni::errors::Result<bool> {
            let loader = env
                .call_method(
                    activity,
                    jni_str!("getClassLoader"),
                    jni_sig!("()Ljava/lang/ClassLoader;"),
                    &[],
                )?
                .l()?;
            if loader.is_null() {
                return Ok(false);
            }
            let cls_name = env.new_string("org.obsidianchat.app.OnyxImeView")?;
            let cls_obj = env
                .call_method(
                    &loader,
                    jni_str!("loadClass"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                    &[JValue::Object(&cls_name)],
                )?
                .l()?;
            if cls_obj.is_null() {
                return Ok(false);
            }
            let ime_cls = env.cast_local::<JClass>(cls_obj)?;

            if !IME_NATIVE_REGISTERED.load(Ordering::Acquire) {
                let methods = [
                    unsafe {
                        NativeMethod::from_raw_parts(
                            jni_str!("nativeOnImeEvent"),
                            jni_str!("(IIILjava/lang/String;)V"),
                            android_ime_on_event as *mut std::ffi::c_void,
                        )
                    },
                    unsafe {
                        NativeMethod::from_raw_parts(
                            jni_str!("nativeOnInsetsChanged"),
                            jni_str!("(Z)V"),
                            super::Java_org_obsidianchat_app_OnyxImeView_nativeOnInsetsChanged
                                as *mut std::ffi::c_void,
                        )
                    },
                ];
                unsafe {
                    env.register_native_methods(&ime_cls, &methods)?;
                }
                IME_NATIVE_REGISTERED.store(true, Ordering::Release);
            }

            let ime_view = env.new_object(
                &ime_cls,
                jni_sig!("(Landroid/content/Context;)V"),
                &[JValue::Object(activity)],
            )?;
            if ime_view.is_null() {
                return Ok(false);
            }

            let window = env
                .call_method(
                    activity,
                    jni_str!("getWindow"),
                    jni_sig!("()Landroid/view/Window;"),
                    &[],
                )?
                .l()?;
            let decor = env
                .call_method(
                    &window,
                    jni_str!("getDecorView"),
                    jni_sig!("()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            // android.R.id.content = 0x01020002
            let content = env
                .call_method(
                    &decor,
                    jni_str!("findViewById"),
                    jni_sig!("(I)Landroid/view/View;"),
                    &[JValue::Int(0x0102_0002)],
                )?
                .l()?;
            if content.is_null() {
                return Ok(false);
            }

            let lp = env.new_object(
                jni_str!("android/widget/FrameLayout$LayoutParams"),
                jni_sig!("(II)V"),
                &[JValue::Int(1), JValue::Int(1)],
            )?;
            let _ = env.set_field(&lp, jni_str!("gravity"), jni_sig!("I"), JValue::Int(0x33));
            clear_if_exception(env);
            env.call_method(
                &content,
                jni_str!("addView"),
                jni_sig!("(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V"),
                &[JValue::Object(&ime_view), JValue::Object(&lp)],
            )?;
            let _ = env.call_static_method(
                &ime_cls,
                jni_str!("installInsetsWatcher"),
                jni_sig!("(Landroid/view/View;)V"),
                &[JValue::Object(&decor)],
            );
            clear_if_exception(env);

            let global_view = env.new_global_ref(&ime_view)?;
            *ime_view_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(global_view);
            IME_VIEW_READY.store(true, Ordering::Release);
            Ok(true)
        })();
        match res {
            Ok(ok) => ok,
            Err(_) => {
                clear_if_exception(env);
                false
            }
        }
    }

    pub(crate) fn clear_ime_view_focus_on_env(env: &mut jni::Env<'_>) {
        if let Some(view) = ime_view_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = env.call_method(
                view.as_ref(),
                jni_str!("clearFocusOnly"),
                jni_sig!("()V"),
                &[],
            );
            clear_if_exception(env);
        }
    }

    fn configure_system_bars(app: &AndroidApp) {
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            let act_ptr = app_clone.activity_as_ptr() as jni::sys::jobject;
            if vm_ptr.is_null() || act_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let activity = unsafe { JObject::from_raw(env, act_ptr) };
                cache_app_context_and_bg_class(env, &activity, None);
                let res = (|| -> jni::errors::Result<()> {
                    let window = env
                        .call_method(
                            &activity,
                            jni_str!("getWindow"),
                            jni_sig!("()Landroid/view/Window;"),
                            &[],
                        )?
                        .l()?;
                    if window.is_null() {
                        return Ok(());
                    }
                    // FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS = 0x80000000
                    let _ = env.call_method(
                        &window,
                        jni_str!("addFlags"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0x8000_0000_u32 as i32)],
                    );
                    clear_if_exception(env);
                    // Clear FLAG_TRANSLUCENT_STATUS | FLAG_TRANSLUCENT_NAVIGATION | FLAG_FULLSCREEN
                    let _ = env.call_method(
                        &window,
                        jni_str!("clearFlags"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(
                            (0x0400_0000 | 0x0800_0000 | 0x0000_0400) as i32,
                        )],
                    );
                    clear_if_exception(env);
                    let _ = env.call_method(
                        &window,
                        jni_str!("setStatusBarColor"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0)],
                    );
                    clear_if_exception(env);
                    let _ = env.call_method(
                        &window,
                        jni_str!("setNavigationBarColor"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0)],
                    );
                    clear_if_exception(env);
                    if AndroidApp::sdk_version() >= 30 {
                        let _ = env.call_method(
                            &window,
                            jni_str!("setDecorFitsSystemWindows"),
                            jni_sig!("(Z)V"),
                            &[JValue::Bool(false)],
                        );
                        clear_if_exception(env);
                        if let Ok(ctrl_val) = env.call_method(
                            &window,
                            jni_str!("getInsetsController"),
                            jni_sig!("()Landroid/view/WindowInsetsController;"),
                            &[],
                        ) {
                            if let Ok(ctrl) = ctrl_val.l() {
                                if !ctrl.is_null() {
                                    // Clear LIGHT_STATUS_BARS (0x08) & LIGHT_NAVIGATION_BARS (0x10)
                                    let _ = env.call_method(
                                        &ctrl,
                                        jni_str!("setSystemBarsAppearance"),
                                        jni_sig!("(II)V"),
                                        &[JValue::Int(0), JValue::Int(0x08 | 0x10)],
                                    );
                                    clear_if_exception(env);
                                }
                            }
                        }
                        clear_if_exception(env);
                    } else if let Ok(decor_val) = env.call_method(
                        &window,
                        jni_str!("getDecorView"),
                        jni_sig!("()Landroid/view/View;"),
                        &[],
                    ) {
                        if let Ok(decor) = decor_val.l() {
                            if !decor.is_null() {
                                // SYSTEM_UI_FLAG_LAYOUT_STABLE | LAYOUT_HIDE_NAVIGATION | LAYOUT_FULLSCREEN
                                let _ = env.call_method(
                                    &decor,
                                    jni_str!("setSystemUiVisibility"),
                                    jni_sig!("(I)V"),
                                    &[JValue::Int(0x0100 | 0x0200 | 0x0400)],
                                );
                                clear_if_exception(env);
                            }
                        }
                    }
                    Ok(())
                })();
                clear_if_exception(env);
                std::mem::forget(activity);
                res
            });
        }));
    }

    fn acquire_pairing_wake_lock() {
        let Some(app) = get_android_app() else {
            return;
        };
        let slot = PAIRING_WAKELOCK.get_or_init(|| Mutex::new(None));
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                if guard.is_none() {
                    let svc = env.new_string("power")?;
                    let pm = env
                        .call_method(
                            &activity,
                            jni_str!("getSystemService"),
                            jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                            &[JValue::Object(&svc)],
                        )?
                        .l()?;
                    if !pm.is_null() {
                        let tag = env.new_string("ObsidianChat:Pairing")?;
                        // PARTIAL_WAKE_LOCK = 1
                        let wl = env
                            .call_method(
                                &pm,
                                jni_str!("newWakeLock"),
                                jni_sig!("(ILjava/lang/String;)Landroid/os/PowerManager$WakeLock;"),
                                &[JValue::Int(1), JValue::Object(&tag)],
                            )?
                            .l()?;
                        if !wl.is_null() {
                            *guard = env.new_global_ref(&wl).ok();
                        }
                    }
                }
                if let Some(wl) = guard.as_ref() {
                    let held = env
                        .call_method(wl.as_ref(), jni_str!("isHeld"), jni_sig!("()Z"), &[])?
                        .z()
                        .unwrap_or(false);
                    if !held {
                        // Auto-timeout after 3 minutes so it never stays stuck on crash
                        let _ = env.call_method(
                            wl.as_ref(),
                            jni_str!("acquire"),
                            jni_sig!("(J)V"),
                            &[JValue::Long(180_000)],
                        );
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            res
        });
    }

    fn release_pairing_wake_lock() {
        let Some(app) = get_android_app() else {
            return;
        };
        let Some(slot) = PAIRING_WAKELOCK.get() else {
            return;
        };
        let Ok(mut guard) = slot.lock() else {
            return;
        };
        let Some(wl) = guard.take() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            if env
                .call_method(wl.as_ref(), jni_str!("isHeld"), jni_sig!("()Z"), &[])
                .and_then(|v| v.z())
                .unwrap_or(false)
            {
                let _ = env.call_method(wl.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
            }
            clear_if_exception(env);
            Ok(())
        });
    }

    pub fn sync_soft_keyboard(wants_keyboard: bool) {
        sync_soft_keyboard_focus(wants_keyboard, None);
    }

    pub fn sync_soft_keyboard_focus(wants_keyboard: bool, focused_id: Option<u64>) {
        // When an embedded Android WebView or native composer EditText is visible, let Android's
        // native view manage the IME so tapping fields inside them never gets closed by egui.
        if (WEBVIEW_VISIBLE.load(Ordering::Relaxed)
            || NATIVE_COMPOSER_VISIBLE.load(Ordering::Relaxed))
            && !wants_keyboard
        {
            if KEYBOARD_SHOWN.swap(false, Ordering::Relaxed) {
                LAST_FOCUSED_ID.store(0, Ordering::Relaxed);
                run_on_activity_main_thread(|env, _activity| {
                    clear_ime_view_focus_on_env(env);
                });
            }
            return;
        }

        let was_shown = KEYBOARD_SHOWN.load(Ordering::Relaxed);
        let focus_val = focused_id.unwrap_or(0);
        let prev_focus = LAST_FOCUSED_ID.load(Ordering::Relaxed);

        if wants_keyboard && !was_shown {
            KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
            LAST_FOCUSED_ID.store(focus_val, Ordering::Relaxed);
            bump_insets_refresh_window();
            run_on_activity_main_thread(|env, activity| {
                if ensure_ime_view(env, activity) {
                    if let Some(view) = ime_view_slot()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                    {
                        let _ = env.call_method(
                            view.as_ref(),
                            jni_str!("showKeyboard"),
                            jni_sig!("()V"),
                            &[],
                        );
                        clear_if_exception(env);
                        return;
                    }
                }
                if let Some(app) = get_android_app() {
                    app.show_soft_input(true);
                }
            });
        } else if wants_keyboard && was_shown && focus_val != 0 && focus_val != prev_focus {
            LAST_FOCUSED_ID.store(focus_val, Ordering::Relaxed);
            if !IME_TEXT_SYNCED.swap(false, Ordering::AcqRel) {
                run_on_activity_main_thread(|env, _activity| {
                    if let Some(view) = ime_view_slot()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                    {
                        let _ = env.call_method(
                            view.as_ref(),
                            jni_str!("resetInput"),
                            jni_sig!("()V"),
                            &[],
                        );
                        clear_if_exception(env);
                    }
                });
            }
        } else if !wants_keyboard && was_shown {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
            IME_TEXT_SYNCED.store(false, Ordering::Relaxed);
            LAST_FOCUSED_ID.store(0, Ordering::Relaxed);
            bump_insets_refresh_window();
            ime_queue()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            run_on_activity_main_thread(|env, _activity| {
                if let Some(view) = ime_view_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    let _ = env.call_method(
                        view.as_ref(),
                        jni_str!("hideKeyboard"),
                        jni_sig!("()V"),
                        &[],
                    );
                    clear_if_exception(env);
                    return;
                }
                if let Some(app) = get_android_app() {
                    app.hide_soft_input(false);
                }
            });
        }
        IME_TEXT_SYNCED.store(false, Ordering::Release);
    }

    pub fn sync_ime_text(text: &str, cursor_utf16: usize) {
        sync_ime_selection(text, cursor_utf16, cursor_utf16);
    }

    pub fn sync_ime_selection(text: &str, sel_start_utf16: usize, sel_end_utf16: usize) {
        IME_TEXT_SYNCED.store(true, Ordering::Release);
        let text_owned = text.to_owned();
        let a = sel_start_utf16.min(i32::MAX as usize) as i32;
        let b = sel_end_utf16.min(i32::MAX as usize) as i32;
        run_on_activity_main_thread(move |env, activity| {
            if !ensure_ime_view(env, activity) {
                return;
            }
            let view_local = {
                let guard = ime_view_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .and_then(|v| env.new_local_ref(v.as_ref()).ok())
            };
            let Some(view) = view_local else {
                clear_if_exception(env);
                return;
            };
            if let Ok(j_text) = env.new_string(&text_owned) {
                let _ = env.call_method(
                    &view,
                    jni_str!("setTextFromApp"),
                    jni_sig!("(Ljava/lang/String;II)V"),
                    &[JValue::Object(&j_text), JValue::Int(a), JValue::Int(b)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn ensure_keyboard_visible() {
        if WEBVIEW_VISIBLE.load(Ordering::Relaxed) {
            return;
        }
        KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
        bump_insets_refresh_window();
        run_on_activity_main_thread(|env, activity| {
            if !ensure_ime_view(env, activity) {
                return;
            }
            let view_local = {
                let guard = ime_view_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .and_then(|v| env.new_local_ref(v.as_ref()).ok())
            };
            let Some(view) = view_local else {
                clear_if_exception(env);
                return;
            };
            let _ = env.call_method(
                &view,
                jni_str!("ensureKeyboardVisible"),
                jni_sig!("()V"),
                &[],
            );
            clear_if_exception(env);
        });
    }

    pub fn drain_ime_events(raw_input: &mut egui::RawInput) {
        if IME_VIEW_READY.load(Ordering::Acquire) && KEYBOARD_SHOWN.load(Ordering::Relaxed) {
            raw_input
                .events
                .retain(|ev| !matches!(ev, egui::Event::Text(_)));
        }
        let drained = {
            let mut q = ime_queue().lock().unwrap_or_else(|e| e.into_inner());
            if q.is_empty() {
                return;
            }
            std::mem::take(&mut *q)
        };
        let mut saw_event = false;
        let mut pre_sel: Option<(usize, usize)> = None;
        let mut post_sel: Option<(usize, usize)> = None;
        for action in drained {
            match action {
                DecodedImeAction::Egui(ev) => {
                    raw_input.events.push(ev);
                    saw_event = true;
                }
                DecodedImeAction::SetSelection { start, end } => {
                    if saw_event {
                        post_sel = Some((start, end));
                    } else {
                        pre_sel = Some((start, end));
                    }
                }
            }
        }
        if let Some(s) = pre_sel {
            *ime_pre_selection_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(s);
        }
        if let Some(s) = post_sel {
            *ime_post_selection_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(s);
        }
    }

    pub fn take_ime_pre_selection() -> Option<(usize, usize)> {
        ime_pre_selection_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn take_ime_post_selection() -> Option<(usize, usize)> {
        ime_post_selection_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn read_from_clipboard() -> Option<String> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<String>(1);
        let posted = run_on_activity_main_thread(move |env, activity| {
            let mut out = String::new();
            let _ = (|| -> jni::errors::Result<()> {
                let loader = env
                    .call_method(
                        activity,
                        jni_str!("getClassLoader"),
                        jni_sig!("()Ljava/lang/ClassLoader;"),
                        &[],
                    )?
                    .l()?;
                if !loader.is_null() {
                    let cls_name = env.new_string("org.obsidianchat.app.OnyxImeView")?;
                    let cls_obj = env
                        .call_method(
                            &loader,
                            jni_str!("loadClass"),
                            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                            &[JValue::Object(&cls_name)],
                        )?
                        .l()?;
                    if !cls_obj.is_null() {
                        let cls = env.cast_local::<JClass>(cls_obj)?;
                        let jstr_obj = env
                            .call_static_method(
                                &cls,
                                jni_str!("readClipboardText"),
                                jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"),
                                &[JValue::Object(activity)],
                            )?
                            .l()?;
                        if !jstr_obj.is_null() {
                            let jstr = env.cast_local::<JString>(jstr_obj)?;
                            out = jstr.try_to_string(env).unwrap_or_default();
                        }
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            let _ = tx.send(out);
        });
        if !posted {
            return None;
        }
        rx.recv_timeout(Duration::from_millis(250))
            .ok()
            .filter(|s| !s.is_empty())
    }

    fn native_composer_last_state()
    -> &'static Mutex<Option<(u64, i32, i32, i32, i32, u64, u32, i32, i32, i32, bool, u32)>> {
        NATIVE_COMPOSER_LAST_STATE.get_or_init(|| Mutex::new(None))
    }

    fn native_composer_incoming() -> &'static Mutex<Option<NativeComposerEvent>> {
        NATIVE_COMPOSER_INCOMING.get_or_init(|| Mutex::new(None))
    }

    extern "system" fn android_composer_on_text<'local>(
        mut unowned_env: EnvUnowned<'local>,
        _class: JClass<'local>,
        chat_id: jni::sys::jlong,
        edit_seq: jni::sys::jlong,
        text: JString<'local>,
        height_px: jni::sys::jint,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text_str = if text.is_null() {
                String::new()
            } else {
                text.try_to_string(env).unwrap_or_default()
            };
            *native_composer_incoming()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(NativeComposerEvent {
                chat_id: chat_id.max(0) as u64,
                edit_seq: edit_seq.max(0) as u64,
                text: text_str,
                height_px: height_px.max(0),
            });
            if let Some(ctx) = get_egui_ctx() {
                ctx.request_repaint();
            }
            Ok(())
        });
        outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    extern "system" fn android_composer_on_send<'local>(
        _unowned_env: EnvUnowned<'local>,
        _class: JClass<'local>,
        chat_id: jni::sys::jlong,
    ) {
        NATIVE_COMPOSER_SEND_CHAT.store(chat_id.max(0) as u64, Ordering::Release);
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    extern "system" fn android_composer_on_window_focus<'local>(
        _unowned_env: EnvUnowned<'local>,
        _class: JClass<'local>,
        focused: jni::sys::jboolean,
    ) {
        NATIVE_COMPOSER_WIN_FOCUSED.store(focused, Ordering::Release);
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    fn ensure_native_composer_class<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
    ) -> jni::errors::Result<Option<JClass<'local>>> {
        let Some(cls) = load_app_class(
            env,
            activity,
            &NATIVE_COMPOSER_CLS,
            "org.obsidianchat.app.OnyxNativeComposer",
        )?
        else {
            return Ok(None);
        };
        if !NATIVE_COMPOSER_REGISTERED.load(Ordering::Acquire) {
            let methods = [
                unsafe {
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeOnComposerText"),
                        jni_str!("(JJLjava/lang/String;I)V"),
                        android_composer_on_text as *mut std::ffi::c_void,
                    )
                },
                unsafe {
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeOnComposerSend"),
                        jni_str!("(J)V"),
                        android_composer_on_send as *mut std::ffi::c_void,
                    )
                },
                unsafe {
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeOnComposerWindowFocus"),
                        jni_str!("(Z)V"),
                        android_composer_on_window_focus as *mut std::ffi::c_void,
                    )
                },
            ];
            unsafe {
                env.register_native_methods(&cls, &methods)?;
            }
            NATIVE_COMPOSER_REGISTERED.store(true, Ordering::Release);
        }
        Ok(Some(cls))
    }

    pub fn sync_native_composer(desired: Option<NativeComposerSpec>, hide_keyboard_on_hide: bool) {
        if get_android_app().is_none() {
            return;
        }
        if let Some(spec) = desired {
            let key = (
                spec.chat_id,
                spec.x,
                spec.y,
                spec.w,
                spec.h,
                fnv1a_url_hash(&spec.hint),
                spec.font_size_px.to_bits(),
                spec.text_argb,
                spec.hint_argb,
                spec.accent_argb,
                spec.enter_to_send,
                spec.focus_request_gen,
            );
            {
                let mut last = native_composer_last_state()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !spec.push_text
                    && NATIVE_COMPOSER_VISIBLE.load(Ordering::Relaxed)
                    && *last == Some(key)
                {
                    return;
                }
                *last = Some(key);
            }
            NATIVE_COMPOSER_VISIBLE.store(true, Ordering::Relaxed);
            run_on_activity_main_thread(move |env, activity| {
                let res = (|| -> jni::errors::Result<()> {
                    let Some(cls) = ensure_native_composer_class(env, activity)? else {
                        return Ok(());
                    };
                    clear_ime_view_focus_on_env(env);
                    let j_hint = env.new_string(&spec.hint)?;
                    let j_draft = env.new_string(&spec.draft_text)?;
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("sync"),
                        jni_sig!("(Landroid/app/Activity;JIIIILjava/lang/String;FIIIZZLjava/lang/String;JI)V"),
                        &[
                            JValue::Object(activity),
                            JValue::Long(spec.chat_id as i64),
                            JValue::Int(spec.x),
                            JValue::Int(spec.y),
                            JValue::Int(spec.w),
                            JValue::Int(spec.h),
                            JValue::Object(&j_hint),
                            JValue::Float(spec.font_size_px),
                            JValue::Int(spec.text_argb),
                            JValue::Int(spec.hint_argb),
                            JValue::Int(spec.accent_argb),
                            JValue::Bool(spec.enter_to_send),
                            JValue::Bool(spec.push_text),
                            JValue::Object(&j_draft),
                            JValue::Long(spec.expected_edit_seq as i64),
                            JValue::Int(spec.focus_request_gen as i32),
                        ],
                    )?;
                    Ok(())
                })();
                if res.is_err() {
                    clear_if_exception(env);
                    NATIVE_COMPOSER_VISIBLE.store(false, Ordering::Relaxed);
                    *native_composer_last_state()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = None;
                }
            });
        } else {
            let was_visible = NATIVE_COMPOSER_VISIBLE.swap(false, Ordering::Relaxed);
            let had_state = {
                let mut last = native_composer_last_state()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                last.take().is_some()
            };
            NATIVE_COMPOSER_WIN_FOCUSED.store(false, Ordering::Relaxed);
            if !was_visible && !had_state {
                return;
            }
            run_on_activity_main_thread(move |env, activity| {
                let res = (|| -> jni::errors::Result<()> {
                    let Some(cls) = ensure_native_composer_class(env, activity)? else {
                        return Ok(());
                    };
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("hide"),
                        jni_sig!("(Landroid/app/Activity;Z)V"),
                        &[
                            JValue::Object(activity),
                            JValue::Bool(hide_keyboard_on_hide),
                        ],
                    )?;
                    Ok(())
                })();
                if res.is_err() {
                    clear_if_exception(env);
                    NATIVE_COMPOSER_VISIBLE.store(false, Ordering::Relaxed);
                    *native_composer_last_state()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = None;
                }
            });
        }
    }

    pub fn take_native_composer_event() -> Option<NativeComposerEvent> {
        native_composer_incoming()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn take_native_composer_send() -> Option<u64> {
        let chat_id = NATIVE_COMPOSER_SEND_CHAT.swap(0, Ordering::AcqRel);
        (chat_id > 0).then_some(chat_id)
    }

    pub fn is_native_composer_window_focused() -> bool {
        NATIVE_COMPOSER_WIN_FOCUSED.load(Ordering::Acquire)
    }

    fn query_real_window_insets_px(app: &AndroidApp) -> Option<(f32, f32)> {
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut out: Option<(f32, f32)> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                let window = env
                    .call_method(
                        &activity,
                        jni_str!("getWindow"),
                        jni_sig!("()Landroid/view/Window;"),
                        &[],
                    )?
                    .l()?;
                if window.is_null() {
                    return Ok(());
                }
                let decor = env
                    .call_method(
                        &window,
                        jni_str!("getDecorView"),
                        jni_sig!("()Landroid/view/View;"),
                        &[],
                    )?
                    .l()?;
                if decor.is_null() {
                    return Ok(());
                }
                let root_insets = env
                    .call_method(
                        &decor,
                        jni_str!("getRootWindowInsets"),
                        jni_sig!("()Landroid/view/WindowInsets;"),
                        &[],
                    )?
                    .l()?;
                if root_insets.is_null() {
                    return Ok(());
                }
                if AndroidApp::sdk_version() >= 30 {
                    let mut mask = INSETS_TYPE_MASK.load(Ordering::Relaxed);
                    if mask == 0 {
                        let type_cls =
                            env.find_class(jni_str!("android/view/WindowInsets$Type"))?;
                        let sb = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("statusBars"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let nb = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("navigationBars"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let dc = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("displayCutout"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let ime = env
                            .call_static_method(&type_cls, jni_str!("ime"), jni_sig!("()I"), &[])?
                            .i()?;
                        mask = sb | nb | dc | ime;
                        INSETS_TYPE_MASK.store(mask, Ordering::Relaxed);
                    }
                    let insets = env
                        .call_method(
                            &root_insets,
                            jni_str!("getInsets"),
                            jni_sig!("(I)Landroid/graphics/Insets;"),
                            &[JValue::Int(mask)],
                        )?
                        .l()?;
                    if !insets.is_null() {
                        let top = env
                            .get_field(&insets, jni_str!("top"), jni_sig!("I"))?
                            .i()?;
                        let bottom = env
                            .get_field(&insets, jni_str!("bottom"), jni_sig!("I"))?
                            .i()?;
                        out = Some((top.max(0) as f32, bottom.max(0) as f32));
                    }
                } else {
                    let top = env
                        .call_method(
                            &root_insets,
                            jni_str!("getSystemWindowInsetTop"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    let bottom = env
                        .call_method(
                            &root_insets,
                            jni_str!("getSystemWindowInsetBottom"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    out = Some((top.max(0) as f32, bottom.max(0) as f32));
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            res
        });
        out
    }

    pub(crate) fn on_insets_changed(ime_visible: bool) {
        if !ime_visible {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
        }
        bump_insets_refresh_window();
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    pub fn is_insets_refresh_active() -> bool {
        INSETS_FAST_UNTIL
            .get_or_init(|| Mutex::new(None))
            .lock()
            .ok()
            .and_then(|g| *g)
            .is_some_and(|deadline| Instant::now() < deadline)
    }

    fn bump_insets_refresh_window() {
        if let Ok(mut until) = INSETS_FAST_UNTIL.get_or_init(|| Mutex::new(None)).lock() {
            *until = Some(Instant::now() + Duration::from_millis(1500));
        }
        if let Some(cache) = INSETS_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.0 = Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now);
            }
        }
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    pub(crate) fn invalidate_display_metrics_and_insets() {
        if let Some(cache) = DISPLAY_METRICS_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.0 = Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now);
            }
        }
        bump_insets_refresh_window();
    }

    fn query_android_display_metrics(app: &AndroidApp) -> AndroidDisplayMetrics {
        let (surf_w, surf_h) = app
            .native_window()
            .map(|w| (w.width().max(0) as f32, w.height().max(0) as f32))
            .unwrap_or((0.0, 0.0));
        let mut metrics = AndroidDisplayMetrics {
            density: 0.0,
            font_scale: 1.0,
            window_w_px: surf_w,
            window_h_px: surf_h,
            surface_w_px: surf_w,
            surface_h_px: surf_h,
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return metrics;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                let resources = env
                    .call_method(
                        &activity,
                        jni_str!("getResources"),
                        jni_sig!("()Landroid/content/res/Resources;"),
                        &[],
                    )?
                    .l()?;
                if !resources.is_null() {
                    if let Ok(dm_val) = env.call_method(
                        &resources,
                        jni_str!("getDisplayMetrics"),
                        jni_sig!("()Landroid/util/DisplayMetrics;"),
                        &[],
                    ) {
                        if let Ok(dm) = dm_val.l() {
                            if !dm.is_null() {
                                if let Ok(d) = env
                                    .get_field(&dm, jni_str!("density"), jni_sig!("F"))
                                    .and_then(|v| v.f())
                                {
                                    if d.is_finite() && d > 0.0 {
                                        metrics.density = d;
                                    }
                                }
                                clear_if_exception(env);
                                let dm_w = env
                                    .get_field(&dm, jni_str!("widthPixels"), jni_sig!("I"))
                                    .and_then(|v| v.i())
                                    .unwrap_or(0);
                                clear_if_exception(env);
                                let dm_h = env
                                    .get_field(&dm, jni_str!("heightPixels"), jni_sig!("I"))
                                    .and_then(|v| v.i())
                                    .unwrap_or(0);
                                clear_if_exception(env);
                                if dm_w > 0 && dm_h > 0 {
                                    metrics.window_w_px = dm_w as f32;
                                    metrics.window_h_px = dm_h as f32;
                                }
                            }
                        }
                    }
                    clear_if_exception(env);
                    if let Ok(cfg_val) = env.call_method(
                        &resources,
                        jni_str!("getConfiguration"),
                        jni_sig!("()Landroid/content/res/Configuration;"),
                        &[],
                    ) {
                        if let Ok(cfg) = cfg_val.l() {
                            if !cfg.is_null() {
                                if let Ok(fs) = env
                                    .get_field(&cfg, jni_str!("fontScale"), jni_sig!("F"))
                                    .and_then(|v| v.f())
                                {
                                    if fs.is_finite() && fs > 0.25 {
                                        metrics.font_scale = fs;
                                    }
                                }
                            }
                        }
                    }
                    clear_if_exception(env);
                }
                if let Ok(win_val) = env.call_method(
                    &activity,
                    jni_str!("getWindow"),
                    jni_sig!("()Landroid/view/Window;"),
                    &[],
                ) {
                    if let Ok(window) = win_val.l() {
                        if !window.is_null() {
                            if let Ok(decor_val) = env.call_method(
                                &window,
                                jni_str!("getDecorView"),
                                jni_sig!("()Landroid/view/View;"),
                                &[],
                            ) {
                                if let Ok(decor) = decor_val.l() {
                                    if !decor.is_null() {
                                        let dw = env
                                            .call_method(
                                                &decor,
                                                jni_str!("getWidth"),
                                                jni_sig!("()I"),
                                                &[],
                                            )
                                            .and_then(|v| v.i())
                                            .unwrap_or(0);
                                        clear_if_exception(env);
                                        let dh = env
                                            .call_method(
                                                &decor,
                                                jni_str!("getHeight"),
                                                jni_sig!("()I"),
                                                &[],
                                            )
                                            .and_then(|v| v.i())
                                            .unwrap_or(0);
                                        clear_if_exception(env);
                                        if dw > 0 && dh > 0 {
                                            metrics.window_w_px = dw as f32;
                                            metrics.window_h_px = dh as f32;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            res
        });
        if metrics.surface_w_px <= 0.0 || metrics.surface_h_px <= 0.0 {
            metrics.surface_w_px = metrics.window_w_px;
            metrics.surface_h_px = metrics.window_h_px;
        }
        metrics
    }

    pub fn android_display_metrics() -> Option<AndroidDisplayMetrics> {
        let app = get_android_app()?;
        let surf_key = app
            .native_window()
            .map(|w| (w.width(), w.height()))
            .unwrap_or((0, 0));
        let cache = DISPLAY_METRICS_CACHE.get_or_init(|| {
            Mutex::new((
                Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now),
                (0, 0),
                AndroidDisplayMetrics {
                    density: 0.0,
                    font_scale: 1.0,
                    window_w_px: 0.0,
                    window_h_px: 0.0,
                    surface_w_px: 0.0,
                    surface_h_px: 0.0,
                },
            ))
        });
        let ttl = if is_insets_refresh_active() {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(2)
        };
        if let Ok(guard) = cache.lock() {
            if guard.1 == surf_key && guard.0.elapsed() < ttl && guard.2.surface_w_px > 0.0 {
                return Some(guard.2);
            }
        }
        let queried = query_android_display_metrics(&app);
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), surf_key, queried);
        }
        Some(queried)
    }

    pub fn android_target_pixels_per_point(user_zoom: f32) -> f32 {
        android_display_metrics()
            .map(|m| compute_android_target_ppp(m, user_zoom))
            .unwrap_or_else(|| user_zoom.clamp(0.50, 2.00))
    }

    pub fn android_window_scale_y(ppp: f32) -> f32 {
        let sy = android_display_metrics()
            .map(|m| compute_android_window_scales(m).1)
            .unwrap_or(1.0);
        ppp.max(0.5) * sy
    }

    pub fn egui_rect_to_android_window_px(rect: egui::Rect, ppp: f32) -> (i32, i32, i32, i32) {
        if let Some(m) = android_display_metrics() {
            map_egui_rect_to_android_px(rect, ppp, m)
        } else {
            let p = ppp.max(0.5);
            (
                (rect.min.x * p).round().max(0.0) as i32,
                (rect.min.y * p).round().max(0.0) as i32,
                (rect.width() * p).round().max(1.0) as i32,
                (rect.height() * p).round().max(1.0) as i32,
            )
        }
    }

    /// Returns `(top_dp, bottom_dp)` safe-area padding so the Android status bar,
    /// camera cutout, and 3-button / gesture navigation bar never cover the app UI.
    pub fn safe_insets_dp(pixels_per_point: f32) -> (f32, f32) {
        let ppp = pixels_per_point.max(0.75);
        let sy = android_window_scale_y(ppp);
        let Some(app) = get_android_app() else {
            return (32.0, 48.0);
        };
        let ttl = {
            let fast = is_insets_refresh_active();
            if fast {
                Duration::from_millis(120)
            } else {
                Duration::from_millis(2500)
            }
        };
        let cache = INSETS_CACHE.get_or_init(|| {
            Mutex::new((
                Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now),
                0.0,
                (32.0, 48.0),
            ))
        });
        if let Ok(guard) = cache.lock() {
            if (guard.1 - sy).abs() < 0.01 && guard.0.elapsed() < ttl {
                return guard.2;
            }
        }

        let surf_h_px = app.native_window().map(|w| w.height()).unwrap_or(0);
        let win_h_px = android_display_metrics()
            .map(|m| m.window_h_px)
            .filter(|h| *h > 0.0)
            .unwrap_or(surf_h_px as f32);
        let max_bot_dp = if win_h_px > 0.0 {
            ((win_h_px / sy) * 0.75).clamp(320.0, 900.0)
        } else {
            520.0
        };
        let computed = if let Some((top_px, bot_px)) =
            query_real_window_insets_px(&app).filter(|(t, b)| *t > 0.0 || *b > 0.0)
        {
            (
                (top_px / sy).clamp(12.0, 120.0),
                (bot_px / sy).clamp(16.0, max_bot_dp),
            )
        } else {
            let rect = app.content_rect();
            let top_dp = if rect.top > 0 {
                (rect.top as f32 / ppp).clamp(12.0, 120.0)
            } else {
                32.0
            };
            let bot_dp = if surf_h_px > rect.bottom && rect.bottom > 0 {
                ((surf_h_px - rect.bottom) as f32 / ppp).clamp(16.0, 120.0)
            } else {
                48.0
            };
            (top_dp, bot_dp)
        };

        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), sy, computed);
        }
        computed
    }

    fn clear_if_exception(env: &mut jni::Env<'_>) {
        if env.exception_check() {
            env.exception_clear();
        }
    }

    fn run_on_activity_main_thread(
        f: impl FnOnce(&mut jni::Env<'_>, &JObject<'_>) + Send + 'static,
    ) -> bool {
        if is_activity_destroying() {
            return false;
        }
        let Some(app) = get_android_app() else {
            return false;
        };
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            if is_activity_destroying() {
                return;
            }
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            let act_ptr = app_clone.activity_as_ptr() as jni::sys::jobject;
            if vm_ptr.is_null() || act_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                if is_activity_destroying() {
                    return Ok(());
                }
                let activity = unsafe { JObject::from_raw(env, act_ptr) };
                f(env, &activity);
                clear_if_exception(env);
                std::mem::forget(activity);
                Ok(())
            });
        }));
        true
    }

    fn copy_to_clipboard_on_env(
        env: &mut jni::Env<'_>,
        activity: &JObject<'_>,
        text: &str,
    ) -> bool {
        let res = (|| -> jni::errors::Result<()> {
            let service_name = env.new_string("clipboard")?;
            let clipboard = env
                .call_method(
                    activity,
                    jni_str!("getSystemService"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                    &[JValue::Object(&service_name)],
                )?
                .l()?;
            if clipboard.is_null() {
                return Err(jni::errors::Error::NullPtr("clipboard service"));
            }

            let label = env.new_string("OnyxHub")?;
            let content = env.new_string(text)?;
            let clip_cls = env.find_class(jni_str!("android/content/ClipData"))?;
            let clip = env
                .call_static_method(
                    &clip_cls,
                    jni_str!("newPlainText"),
                    jni_sig!(
                        "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"
                    ),
                    &[JValue::Object(&label), JValue::Object(&content)],
                )?
                .l()?;
            env.call_method(
                &clipboard,
                jni_str!("setPrimaryClip"),
                jni_sig!("(Landroid/content/ClipData;)V"),
                &[JValue::Object(&clip)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
            false
        } else {
            true
        }
    }

    fn try_start_activity(
        env: &mut jni::Env<'_>,
        activity: &JObject<'_>,
        intent: &JObject<'_>,
    ) -> bool {
        let res = (|| -> jni::errors::Result<()> {
            let _ = env.call_method(
                intent,
                jni_str!("addFlags"),
                jni_sig!("(I)Landroid/content/Intent;"),
                &[JValue::Int(0x1000_0000_u32 as i32)],
            )?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(intent)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
            false
        } else {
            true
        }
    }

    fn open_url_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>, url: &str) -> bool {
        let res = (|| -> jni::errors::Result<bool> {
            let uri_cls = env.find_class(jni_str!("android/net/Uri"))?;
            let j_url = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    &uri_cls,
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::Object(&j_url)],
                )?
                .l()?;
            if uri.is_null() {
                return Ok(false);
            }

            let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
            let action_view = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                &intent_cls,
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action_view), JValue::Object(&uri)],
            )?;
            Ok(try_start_activity(env, activity, &intent))
        })();
        match res {
            Ok(started) => started,
            Err(_) => {
                clear_if_exception(env);
                false
            }
        }
    }

    fn open_whatsapp_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        // 1. PackageManager.getLaunchIntentForPackage for WhatsApp and WhatsApp Business
        let pm_res = (|| -> jni::errors::Result<bool> {
            let pm = env
                .call_method(
                    activity,
                    jni_str!("getPackageManager"),
                    jni_sig!("()Landroid/content/pm/PackageManager;"),
                    &[],
                )?
                .l()?;
            if pm.is_null() {
                return Ok(false);
            }
            for pkg in ["com.whatsapp", "com.whatsapp.w4b"] {
                let j_pkg = env.new_string(pkg)?;
                let intent = env
                    .call_method(
                        &pm,
                        jni_str!("getLaunchIntentForPackage"),
                        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                        &[JValue::Object(&j_pkg)],
                    )?
                    .l()?;
                if !intent.is_null() && try_start_activity(env, activity, &intent) {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        match pm_res {
            Ok(true) => return true,
            Err(_) => clear_if_exception(env),
            Ok(false) => {}
        }

        // 2. Explicit MAIN/LAUNCHER Intent with setPackage
        for pkg in ["com.whatsapp", "com.whatsapp.w4b"] {
            let res = (|| -> jni::errors::Result<bool> {
                let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
                let action_main = env.new_string("android.intent.action.MAIN")?;
                let cat_launcher = env.new_string("android.intent.category.LAUNCHER")?;
                let j_pkg = env.new_string(pkg)?;
                let intent = env.new_object(
                    &intent_cls,
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[JValue::Object(&action_main)],
                )?;
                let _ = env.call_method(
                    &intent,
                    jni_str!("addCategory"),
                    jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&cat_launcher)],
                )?;
                let _ = env.call_method(
                    &intent,
                    jni_str!("setPackage"),
                    jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&j_pkg)],
                )?;
                Ok(try_start_activity(env, activity, &intent))
            })();
            match res {
                Ok(true) => return true,
                Err(_) => clear_if_exception(env),
                Ok(false) => {}
            }
        }

        // 3. Deep link scheme (also resolves Dual Messenger / cloned WhatsApp) then wa.me web link
        open_url_on_env(env, activity, "whatsapp://app")
            || open_url_on_env(env, activity, "https://wa.me/")
    }

    fn build_keepalive_service_intent<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
    ) -> jni::errors::Result<JObject<'local>> {
        let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
        let intent = env.new_object(&intent_cls, jni_sig!("()V"), &[])?;
        let svc_name = env.new_string("org.obsidianchat.app.PairingKeepAliveService")?;
        let _ = env.call_method(
            &intent,
            jni_str!("setClassName"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(activity), JValue::Object(&svc_name)],
        )?;
        Ok(intent)
    }

    fn start_pairing_keepalive_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        let res = (|| -> jni::errors::Result<bool> {
            // On Android 12–16, starting a dataSync foreground service while backgrounded
            // throws ForegroundServiceStartNotAllowedException / ForegroundServiceDidNotStartInTimeException.
            if AndroidApp::sdk_version() >= 31 {
                if let Ok(Some(main_cls)) = load_app_class(
                    env,
                    activity,
                    &MAIN_ACTIVITY_CLS,
                    "org.obsidianchat.app.OnyxMainActivity",
                ) {
                    let is_fg = env
                        .call_static_method(
                            &main_cls,
                            jni_str!("isForeground"),
                            jni_sig!("()Z"),
                            &[],
                        )
                        .and_then(|v| v.z())
                        .unwrap_or(false);
                    clear_if_exception(env);
                    if !is_fg {
                        return Ok(false);
                    }
                }
                clear_if_exception(env);
            }
            let intent = build_keepalive_service_intent(env, activity)?;
            if AndroidApp::sdk_version() >= 26 {
                let _ = env.call_method(
                    activity,
                    jni_str!("startForegroundService"),
                    jni_sig!("(Landroid/content/Intent;)Landroid/content/ComponentName;"),
                    &[JValue::Object(&intent)],
                )?;
            } else {
                let _ = env.call_method(
                    activity,
                    jni_str!("startService"),
                    jni_sig!("(Landroid/content/Intent;)Landroid/content/ComponentName;"),
                    &[JValue::Object(&intent)],
                )?;
            }
            Ok(true)
        })();
        match res {
            Ok(ok) => ok,
            Err(_) => {
                clear_if_exception(env);
                false
            }
        }
    }

    fn stop_pairing_keepalive_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) {
        let res = (|| -> jni::errors::Result<()> {
            let intent = build_keepalive_service_intent(env, activity)?;
            let _ = env.call_method(
                activity,
                jni_str!("stopService"),
                jni_sig!("(Landroid/content/Intent;)Z"),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
        }
    }

    /// Starts both the native partial wake lock and the foreground keep-alive service
    /// so Android 12–15 does not freeze the background socket while switching to WhatsApp.
    pub fn start_pairing_keepalive() {
        acquire_pairing_wake_lock();
        let _ = run_on_activity_main_thread(|env, activity| {
            let _ = start_pairing_keepalive_on_env(env, activity);
        });
    }

    /// Stops the foreground keep-alive service and releases the pairing wake lock.
    pub fn stop_pairing_keepalive() {
        release_pairing_wake_lock();
        let _ = run_on_activity_main_thread(|env, activity| {
            stop_pairing_keepalive_on_env(env, activity);
        });
    }

    /// Copies `text` directly into the Android system clipboard using the Java main thread.
    pub fn copy_to_clipboard(text: &str) -> bool {
        let text = text.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = copy_to_clipboard_on_env(env, activity, &text);
        })
    }

    /// Starts the keep-alive foreground service, copies `code` while focused, then opens WhatsApp.
    pub fn copy_and_open_whatsapp(code: &str) -> bool {
        acquire_pairing_wake_lock();
        let code = code.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = start_pairing_keepalive_on_env(env, activity);
            let _ = copy_to_clipboard_on_env(env, activity, &code);
            let _ = open_whatsapp_on_env(env, activity);
        })
    }

    /// Launches `url` in the appropriate Android app or system browser via `Intent.ACTION_VIEW`.
    pub fn open_url(url: &str) -> bool {
        let url = url.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = open_url_on_env(env, activity, &url);
        })
    }

    // ---------- Built-in Native Android WebView Engine ----------

    fn load_app_class<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
        slot: &OnceLock<Mutex<Option<Global<JClass<'static>>>>>,
        class_name: &str,
    ) -> jni::errors::Result<Option<JClass<'local>>> {
        let lock = slot.get_or_init(|| Mutex::new(None));
        {
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(global_cls) = guard.as_ref() {
                let cls_ref: &JClass<'_> = global_cls.as_ref();
                return Ok(Some(env.new_local_ref(cls_ref)?));
            }
        }
        let loader = env
            .call_method(
                activity,
                jni_str!("getClassLoader"),
                jni_sig!("()Ljava/lang/ClassLoader;"),
                &[],
            )?
            .l()?;
        if loader.is_null() {
            return Ok(None);
        }
        let j_name = env.new_string(class_name)?;
        let cls_obj = env
            .call_method(
                &loader,
                jni_str!("loadClass"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                &[JValue::Object(&j_name)],
            )?
            .l()?;
        if cls_obj.is_null() {
            return Ok(None);
        }
        let loaded_cls = env.cast_local::<JClass>(cls_obj)?;
        let global_cls = env.new_global_ref(&loaded_cls)?;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(global_cls);
        Ok(Some(loaded_cls))
    }

    fn webview_active_set() -> &'static Mutex<std::collections::HashSet<u64>> {
        WEBVIEW_ACTIVE.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
    }

    fn webview_last_state() -> &'static Mutex<Option<(u64, u64, i32, i32, i32, i32)>> {
        WEBVIEW_LAST_STATE.get_or_init(|| Mutex::new(None))
    }

    fn fnv1a_url_hash(url: &str) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for &b in url.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    pub fn android_webview_is_running(account_id: u64) -> bool {
        webview_active_set()
            .lock()
            .map(|s| s.contains(&account_id))
            .unwrap_or(false)
    }

    pub fn android_webview_sync(desired: Option<(u64, String, i32, i32, i32, i32)>) {
        if get_android_app().is_none() {
            return;
        }
        let next_key = desired
            .as_ref()
            .map(|(id, url, x, y, w, h)| (*id, fnv1a_url_hash(url), *x, *y, *w, *h));
        {
            let mut last = webview_last_state()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if *last == next_key {
                return;
            }
            *last = next_key;
        }
        if let Some((id, _, _, _, _, _)) = &desired {
            WEBVIEW_VISIBLE.store(true, Ordering::Relaxed);
            webview_active_set()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(*id);
        } else {
            WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
        }

        run_on_activity_main_thread(move |env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                if let Some((account_id, url, x, y, w, h)) = desired {
                    clear_ime_view_focus_on_env(env);
                    let j_url = env.new_string(&url)?;
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("sync"),
                        jni_sig!("(Landroid/app/Activity;JLjava/lang/String;IIII)V"),
                        &[
                            JValue::Object(activity),
                            JValue::Long(account_id as i64),
                            JValue::Object(&j_url),
                            JValue::Int(x),
                            JValue::Int(y),
                            JValue::Int(w),
                            JValue::Int(h),
                        ],
                    )?;
                } else {
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("hideAll"),
                        jni_sig!("(Landroid/app/Activity;)V"),
                        &[JValue::Object(activity)],
                    )?;
                }
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
                WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
                *webview_last_state()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
            }
        });
    }

    pub fn android_webview_nav(account_id: u64, action: AndroidWebNav) {
        if get_android_app().is_none() {
            return;
        }
        if matches!(action, AndroidWebNav::Close) {
            webview_active_set()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&account_id);
            *webview_last_state()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
        }
        let (code, url_str) = match action {
            AndroidWebNav::Back => (0i32, String::new()),
            AndroidWebNav::Forward => (1i32, String::new()),
            AndroidWebNav::Reload => (2i32, String::new()),
            AndroidWebNav::LoadUrl(url) => (3i32, url),
            AndroidWebNav::Close => (4i32, String::new()),
        };
        run_on_activity_main_thread(move |env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                let j_url = env.new_string(&url_str)?;
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("navigate"),
                    jni_sig!("(Landroid/app/Activity;JILjava/lang/String;)V"),
                    &[
                        JValue::Object(activity),
                        JValue::Long(account_id as i64),
                        JValue::Int(code),
                        JValue::Object(&j_url),
                    ],
                )?;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
        });
    }

    pub fn android_webview_close_all() {
        if get_android_app().is_none() {
            return;
        }
        WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
        webview_active_set()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *webview_last_state()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        run_on_activity_main_thread(|env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("closeAll"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                )?;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
        });
    }

    pub fn android_webview_clear_data() {
        let _ = run_on_activity_main_thread(|env, activity| {
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &WEBVIEW_HOST_CLS,
                "org.obsidianchat.app.OnyxWebViewHost",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("clearSessionData"),
                    jni_sig!("()V"),
                    &[],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn android_pick_file(tx: std::sync::mpsc::Sender<Option<PathBuf>>) {
        let slot = FILE_PICKER_TX.get_or_init(|| Mutex::new(None));
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let posted = run_on_activity_main_thread(|env, activity| {
            let ok = (|| -> jni::errors::Result<bool> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &MAIN_ACTIVITY_CLS,
                    "org.obsidianchat.app.OnyxMainActivity",
                )?
                else {
                    return Ok(false);
                };
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("openFilePicker"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                )?;
                Ok(true)
            })()
            .unwrap_or(false);
            clear_if_exception(env);
            if !ok {
                on_file_picked(String::new());
            }
        });
        if !posted {
            on_file_picked(String::new());
        }
    }

    pub(crate) fn on_file_picked(path: String) {
        if let Some(slot) = FILE_PICKER_TX.get() {
            if let Some(tx) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let picked = (!path.trim().is_empty()).then(|| PathBuf::from(path));
                let _ = tx.send(picked);
            }
        }
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    pub fn android_haptic(kind: i32) {
        let _ = run_on_activity_main_thread(move |env, activity| {
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &MAIN_ACTIVITY_CLS,
                "org.obsidianchat.app.OnyxMainActivity",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("performHaptic"),
                    jni_sig!("(Landroid/app/Activity;I)V"),
                    &[JValue::Object(activity), JValue::Int(kind)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn android_set_system_bars_light(light: bool) {
        let _ = run_on_activity_main_thread(move |env, activity| {
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &MAIN_ACTIVITY_CLS,
                "org.obsidianchat.app.OnyxMainActivity",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("setSystemBarsLight"),
                    jni_sig!("(Landroid/app/Activity;Z)V"),
                    &[JValue::Object(activity), JValue::Bool(light)],
                );
            }
            clear_if_exception(env);
        });
    }

    // ---------- Native Android Audio Playback, Mic Recording & Push Notifications ----------

    fn release_media_player_locked(
        env: &mut jni::Env<'_>,
        guard: &mut Option<Global<JObject<'static>>>,
    ) {
        if let Some(mp) = guard.take() {
            let _ = env.call_method(mp.as_ref(), jni_str!("stop"), jni_sig!("()V"), &[]);
            clear_if_exception(env);
            let _ = env.call_method(mp.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
            clear_if_exception(env);
        }
    }

    pub fn android_audio_play(path: &str, start_secs: f32, speed: f32) -> bool {
        let Some(app) = get_android_app() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let slot = ANDROID_MEDIA_PLAYER.get_or_init(|| Mutex::new(None));
        let mut played = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            release_media_player_locked(env, &mut guard);
            let res = (|| -> jni::errors::Result<()> {
                let mp =
                    env.new_object(jni_str!("android/media/MediaPlayer"), jni_sig!("()V"), &[])?;
                let setup = (|| -> jni::errors::Result<()> {
                    let j_path = env.new_string(path)?;
                    // Configure MediaPlayer audio attributes (USAGE_MEDIA=1, CONTENT_TYPE_SPEECH=1)
                    // so voice notes route cleanly through media volume on Android 10–16.
                    if AndroidApp::sdk_version() >= 21 {
                        if let Ok(ab) = env.new_object(
                            jni_str!("android/media/AudioAttributes$Builder"),
                            jni_sig!("()V"),
                            &[],
                        ) {
                            let _ = env.call_method(
                                &ab,
                                jni_str!("setUsage"),
                                jni_sig!("(I)Landroid/media/AudioAttributes$Builder;"),
                                &[JValue::Int(1)],
                            );
                            clear_if_exception(env);
                            let _ = env.call_method(
                                &ab,
                                jni_str!("setContentType"),
                                jni_sig!("(I)Landroid/media/AudioAttributes$Builder;"),
                                &[JValue::Int(1)],
                            );
                            clear_if_exception(env);
                            if let Ok(attrs_val) = env.call_method(
                                &ab,
                                jni_str!("build"),
                                jni_sig!("()Landroid/media/AudioAttributes;"),
                                &[],
                            ) {
                                if let Ok(attrs) = attrs_val.l() {
                                    if !attrs.is_null() {
                                        let _ = env.call_method(
                                            &mp,
                                            jni_str!("setAudioAttributes"),
                                            jni_sig!("(Landroid/media/AudioAttributes;)V"),
                                            &[JValue::Object(&attrs)],
                                        );
                                        clear_if_exception(env);
                                    }
                                }
                            }
                            clear_if_exception(env);
                        }
                        clear_if_exception(env);
                    }
                    env.call_method(
                        &mp,
                        jni_str!("setDataSource"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&j_path)],
                    )?;
                    env.call_method(&mp, jni_str!("prepare"), jni_sig!("()V"), &[])?;
                    if start_secs > 0.05 {
                        let ms = (start_secs * 1000.0).round() as i32;
                        let _ = env.call_method(
                            &mp,
                            jni_str!("seekTo"),
                            jni_sig!("(I)V"),
                            &[JValue::Int(ms)],
                        );
                        clear_if_exception(env);
                    }
                    let mut started_by_params = false;
                    if AndroidApp::sdk_version() >= 23 && (speed - 1.0).abs() > 0.01 {
                        if let Ok(params_val) = env.call_method(
                            &mp,
                            jni_str!("getPlaybackParams"),
                            jni_sig!("()Landroid/media/PlaybackParams;"),
                            &[],
                        ) {
                            if let Ok(params) = params_val.l() {
                                if !params.is_null() {
                                    let speed_ok = env
                                        .call_method(
                                            &params,
                                            jni_str!("setSpeed"),
                                            jni_sig!("(F)Landroid/media/PlaybackParams;"),
                                            &[JValue::Float(speed.clamp(0.5, 2.5))],
                                        )
                                        .is_ok();
                                    clear_if_exception(env);
                                    if speed_ok {
                                        let _ = env.call_method(
                                            &mp,
                                            jni_str!("setPlaybackParams"),
                                            jni_sig!("(Landroid/media/PlaybackParams;)V"),
                                            &[JValue::Object(&params)],
                                        );
                                        clear_if_exception(env);
                                        if let Ok(playing_v) = env.call_method(
                                            &mp,
                                            jni_str!("isPlaying"),
                                            jni_sig!("()Z"),
                                            &[],
                                        ) {
                                            started_by_params = playing_v.z().unwrap_or(false);
                                        }
                                        clear_if_exception(env);
                                    }
                                }
                            }
                        }
                        clear_if_exception(env);
                    }
                    if !started_by_params {
                        env.call_method(&mp, jni_str!("start"), jni_sig!("()V"), &[])?;
                    }
                    Ok(())
                })();
                if let Err(e) = setup {
                    clear_if_exception(env);
                    let _ = env.call_method(&mp, jni_str!("release"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    return Err(e);
                }
                *guard = env.new_global_ref(&mp).ok();
                played = true;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
            Ok(())
        });
        played
    }

    pub fn android_audio_is_playing() -> bool {
        let Some(app) = get_android_app() else {
            return false;
        };
        let Some(slot) = ANDROID_MEDIA_PLAYER.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut playing = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mp) = guard.as_ref() {
                if let Ok(v) =
                    env.call_method(mp.as_ref(), jni_str!("isPlaying"), jni_sig!("()Z"), &[])
                {
                    if let Ok(b) = v.z() {
                        playing = b;
                    }
                }
                clear_if_exception(env);
            }
            Ok(())
        });
        playing
    }

    pub fn android_audio_stop() {
        let Some(app) = get_android_app() else {
            return;
        };
        let Some(slot) = ANDROID_MEDIA_PLAYER.get() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            release_media_player_locked(env, &mut guard);
            Ok(())
        });
    }

    fn release_media_recorder_locked(
        env: &mut jni::Env<'_>,
        guard: &mut Option<Global<JObject<'static>>>,
        try_stop: bool,
    ) -> bool {
        let Some(mr) = guard.take() else {
            return false;
        };
        let mut stopped_ok = true;
        if try_stop {
            if env
                .call_method(mr.as_ref(), jni_str!("stop"), jni_sig!("()V"), &[])
                .is_err()
            {
                clear_if_exception(env);
                stopped_ok = false;
            }
        }
        let _ = env.call_method(mr.as_ref(), jni_str!("reset"), jni_sig!("()V"), &[]);
        clear_if_exception(env);
        let _ = env.call_method(mr.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
        clear_if_exception(env);
        stopped_ok
    }

    pub fn android_record_start(out_path: &str) -> Result<(), String> {
        let Some(app) = get_android_app() else {
            return Err("Android runtime not initialized.".to_owned());
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return Err("Android Activity unavailable.".to_owned());
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut has_perm = true;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            if AndroidApp::sdk_version() >= 23 {
                if let Ok(perm) = env.new_string("android.permission.RECORD_AUDIO") {
                    if let Ok(v) = env.call_method(
                        &activity,
                        jni_str!("checkSelfPermission"),
                        jni_sig!("(Ljava/lang/String;)I"),
                        &[JValue::Object(&perm)],
                    ) {
                        if let Ok(code) = v.i() {
                            has_perm = code == 0;
                        }
                    }
                }
                clear_if_exception(env);
            }
            std::mem::forget(activity);
            Ok(())
        });

        if !has_perm {
            let _ = run_on_activity_main_thread(|env, activity| {
                if AndroidApp::sdk_version() >= 23 {
                    if let (Ok(str_cls), Ok(perm)) = (
                        env.find_class(jni_str!("java/lang/String")),
                        env.new_string("android.permission.RECORD_AUDIO"),
                    ) {
                        if let Ok(arr) = env.new_object_array(1, &str_cls, &perm) {
                            let _ = env.call_method(
                                activity,
                                jni_str!("requestPermissions"),
                                jni_sig!("([Ljava/lang/String;I)V"),
                                &[JValue::Object(&arr), JValue::Int(2001)],
                            );
                        }
                    }
                    clear_if_exception(env);
                }
            });
            return Err(
                "Allow microphone permission in the prompt, then tap mic again.".to_owned(),
            );
        }

        let slot = ANDROID_MEDIA_RECORDER.get_or_init(|| Mutex::new(None));
        let mut start_err: Option<String> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let _ = release_media_recorder_locked(env, &mut guard, false);
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                // On Android 12+ (API 31+), use MediaRecorder(Context) so microphone
                // AttributionSource is bound to OnyxHub instead of failing on HyperOS/Android 14–16.
                let mr = if AndroidApp::sdk_version() >= 31 {
                    match env.new_object(
                        jni_str!("android/media/MediaRecorder"),
                        jni_sig!("(Landroid/content/Context;)V"),
                        &[JValue::Object(&activity)],
                    ) {
                        Ok(obj) => obj,
                        Err(_) => {
                            clear_if_exception(env);
                            env.new_object(
                                jni_str!("android/media/MediaRecorder"),
                                jni_sig!("()V"),
                                &[],
                            )?
                        }
                    }
                } else {
                    env.new_object(
                        jni_str!("android/media/MediaRecorder"),
                        jni_sig!("()V"),
                        &[],
                    )?
                };
                let setup = (|| -> jni::errors::Result<()> {
                    env.call_method(
                        &mr,
                        jni_str!("setAudioSource"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(1)], // MIC
                    )?;
                    env.call_method(
                        &mr,
                        jni_str!("setOutputFormat"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(2)], // MPEG_4
                    )?;
                    env.call_method(
                        &mr,
                        jni_str!("setAudioEncoder"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(3)], // AAC
                    )?;
                    let _ = env.call_method(
                        &mr,
                        jni_str!("setAudioSamplingRate"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(16000)],
                    );
                    clear_if_exception(env);
                    let _ = env.call_method(
                        &mr,
                        jni_str!("setAudioEncodingBitRate"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(32000)],
                    );
                    clear_if_exception(env);
                    let j_out = env.new_string(out_path)?;
                    env.call_method(
                        &mr,
                        jni_str!("setOutputFile"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&j_out)],
                    )?;
                    env.call_method(&mr, jni_str!("prepare"), jni_sig!("()V"), &[])?;
                    env.call_method(&mr, jni_str!("start"), jni_sig!("()V"), &[])?;
                    Ok(())
                })();
                if let Err(e) = setup {
                    clear_if_exception(env);
                    let _ = env.call_method(&mr, jni_str!("reset"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    let _ = env.call_method(&mr, jni_str!("release"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    return Err(e);
                }
                *guard = env.new_global_ref(&mr).ok();
                Ok(())
            })();
            if let Err(e) = res {
                clear_if_exception(env);
                start_err = Some(format!("Android microphone error: {e}"));
            }
            std::mem::forget(activity);
            Ok(())
        });

        if let Some(err) = start_err {
            Err(err)
        } else {
            Ok(())
        }
    }

    pub fn android_record_stop() -> bool {
        let Some(app) = get_android_app() else {
            return false;
        };
        let Some(slot) = ANDROID_MEDIA_RECORDER.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut ok = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            ok = release_media_recorder_locked(env, &mut guard, true);
            Ok(())
        });
        ok
    }

    pub fn android_record_cancel() {
        let Some(app) = get_android_app() else {
            return;
        };
        let Some(slot) = ANDROID_MEDIA_RECORDER.get() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let _ = release_media_recorder_locked(env, &mut guard, false);
            Ok(())
        });
    }

    fn cached_app_context<'local>(env: &mut jni::Env<'local>) -> Option<JObject<'local>> {
        APP_CONTEXT
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|g| env.new_local_ref(g.as_ref()).ok())
    }

    fn cached_bg_class<'local>(env: &mut jni::Env<'local>) -> Option<JClass<'local>> {
        BG_SERVICE_CLS
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|g| {
                let cls_ref: &JClass<'_> = g.as_ref();
                env.new_local_ref(cls_ref).ok()
            })
    }

    pub fn android_notify_chat_message(
        account_id: u64,
        chat_id: u64,
        chat_jid: &str,
        title: &str,
        body: &str,
    ) {
        let Some(vm) = get_java_vm() else {
            return;
        };
        let chat_jid = chat_jid.to_owned();
        let title = title.to_owned();
        let body = body.to_owned();
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let _ = (|| -> jni::errors::Result<()> {
                ensure_app_context_and_bg_class(env);
                if let (Some(ctx), Some(cls)) = (cached_app_context(env), cached_bg_class(env)) {
                    let j_jid = env.new_string(&chat_jid)?;
                    let j_title = env.new_string(&title)?;
                    let j_body = env.new_string(&body)?;
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("postMessageNotification"),
                        jni_sig!(
                            "(Landroid/content/Context;JJLjava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"
                        ),
                        &[
                            JValue::Object(&ctx),
                            JValue::Long(account_id as i64),
                            JValue::Long(chat_id as i64),
                            JValue::Object(&j_jid),
                            JValue::Object(&j_title),
                            JValue::Object(&j_body),
                        ],
                    )?;
                }
                Ok(())
            })();
            clear_if_exception(env);
            Ok(())
        });
    }

    pub(crate) fn push_notif_action(action: AndroidNotifAction) {
        let q = NOTIF_ACTION_QUEUE.get_or_init(|| Mutex::new(Vec::new()));
        q.lock().unwrap_or_else(|e| e.into_inner()).push(action);
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    pub fn drain_android_notif_actions() -> Vec<AndroidNotifAction> {
        let Some(q) = NOTIF_ACTION_QUEUE.get() else {
            return Vec::new();
        };
        let mut guard = q.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }

    pub(crate) fn mark_biometric_unlocked() {
        BIOMETRIC_UNLOCKED.store(true, Ordering::Release);
        if let Some(ctx) = get_egui_ctx() {
            ctx.request_repaint();
        }
    }

    pub fn take_android_biometric_unlocked() -> bool {
        BIOMETRIC_UNLOCKED.swap(false, Ordering::AcqRel)
    }

    pub fn android_biometric_available() -> bool {
        let cache = BIOMETRIC_AVAIL_CACHE.get_or_init(|| {
            Mutex::new((
                Instant::now()
                    .checked_sub(Duration::from_secs(30))
                    .unwrap_or_else(Instant::now),
                false,
            ))
        });
        if let Ok(guard) = cache.lock() {
            if guard.0.elapsed() < Duration::from_secs(5) {
                return guard.1;
            }
        }
        let Some(app) = get_android_app() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut avail = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let _ = (|| -> jni::errors::Result<()> {
                if let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &BIOMETRIC_CLS,
                    "org.obsidianchat.app.OnyxBiometricHelper",
                )? {
                    if let Ok(v) = env.call_static_method(
                        &cls,
                        jni_str!("isAvailable"),
                        jni_sig!("(Landroid/content/Context;)Z"),
                        &[JValue::Object(&activity)],
                    ) {
                        avail = v.z().unwrap_or(false);
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            Ok(())
        });
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), avail);
        }
        avail
    }

    pub fn android_request_biometric_unlock() {
        let _ = run_on_activity_main_thread(|env, activity| {
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &BIOMETRIC_CLS,
                "org.obsidianchat.app.OnyxBiometricHelper",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("authenticate"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn android_cancel_biometric_unlock() {
        let _ = run_on_activity_main_thread(|env, activity| {
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &BIOMETRIC_CLS,
                "org.obsidianchat.app.OnyxBiometricHelper",
            ) {
                let _ = env.call_static_method(&cls, jni_str!("cancel"), jni_sig!("()V"), &[]);
            }
            clear_if_exception(env);
        });
    }

    pub fn poll_android_incoming_share() -> Option<IncomingShare> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let prev = LAST_SHARE_POLL_MS.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < 750 {
            return None;
        }
        LAST_SHARE_POLL_MS.store(now_ms, Ordering::Relaxed);

        let app = get_android_app()?;
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut out: Option<IncomingShare> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let _ = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &SHARE_HELPER_CLS,
                    "org.obsidianchat.app.OnyxShareHelper",
                )?
                else {
                    return Ok(());
                };
                let arr_obj = env
                    .call_static_method(
                        &cls,
                        jni_str!("consumePendingShare"),
                        jni_sig!("(Landroid/app/Activity;)[Ljava/lang/String;"),
                        &[JValue::Object(&activity)],
                    )?
                    .l()?;
                if arr_obj.is_null() {
                    return Ok(());
                }
                let arr = env.cast_local::<JObjectArray>(arr_obj)?;
                let len = arr.len(env)?;
                if len >= 2 {
                    let s0 = arr.get_element(env, 0)?;
                    let s1 = arr.get_element(env, 1)?;
                    let text = if s0.is_null() {
                        String::new()
                    } else {
                        env.cast_local::<JString>(s0)?
                            .try_to_string(env)
                            .unwrap_or_default()
                    };
                    let path = if s1.is_null() {
                        String::new()
                    } else {
                        env.cast_local::<JString>(s1)?
                            .try_to_string(env)
                            .unwrap_or_default()
                    };
                    if !text.is_empty() || !path.is_empty() {
                        out = Some(IncomingShare {
                            text,
                            file_path: (!path.is_empty()).then_some(path),
                        });
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            Ok(())
        });
        out
    }

    pub fn android_updates_dir() -> Option<PathBuf> {
        let app = get_android_app()?;
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut dir_out: Option<PathBuf> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let _ = (|| -> jni::errors::Result<()> {
                if let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &FILE_PROVIDER_CLS,
                    "org.obsidianchat.app.OnyxFileProvider",
                )? {
                    let s_obj = env
                        .call_static_method(
                            &cls,
                            jni_str!("getUpdatesDir"),
                            jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"),
                            &[JValue::Object(&activity)],
                        )?
                        .l()?;
                    if !s_obj.is_null() {
                        let s = env
                            .cast_local::<JString>(s_obj)?
                            .try_to_string(env)
                            .unwrap_or_default();
                        if !s.is_empty() {
                            dir_out = Some(PathBuf::from(s));
                        }
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            Ok(())
        });
        dir_out
    }

    pub fn android_install_apk(path: &str) -> bool {
        let Some(app) = get_android_app() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut started = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let _ = (|| -> jni::errors::Result<()> {
                if let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &FILE_PROVIDER_CLS,
                    "org.obsidianchat.app.OnyxFileProvider",
                )? {
                    let j_path = env.new_string(path)?;
                    if let Ok(v) = env.call_static_method(
                        &cls,
                        jni_str!("installApk"),
                        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Z"),
                        &[JValue::Object(&activity), JValue::Object(&j_path)],
                    ) {
                        started = v.z().unwrap_or(false);
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            Ok(())
        });
        started
    }

    pub fn android_open_local_file(path: &str, mime: &str) -> bool {
        let Some(app) = get_android_app() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut opened = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let _ = (|| -> jni::errors::Result<()> {
                if let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &FILE_PROVIDER_CLS,
                    "org.obsidianchat.app.OnyxFileProvider",
                )? {
                    let j_path = env.new_string(path)?;
                    let j_mime = env.new_string(mime)?;
                    if let Ok(v) = env.call_static_method(
                        &cls,
                        jni_str!("openFileWithChooser"),
                        jni_sig!(
                            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Z"
                        ),
                        &[
                            JValue::Object(&activity),
                            JValue::Object(&j_path),
                            JValue::Object(&j_mime),
                        ],
                    ) {
                        opened = v.z().unwrap_or(false);
                    }
                }
                Ok(())
            })();
            clear_if_exception(env);
            std::mem::forget(activity);
            Ok(())
        });
        opened
    }

    pub fn set_android_background_enabled(enabled: bool) {
        invalidate_bg_status_caches();
        // Run off the UI / Java main thread so SharedPreferences I/O and AlarmManager/Service
        // IPC never contribute to startup ANR.
        let _ = std::thread::Builder::new()
            .name("onyxhub-bg-toggle".to_owned())
            .spawn(move || {
                let used_cached = (|| -> bool {
                    let Some(vm) = get_java_vm() else {
                        return false;
                    };
                    let mut invoked = false;
                    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                        ensure_app_context_and_bg_class(env);
                        if let (Some(ctx), Some(cls)) =
                            (cached_app_context(env), cached_bg_class(env))
                        {
                            if env
                                .call_static_method(
                                    &cls,
                                    jni_str!("setEnabled"),
                                    jni_sig!("(Landroid/content/Context;Z)V"),
                                    &[JValue::Object(&ctx), JValue::Bool(enabled)],
                                )
                                .is_ok()
                            {
                                invoked = true;
                            }
                        }
                        clear_if_exception(env);
                        Ok(())
                    });
                    invoked
                })();

                if !used_cached {
                    let _ = run_on_activity_main_thread(move |env, activity| {
                        cache_app_context_and_bg_class(env, activity, None);
                        if let Ok(Some(cls)) = load_app_class(
                            env,
                            activity,
                            &BG_SERVICE_CLS,
                            "org.obsidianchat.app.OnyxBackgroundService",
                        ) {
                            let _ = env.call_static_method(
                                &cls,
                                jni_str!("setEnabled"),
                                jni_sig!("(Landroid/content/Context;Z)V"),
                                &[JValue::Object(activity), JValue::Bool(enabled)],
                            );
                        }
                        clear_if_exception(env);
                    });
                }
            });
    }

    pub fn android_background_is_running() -> bool {
        let now = Instant::now();
        let cache = BG_RUNNING_CACHE.get_or_init(|| {
            Mutex::new((
                now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
                false,
            ))
        });
        if let Ok(guard) = cache.lock() {
            if now.duration_since(guard.0) < Duration::from_millis(1500) {
                return guard.1;
            }
        }
        let Some(vm) = get_java_vm() else {
            return false;
        };
        let mut running = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            ensure_app_context_and_bg_class(env);
            if let Some(cls) = cached_bg_class(env) {
                if let Ok(v) =
                    env.call_static_method(&cls, jni_str!("isRunning"), jni_sig!("()Z"), &[])
                {
                    if let Ok(b) = v.z() {
                        running = b;
                    }
                }
            }
            clear_if_exception(env);
            Ok(())
        });
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), running);
        }
        running
    }

    pub fn android_has_notification_permission() -> bool {
        let now = Instant::now();
        let cache = NOTIF_PERM_CACHE.get_or_init(|| {
            Mutex::new((
                now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
                true,
            ))
        });
        if let Ok(guard) = cache.lock() {
            if now.duration_since(guard.0) < Duration::from_millis(1500) {
                return guard.1;
            }
        }
        let Some(vm) = get_java_vm() else {
            return true;
        };
        let mut granted = true;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            ensure_app_context_and_bg_class(env);
            if let (Some(ctx), Some(cls)) = (cached_app_context(env), cached_bg_class(env)) {
                if let Ok(v) = env.call_static_method(
                    &cls,
                    jni_str!("hasNotificationPermission"),
                    jni_sig!("(Landroid/content/Context;)Z"),
                    &[JValue::Object(&ctx)],
                ) {
                    if let Ok(b) = v.z() {
                        granted = b;
                    }
                }
            }
            clear_if_exception(env);
            Ok(())
        });
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), granted);
        }
        granted
    }

    pub fn android_request_notification_permission() {
        invalidate_bg_status_caches();
        let _ = run_on_activity_main_thread(|env, activity| {
            cache_app_context_and_bg_class(env, activity, None);
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &BG_SERVICE_CLS,
                "org.obsidianchat.app.OnyxBackgroundService",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("requestNotificationPermission"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn android_is_ignoring_battery_optimizations() -> bool {
        let now = Instant::now();
        let cache = BATTERY_OPT_CACHE.get_or_init(|| {
            Mutex::new((
                now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
                false,
            ))
        });
        if let Ok(guard) = cache.lock() {
            if now.duration_since(guard.0) < Duration::from_millis(1500) {
                return guard.1;
            }
        }
        let Some(vm) = get_java_vm() else {
            return false;
        };
        let mut ignoring = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            ensure_app_context_and_bg_class(env);
            if let (Some(ctx), Some(cls)) = (cached_app_context(env), cached_bg_class(env)) {
                if let Ok(v) = env.call_static_method(
                    &cls,
                    jni_str!("isIgnoringBatteryOptimizations"),
                    jni_sig!("(Landroid/content/Context;)Z"),
                    &[JValue::Object(&ctx)],
                ) {
                    if let Ok(b) = v.z() {
                        ignoring = b;
                    }
                }
            }
            clear_if_exception(env);
            Ok(())
        });
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), ignoring);
        }
        ignoring
    }

    pub fn android_request_ignore_battery_optimizations() {
        invalidate_bg_status_caches();
        let _ = run_on_activity_main_thread(|env, activity| {
            cache_app_context_and_bg_class(env, activity, None);
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &BG_SERVICE_CLS,
                "org.obsidianchat.app.OnyxBackgroundService",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("requestIgnoreBatteryOptimizations"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn android_open_app_battery_settings() {
        invalidate_bg_status_caches();
        let _ = run_on_activity_main_thread(|env, activity| {
            cache_app_context_and_bg_class(env, activity, None);
            if let Ok(Some(cls)) = load_app_class(
                env,
                activity,
                &BG_SERVICE_CLS,
                "org.obsidianchat.app.OnyxBackgroundService",
            ) {
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("openAppBatterySettings"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn render_emoji_rgba(cluster: &str, size_px: u32) -> Option<egui::ColorImage> {
        let app = get_android_app()?;
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut decoded: Option<egui::ColorImage> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<Option<egui::ColorImage>> {
                let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &EMOJI_RENDERER_CLS,
                    "org.obsidianchat.app.OnyxEmojiRenderer",
                )?
                else {
                    return Ok(None);
                };
                let j_cluster = env.new_string(cluster)?;
                let arr_obj = env
                    .call_static_method(
                        &cls,
                        jni_str!("renderEmojiRgba"),
                        jni_sig!("(Ljava/lang/String;I)[B"),
                        &[JValue::Object(&j_cluster), JValue::Int(size_px as i32)],
                    )?
                    .l()?;
                if arr_obj.is_null() {
                    return Ok(None);
                }
                let arr = env.cast_local::<JByteArray>(arr_obj)?;
                let bytes = env.convert_byte_array(&arr)?;
                Ok(parse_rgba_blob(&bytes))
            })();
            match res {
                Ok(img) => decoded = img,
                Err(_) => clear_if_exception(env),
            }
            std::mem::forget(activity);
            Ok(())
        });
        decoded
    }

    pub fn move_task_to_back() {
        let _ = run_on_activity_main_thread(|env, activity| {
            let _ = env.call_method(
                activity,
                jni_str!("moveTaskToBack"),
                jni_sig!("(Z)Z"),
                &[JValue::Bool(true)],
            );
            clear_if_exception(env);
        });
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use std::path::PathBuf;

    use super::{AndroidNotifAction, AndroidWebNav, IncomingShare};

    pub fn register_egui_ctx(_ctx: egui::Context) {}
    pub fn install_android_system_fonts(_ctx: &egui::Context) {}
    pub fn drain_ime_events(_raw_input: &mut egui::RawInput) {}
    pub fn take_ime_pre_selection() -> Option<(usize, usize)> {
        None
    }
    pub fn take_ime_post_selection() -> Option<(usize, usize)> {
        None
    }
    pub fn sync_soft_keyboard(_wants_keyboard: bool) {}
    pub fn sync_soft_keyboard_focus(_wants_keyboard: bool, _focused_id: Option<u64>) {}
    pub fn sync_ime_text(_text: &str, _cursor_utf16: usize) {}
    pub fn sync_ime_selection(_text: &str, _sel_start_utf16: usize, _sel_end_utf16: usize) {}
    pub fn ensure_keyboard_visible() {}
    pub fn read_from_clipboard() -> Option<String> {
        None
    }
    pub fn render_emoji_rgba(_cluster: &str, _size_px: u32) -> Option<egui::ColorImage> {
        None
    }
    pub fn is_insets_refresh_active() -> bool {
        false
    }
    pub fn safe_insets_dp(_pixels_per_point: f32) -> (f32, f32) {
        (0.0, 0.0)
    }
    pub fn copy_to_clipboard(_text: &str) -> bool {
        false
    }
    pub fn copy_and_open_whatsapp(_code: &str) -> bool {
        false
    }
    pub fn open_url(_url: &str) -> bool {
        false
    }
    pub fn start_pairing_keepalive() {}
    pub fn stop_pairing_keepalive() {}
    pub fn android_audio_play(_path: &str, _start_secs: f32, _speed: f32) -> bool {
        false
    }
    pub fn android_audio_is_playing() -> bool {
        false
    }

    pub fn android_audio_stop() {}
    pub fn android_record_start(_out_path: &str) -> Result<(), String> {
        Err("Not running on Android.".to_owned())
    }
    pub fn android_record_stop() -> bool {
        false
    }
    pub fn android_record_cancel() {}
    pub fn android_play_send_sound() {}
    pub fn android_play_incoming_sound() {}
    pub fn android_notify_chat_message(
        _account_id: u64,
        _chat_id: u64,
        _chat_jid: &str,
        _title: &str,
        _body: &str,
    ) {
    }
    pub fn drain_android_notif_actions() -> Vec<AndroidNotifAction> {
        Vec::new()
    }
    pub fn android_biometric_available() -> bool {
        false
    }
    pub fn android_request_biometric_unlock() {}
    pub fn android_cancel_biometric_unlock() {}
    pub fn take_android_biometric_unlocked() -> bool {
        false
    }
    pub fn poll_android_incoming_share() -> Option<IncomingShare> {
        None
    }
    pub fn android_updates_dir() -> Option<PathBuf> {
        None
    }
    pub fn android_install_apk(_path: &str) -> bool {
        false
    }
    pub fn android_open_local_file(_path: &str, _mime: &str) -> bool {
        false
    }
    pub fn set_android_background_enabled(_enabled: bool) {}
    pub fn android_background_is_running() -> bool {
        false
    }
    pub fn android_has_notification_permission() -> bool {
        true
    }
    pub fn android_request_notification_permission() {}
    pub fn android_is_ignoring_battery_optimizations() -> bool {
        true
    }
    pub fn android_request_ignore_battery_optimizations() {}
    pub fn android_open_app_battery_settings() {}
    pub fn move_task_to_back() {}
    pub fn android_webview_is_running(_account_id: u64) -> bool {
        false
    }
    pub fn android_webview_sync(_desired: Option<(u64, String, i32, i32, i32, i32)>) {}
    pub fn android_webview_nav(_account_id: u64, _action: AndroidWebNav) {}
    pub fn android_webview_close_all() {}
    pub fn android_webview_clear_data() {}
    pub fn android_pick_file(tx: std::sync::mpsc::Sender<Option<PathBuf>>) {
        let _ = tx.send(None);
    }
    pub fn android_haptic(_kind: i32) {}
    pub fn android_set_system_bars_light(_light: bool) {}
    pub fn sync_native_composer(
        _desired: Option<super::NativeComposerSpec>,
        _hide_keyboard_on_hide: bool,
    ) {
    }
    pub fn take_native_composer_event() -> Option<super::NativeComposerEvent> {
        None
    }
    pub fn take_native_composer_send() -> Option<u64> {
        None
    }
    pub fn is_native_composer_window_focused() -> bool {
        false
    }
    pub fn android_display_metrics() -> Option<super::AndroidDisplayMetrics> {
        None
    }
    pub fn android_target_pixels_per_point(user_zoom: f32) -> f32 {
        user_zoom.clamp(0.50, 2.00)
    }
    pub fn android_window_scale_y(ppp: f32) -> f32 {
        ppp.max(1.0)
    }
    pub fn egui_rect_to_android_window_px(rect: egui::Rect, ppp: f32) -> (i32, i32, i32, i32) {
        let p = ppp.max(1.0);
        (
            (rect.min.x * p).round().max(0.0) as i32,
            (rect.min.y * p).round().max(0.0) as i32,
            (rect.width() * p).round().max(1.0) as i32,
            (rect.height() * p).round().max(1.0) as i32,
        )
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxBackgroundService_nativeStartBackgroundSync<
    'local,
>(
    mut unowned_env: jni::EnvUnowned<'local>,
    class: jni::objects::JClass<'local>,
    app_context: jni::objects::JObject<'local>,
    data_dir: jni::objects::JString<'local>,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        imp::cache_app_context_and_bg_class(env, &app_context, Some(&class));
        let dir_str = if data_dir.is_null() {
            String::new()
        } else {
            data_dir.try_to_string(env).unwrap_or_default()
        };
        if !dir_str.is_empty() {
            crate::model::set_android_data_dir(std::path::PathBuf::from(dir_str));
        }
        crate::live::start_headless_background_sync();
        Ok(())
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxImeView_nativeOnInsetsChanged<'local>(
    _unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    ime_visible: jni::sys::jboolean,
) {
    imp::on_insets_changed(ime_visible);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxNotificationActionReceiver_nativeOnNotificationAction<
    'local,
>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    app_context: jni::objects::JObject<'local>,
    data_dir: jni::objects::JString<'local>,
    account_id: jni::sys::jlong,
    chat_id: jni::sys::jlong,
    chat_jid_arg: jni::objects::JString<'local>,
    kind: jni::sys::jint,
    reply_text: jni::objects::JString<'local>,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        imp::cache_app_context_and_bg_class(env, &app_context, None);
        let dir_str = if data_dir.is_null() {
            String::new()
        } else {
            data_dir.try_to_string(env).unwrap_or_default()
        };
        if !dir_str.is_empty() {
            crate::model::set_android_data_dir(std::path::PathBuf::from(dir_str));
        }
        let aid = account_id.max(0) as u64;
        let cid = chat_id.max(0) as u64;
        let chat_jid = if chat_jid_arg.is_null() {
            String::new()
        } else {
            chat_jid_arg.try_to_string(env).unwrap_or_default()
        };
        if aid > 0 && (cid > 0 || !chat_jid.is_empty()) {
            if kind == 1 {
                let text = if reply_text.is_null() {
                    String::new()
                } else {
                    reply_text.try_to_string(env).unwrap_or_default()
                };
                if !text.trim().is_empty() {
                    let already_sent_headless = if crate::live::is_ui_backgrounded() {
                        crate::live::dispatch_headless_quick_reply(aid, cid, &chat_jid, &text)
                    } else {
                        false
                    };
                    imp::push_notif_action(AndroidNotifAction::Reply {
                        account_id: aid,
                        chat_id: cid,
                        chat_jid,
                        text,
                        already_sent_headless,
                    });
                }
            } else if kind == 2 {
                let already_sent_headless = if crate::live::is_ui_backgrounded() {
                    crate::live::dispatch_headless_mark_read(aid, cid, &chat_jid)
                } else {
                    false
                };
                imp::push_notif_action(AndroidNotifAction::MarkRead {
                    account_id: aid,
                    chat_id: cid,
                    chat_jid,
                    already_sent_headless,
                });
            }
        }
        Ok(())
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxBiometricHelper_nativeOnBiometricSuccess<
    'local,
>(
    _unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) {
    imp::mark_biometric_unlocked();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxMainActivity_nativeOnBackPressed<'local>(
    _unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) -> jni::sys::jboolean {
    imp::push_back_navigation()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxMainActivity_nativeOnActivityDestroy<'local>(
    _unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) {
    imp::mark_activity_destroying();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxMainActivity_nativeOnConfigChanged<'local>(
    _unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) {
    imp::invalidate_display_metrics_and_insets();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_obsidianchat_app_OnyxMainActivity_nativeOnFilePicked<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    path: jni::objects::JString<'local>,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let path_str = if path.is_null() {
            String::new()
        } else {
            path.try_to_string(env).unwrap_or_default()
        };
        imp::on_file_picked(path_str);
        Ok(())
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}

#[cfg(target_os = "android")]
pub use imp::{init, is_activity_destroying, set_activity_waker};
pub use imp::{
    android_audio_is_playing, android_audio_play, android_audio_stop, android_background_is_running,
    android_biometric_available, android_cancel_biometric_unlock, android_display_metrics,
    android_haptic, android_has_notification_permission, android_install_apk,
    android_is_ignoring_battery_optimizations, android_notify_chat_message,
    android_open_app_battery_settings, android_open_local_file, android_pick_file,
    android_play_incoming_sound, android_play_send_sound, android_record_cancel,
    android_record_start, android_record_stop, android_request_biometric_unlock,
    android_request_ignore_battery_optimizations, android_request_notification_permission,
    android_set_system_bars_light, android_target_pixels_per_point, android_updates_dir,
    android_webview_clear_data, android_webview_close_all, android_webview_is_running,
    android_webview_nav, android_webview_sync, android_window_scale_y, copy_and_open_whatsapp,
    copy_to_clipboard, drain_android_notif_actions, drain_ime_events,
    egui_rect_to_android_window_px, ensure_keyboard_visible, install_android_system_fonts,
    is_insets_refresh_active, is_native_composer_window_focused, move_task_to_back, open_url,
    poll_android_incoming_share, read_from_clipboard, register_egui_ctx, render_emoji_rgba,
    safe_insets_dp, set_android_background_enabled, start_pairing_keepalive,
    stop_pairing_keepalive, sync_ime_selection, sync_ime_text, sync_native_composer,
    sync_soft_keyboard, sync_soft_keyboard_focus, take_android_biometric_unlocked,
    take_ime_post_selection, take_ime_pre_selection, take_native_composer_event,
    take_native_composer_send,
};

#[cfg(test)]
mod tests {
    use super::{DecodedImeAction, decode_ime_event, parse_rgba_blob};

    #[test]
    fn parses_android_emoji_rgba_blob() {
        let mut blob = Vec::new();
        blob.extend_from_slice(&2u32.to_be_bytes());
        blob.extend_from_slice(&1u32.to_be_bytes());
        blob.extend_from_slice(&[255, 128, 0, 255, 10, 20, 30, 200]);

        let img = parse_rgba_blob(&blob).expect("valid RGBA blob should decode");
        assert_eq!(img.size, [2, 1]);
        assert_eq!(
            img.pixels[0],
            egui::Color32::from_rgba_unmultiplied(255, 128, 0, 255)
        );
        assert_eq!(
            img.pixels[1],
            egui::Color32::from_rgba_unmultiplied(10, 20, 30, 200)
        );

        assert!(parse_rgba_blob(&[0, 0, 0, 1]).is_none());
        assert!(parse_rgba_blob(&[0, 0, 0, 0, 0, 0, 0, 1]).is_none());
        assert!(parse_rgba_blob(&blob[..blob.len() - 1]).is_none());
    }

    #[test]
    fn decodes_turkish_and_multilingual_ime_events() {
        let turkish = "çğıİöşüÇĞIİÖŞÜ — Merhaba!";
        assert_eq!(
            decode_ime_event(1, 0, 0, "şğ".to_owned()),
            Some(DecodedImeAction::Egui(egui::Event::Ime(
                egui::ImeEvent::Preedit {
                    text: "şğ".to_owned(),
                    active_range_chars: None,
                }
            )))
        );
        assert_eq!(
            decode_ime_event(2, 0, 0, turkish.to_owned()),
            Some(DecodedImeAction::Egui(egui::Event::Ime(
                egui::ImeEvent::Commit(turkish.to_owned())
            )))
        );
        assert_eq!(
            decode_ime_event(3, 2, 1, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Ime(
                egui::ImeEvent::DeleteSurrounding {
                    before_chars: 2,
                    after_chars: 1,
                }
            )))
        );
        assert_eq!(decode_ime_event(3, 0, 0, String::new()), None);
        assert_eq!(
            decode_ime_event(4, 1, 0, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }))
        );
        assert_eq!(
            decode_ime_event(4, 3, 0, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }))
        );
    }

    #[test]
    fn decodes_selection_modifiers_and_context_actions() {
        assert_eq!(
            decode_ime_event(5, 2, 7, String::new()),
            Some(DecodedImeAction::SetSelection { start: 2, end: 7 })
        );
        assert_eq!(
            decode_ime_event(4, 6, 1, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            }))
        );
        assert_eq!(
            decode_ime_event(4, 5, 2, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
            }))
        );
        assert_eq!(
            decode_ime_event(6, 1, 0, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }))
        );
        assert_eq!(
            decode_ime_event(6, 2, 0, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Copy))
        );
        assert_eq!(
            decode_ime_event(6, 3, 0, String::new()),
            Some(DecodedImeAction::Egui(egui::Event::Cut))
        );
        assert_eq!(
            decode_ime_event(6, 4, 0, "hello".to_owned()),
            Some(DecodedImeAction::Egui(egui::Event::Paste("hello".to_owned())))
        );
        assert_eq!(decode_ime_event(6, 4, 0, String::new()), None);
    }

    #[test]
    fn converts_color32_to_android_argb() {
        assert_eq!(
            super::color32_to_argb(egui::Color32::from_rgb(0x12, 0x34, 0x56)),
            0xFF12_3456_u32 as i32
        );
        assert_eq!(super::color32_to_argb(egui::Color32::TRANSPARENT), 0);
        let semi = egui::Color32::from_rgba_unmultiplied(0x80, 0x40, 0xC0, 0x80);
        let argb = super::color32_to_argb(semi) as u32;
        assert_eq!((argb >> 24) & 0xFF, 0x80);
    }

    #[test]
    fn poco_f8_ultra_display_scaling_handles_broken_and_hyperos_ratios() {
        let std_poco = super::AndroidDisplayMetrics {
            density: 3.0,
            font_scale: 1.0,
            window_w_px: 1200.0,
            window_h_px: 2608.0,
            surface_w_px: 1200.0,
            surface_h_px: 2608.0,
        };
        assert!((super::compute_android_target_ppp(std_poco, 1.0) - 3.0).abs() < 0.01);

        // Broken 1.0 density reported by NDK on 1200x2608 falls back to 3.0 (400dp wide)
        let broken_density = super::AndroidDisplayMetrics {
            density: 1.0,
            ..std_poco
        };
        assert!((super::compute_android_target_ppp(broken_density, 1.0) - 3.0).abs() < 0.01);

        // Oversized Xiaomi DPI bucket (3.5x on 1200px) caps so logical width >= 360dp
        let oversized_dpi = super::AndroidDisplayMetrics {
            density: 3.5,
            ..std_poco
        };
        let capped_ppp = super::compute_android_target_ppp(oversized_dpi, 1.0);
        assert!(1200.0 / capped_ppp >= 359.9);

        // HyperOS downscaled GL surface (900x1956) inside 1200x2608 window:
        // logical width stays 400dp (900 / 2.25) AND overlay rect maps back to full 1200x2608 window px
        let downscaled_surface = super::AndroidDisplayMetrics {
            density: 3.0,
            font_scale: 1.0,
            window_w_px: 1200.0,
            window_h_px: 2608.0,
            surface_w_px: 900.0,
            surface_h_px: 1956.0,
        };
        let ppp = super::compute_android_target_ppp(downscaled_surface, 1.0);
        assert!((ppp - 2.25).abs() < 0.01);
        let mapped = super::map_egui_rect_to_android_px(
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 100.0)),
            ppp,
            downscaled_surface,
        );
        assert_eq!(mapped, (0, 0, 1200, 300));
    }
}
