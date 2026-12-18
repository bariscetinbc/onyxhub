//! Cross-platform desktop services:
//! - Native OS notifications & subtle notification sound
//! - Real voice-note audio playback (`AudioPlayer`)
//! - Native OS file picker & clipboard image reading
//! - Automatic GitHub Releases update checker
//! - System Tray icon (Linux `ksni` StatusNotifierItem + Windows/macOS `tray-icon`)

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// Canonical FreeDesktop / Wayland `app_id` so KDE Plasma, GNOME, and other Linux taskbars
/// always resolve the exact Obsidian Messages crystal icon (matching the status-bar tray icon).
pub const LINUX_APP_ID: &str = "com.obsidianchat.app";

#[cfg(target_os = "linux")]
fn linux_user_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

#[cfg(target_os = "linux")]
fn linux_desktop_icon_png_path() -> Option<PathBuf> {
    linux_user_data_dir().map(|d| d.join(format!("icons/hicolor/128x128/apps/{LINUX_APP_ID}.png")))
}

/// Ensures the user's XDG icon & Wayland `.desktop` entry match the exact Obsidian Messages
/// crystal gem icon so the Linux taskbar, Alt+Tab switcher, and notifications match the
/// status-bar tray icon identically (even on Wayland compositors that ignore `with_icon`).
pub fn ensure_linux_desktop_icon() {
    #[cfg(target_os = "linux")]
    {
        let Some(data_dir) = linux_user_data_dir() else {
            return;
        };
        let png_path = data_dir.join(format!("icons/hicolor/128x128/apps/{LINUX_APP_ID}.png"));
        let svg_path = data_dir.join(format!("icons/hicolor/scalable/apps/{LINUX_APP_ID}.svg"));
        let desktop_path = data_dir.join(format!("applications/{LINUX_APP_ID}.desktop"));

        if let Some(parent) = png_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(parent) = svg_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(parent) = desktop_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let rgba = crate::theme::render_obsidian_gem_rgba(128, false);
        if let Some(img) = image::RgbaImage::from_raw(128, 128, rgba) {
            let _ = img.save_with_format(&png_path, image::ImageFormat::Png);
        }
        let _ = std::fs::write(&svg_path, include_str!("../packaging/obsidian-chat.svg"));

        let exe_str = std::env::current_exe()
            .ok()
            .map(|p| {
                let s = p.to_string_lossy().into_owned();
                if s.contains(' ') {
                    format!("\"{s}\"")
                } else {
                    s
                }
            })
            .unwrap_or_else(|| "obsidian-chat".to_owned());
        let icon_value = if png_path.is_file() {
            png_path.to_string_lossy().into_owned()
        } else {
            LINUX_APP_ID.to_owned()
        };
        let desktop_entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=OnyxHub\n\
             Comment=OnyxHub — darker native multi-account messaging client\n\
             Exec={exe_str}\n\
             Icon={icon_value}\n\
             Categories=Network;InstantMessaging;Chat;\n\
             Terminal=false\n\
             NoDisplay=true\n\
             StartupWMClass={LINUX_APP_ID}\n"
        );
        let _ = std::fs::write(&desktop_path, desktop_entry);
    }
}

#[derive(Clone, Debug)]
pub enum UpdateCheckState {
    Idle,
    Checking,
    UpToDate {
        latest_tag: String,
    },
    UpdateAvailable {
        latest_tag: String,
        release_url: String,
        notes: String,
        download_url: Option<String>,
        asset_name: Option<String>,
    },
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateDownloadState {
    #[default]
    Idle,
    Downloading(String),
    Ready(PathBuf),
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    ToggleDnd,
    Quit,
}

/// Formats the native OS window title with total unread message count.
pub fn format_window_title(unread_total: usize) -> String {
    if unread_total > 0 {
        format!("({unread_total}) OnyxHub")
    } else {
        "OnyxHub".to_owned()
    }
}

#[derive(Clone, Debug)]
pub enum NotificationReplyEvent {
    InlineReply {
        account_id: u64,
        chat_id: u64,
        text: String,
    },
    OpenChat {
        account_id: u64,
        chat_id: u64,
    },
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct DesktopNotifyReq {
    title: String,
    body: String,
    reply_target: Option<(u64, u64)>,
    reply_placeholder: String,
}

/// Interactive desktop notification hub.
/// On Linux (KDE Plasma / GNOME / freedesktop.org), sends notifications over D-Bus
/// `org.freedesktop.Notifications` with native `inline-reply` and `default` open actions
/// so the user can type and send replies directly from OS notification popups!
pub struct DesktopNotificationHub {
    req_tx: mpsc::Sender<DesktopNotifyReq>,
    evt_rx: mpsc::Receiver<NotificationReplyEvent>,
}

impl DesktopNotificationHub {
    pub fn spawn(waker: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<DesktopNotifyReq>();
        let (evt_tx, evt_rx) = mpsc::channel::<NotificationReplyEvent>();

        #[cfg(target_os = "linux")]
        {
            let _ = std::thread::Builder::new()
                .name("obsidian-dbus-notify".to_owned())
                .spawn(move || {
                    run_linux_dbus_notify_loop(req_rx, evt_tx, waker);
                });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (evt_tx, waker);
            let _ = std::thread::Builder::new()
                .name("obsidian-notify-fwd".to_owned())
                .spawn(move || {
                    while let Ok(req) = req_rx.recv() {
                        send_os_notification(req.title, req.body);
                    }
                });
        }

        Self { req_tx, evt_rx }
    }

    pub fn notify(
        &self,
        title: String,
        body: String,
        reply_target: Option<(u64, u64)>,
        reply_placeholder: String,
    ) {
        let _ = self.req_tx.send(DesktopNotifyReq {
            title,
            body,
            reply_target,
            reply_placeholder,
        });
    }

    pub fn poll_events(&self) -> Vec<NotificationReplyEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.evt_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

#[cfg(target_os = "linux")]
fn run_linux_dbus_notify_loop(
    req_rx: mpsc::Receiver<DesktopNotifyReq>,
    evt_tx: mpsc::Sender<NotificationReplyEvent>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    use dbus::arg::{RefArg, Variant};
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    let Ok(conn) = Connection::new_session() else {
        while let Ok(req) = req_rx.recv() {
            send_os_notification(req.title, req.body);
        }
        return;
    };

    let targets: Arc<Mutex<HashMap<u32, (u64, u64)>>> = Arc::new(Mutex::new(HashMap::new()));

    // Listen for KDE / freedesktop.org inline replies (`NotificationReplied(u32, String)`)
    let mut reply_rule =
        MatchRule::new_signal("org.freedesktop.Notifications", "NotificationReplied");
    reply_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let tx_c = evt_tx.clone();
        let waker_c = waker.clone();
        let _ = conn.add_match(reply_rule, move |_: (), _conn, msg| {
            if let (Some(nid), Some(text)) = msg.get2::<u32, String>() {
                let target = targets_c.lock().ok().and_then(|mut m| m.remove(&nid));
                let trimmed = text.trim().to_owned();
                if let Some((account_id, chat_id)) = target {
                    if !trimmed.is_empty() {
                        let _ = tx_c.send(NotificationReplyEvent::InlineReply {
                            account_id,
                            chat_id,
                            text: trimmed,
                        });
                        if let Some(w) = &waker_c {
                            w();
                        }
                    }
                }
            }
            true
        });
    }

    // Listen for notification click / "default" open action (`ActionInvoked(u32, String)`)
    let mut action_rule = MatchRule::new_signal("org.freedesktop.Notifications", "ActionInvoked");
    action_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let tx_c = evt_tx;
        let waker_c = waker;
        let _ = conn.add_match(action_rule, move |_: (), _conn, msg| {
            if let (Some(nid), Some(action)) = msg.get2::<u32, String>() {
                if action == "default" {
                    let target = targets_c.lock().ok().and_then(|m| m.get(&nid).copied());
                    if let Some((account_id, chat_id)) = target {
                        let _ = tx_c.send(NotificationReplyEvent::OpenChat {
                            account_id,
                            chat_id,
                        });
                        if let Some(w) = &waker_c {
                            w();
                        }
                    }
                }
            }
            true
        });
    }

    // Clean up closed notification IDs
    let mut closed_rule =
        MatchRule::new_signal("org.freedesktop.Notifications", "NotificationClosed");
    closed_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let _ = conn.add_match(closed_rule, move |_: (), _conn, msg| {
            if let Some(nid) = msg.get1::<u32>() {
                if let Ok(mut map) = targets_c.lock() {
                    map.remove(&nid);
                }
            }
            true
        });
    }

    let icon_str = linux_desktop_icon_png_path()
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "obsidian-chat".to_owned());

    loop {
        let mut disconnected = false;
        loop {
            match req_rx.try_recv() {
                Ok(req) => {
                    let proxy = conn.with_proxy(
                        "org.freedesktop.Notifications",
                        "/org/freedesktop/Notifications",
                        Duration::from_millis(1200),
                    );
                    let actions: Vec<&str> = if req.reply_target.is_some() {
                        vec!["default", "Open", "inline-reply", "Reply"]
                    } else {
                        vec!["default", "Open"]
                    };
                    let mut hints: HashMap<&str, Variant<Box<dyn RefArg>>> = HashMap::new();
                    hints.insert(
                        "desktop-entry",
                        Variant(Box::new(LINUX_APP_ID.to_owned())),
                    );
                    hints.insert("category", Variant(Box::new("im.received".to_owned())));
                    if req.reply_target.is_some() {
                        hints.insert(
                            "x-kde-reply-placeholder-text",
                            Variant(Box::new(req.reply_placeholder.clone())),
                        );
                    }
                    let res: Result<(u32,), dbus::Error> = proxy.method_call(
                        "org.freedesktop.Notifications",
                        "Notify",
                        (
                            "OnyxHub",
                            0u32,
                            icon_str.as_str(),
                            req.title.as_str(),
                            req.body.as_str(),
                            actions,
                            hints,
                            6000i32,
                        ),
                    );
                    match res {
                        Ok((nid,)) => {
                            if let Some(target) = req.reply_target {
                                if let Ok(mut map) = targets.lock() {
                                    if map.len() >= 64 {
                                        if let Some(&oldest_key) = map.keys().min() {
                                            map.remove(&oldest_key);
                                        }
                                    }
                                    map.insert(nid, target);
                                }
                            }
                        }
                        Err(_) => {
                            send_os_notification(req.title, req.body);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }
        let _ = conn.process(Duration::from_millis(90));
    }
}

/// Fires a native OS notification in a background thread so the UI never blocks.
pub fn send_os_notification(title: String, body: String) {
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_notify_chat_message(0, 0, "", &title, &body);
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-os-notify".to_owned())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                {
                    let mut cmd = std::process::Command::new("notify-send");
                    cmd.args(["--app-name=OnyxHub", "--urgency=normal"]);
                    if let Some(icon_p) = linux_desktop_icon_png_path().filter(|p| p.is_file()) {
                        cmd.arg(format!("--icon={}", icon_p.to_string_lossy()));
                    }
                    let _ = cmd
                        .arg("--")
                        .args([&title, &body])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "macos")]
                {
                    let clean_t = title.replace(['\r', '\n', '\0'], " ");
                    let clean_b = body.replace(['\r', '\n', '\0'], " ");
                    let t = clean_t.replace('\\', "\\\\").replace('"', "\\\"");
                    let b = clean_b.replace('\\', "\\\\").replace('"', "\\\"");
                    let script = format!("display notification \"{b}\" with title \"{t}\"");
                    let _ = std::process::Command::new("osascript")
                        .args(["-e", &script])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "windows")]
                {
                    let t = title.replace('\0', "");
                    let b = body.replace('\0', "");
                    let ps = "Add-Type -AssemblyName System.Windows.Forms; \
                         $n = New-Object System.Windows.Forms.NotifyIcon; \
                         $n.Icon = [System.Drawing.SystemIcons]::Information; \
                         $n.BalloonTipTitle = $env:OBS_NOTIFY_TITLE; \
                         $n.BalloonTipText = $env:OBS_NOTIFY_BODY; \
                         $n.Visible = $true; \
                         $n.ShowBalloonTip(4000); \
                         Start-Sleep -Milliseconds 4200; \
                         $n.Dispose()";
                    let _ = std::process::Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
                        .env("OBS_NOTIFY_TITLE", t)
                        .env("OBS_NOTIFY_BODY", b)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            });
    }
}

/// Plays a selectable per-account notification sound tone on a background thread.
pub fn play_notification_tone(tone: crate::model::NotificationTone) {
    use crate::model::NotificationTone;
    if matches!(tone, NotificationTone::Silent) {
        return;
    }
    #[cfg(target_os = "android")]
    {
        let _ = tone;
        crate::android_bridge::android_play_incoming_sound();
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-os-sound".to_owned())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                {
                    let sounds: &[&str] = match tone {
                        NotificationTone::Default => &[
                            "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
                            "/usr/share/sounds/freedesktop/stereo/message.oga",
                            "/usr/share/sounds/ocean/stereo/message-new-instant.oga",
                        ],
                        NotificationTone::Chime => &[
                            "/usr/share/sounds/freedesktop/stereo/complete.oga",
                            "/usr/share/sounds/ocean/stereo/outcome-success.oga",
                            "/usr/share/sounds/freedesktop/stereo/bell.oga",
                        ],
                        NotificationTone::Ping => &[
                            "/usr/share/sounds/freedesktop/stereo/bell.oga",
                            "/usr/share/sounds/ocean/stereo/bell.oga",
                            "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
                        ],
                        NotificationTone::Soft => &[
                            "/usr/share/sounds/freedesktop/stereo/message.oga",
                            "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
                            "/usr/share/sounds/ocean/stereo/message-new-instant.oga",
                        ],
                        NotificationTone::Silent => return,
                    };
                    if let Some(path) = sounds.iter().find(|p| Path::new(p).is_file()) {
                        for player in ["paplay", "pw-play"] {
                            if std::process::Command::new(player)
                                .arg(path)
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                            {
                                return;
                            }
                        }
                    }
                    let event_id = match tone {
                        NotificationTone::Chime => "complete",
                        NotificationTone::Ping => "bell",
                        NotificationTone::Soft => "dialog-information",
                        _ => "message-new-instant",
                    };
                    let _ = std::process::Command::new("canberra-gtk-play")
                        .args(["-i", event_id])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "macos")]
                {
                    let sound_file = match tone {
                        NotificationTone::Chime => "/System/Library/Sounds/Hero.aiff",
                        NotificationTone::Ping => "/System/Library/Sounds/Ping.aiff",
                        NotificationTone::Soft => "/System/Library/Sounds/Pop.aiff",
                        _ => "/System/Library/Sounds/Glass.aiff",
                    };
                    let _ = std::process::Command::new("afplay")
                        .arg(sound_file)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "windows")]
                {
                    let sys_snd = match tone {
                        NotificationTone::Chime => "Exclamation",
                        NotificationTone::Ping => "Beep",
                        NotificationTone::Soft => "Question",
                        _ => "Asterisk",
                    };
                    let cmd = format!("[System.Media.SystemSounds]::{sys_snd}.Play()");
                    let _ = std::process::Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            });
    }
}

fn build_mono_pcm_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // Mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // Block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// Generates a soft 85ms rising-pop RIFF/WAVE mono PCM buffer (22050 Hz, 16-bit)
/// matching `OnyxSoundHelper.java` for cross-platform message-sent feedback.
pub fn generate_send_pop_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 22_050;
    let num_samples = (SAMPLE_RATE as f64 * 0.085) as usize;
    let mut samples = Vec::with_capacity(num_samples);
    let mut phase = 0.0_f64;
    for i in 0..num_samples {
        let t = i as f64 / num_samples as f64;
        let freq = 520.0 + (940.0 - 520.0) * t.sqrt();
        phase += 2.0 * std::f64::consts::PI * freq / SAMPLE_RATE as f64;
        let attack = (i as f64 / (SAMPLE_RATE as f64 * 0.006)).min(1.0);
        let decay = (-5.0 * t).exp();
        let sample = (phase.sin() * attack * decay * 0.35 * i16::MAX as f64)
            .clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        samples.push(sample);
    }
    build_mono_pcm_wav(SAMPLE_RATE, &samples)
}

/// Generates a soft 120ms two-note chime RIFF/WAVE mono PCM buffer (22050 Hz, 16-bit)
/// matching `OnyxSoundHelper.java` for in-chat incoming message chimes.
pub fn generate_incoming_chime_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 22_050;
    let num_samples = (SAMPLE_RATE as f64 * 0.120) as usize;
    let mut samples = Vec::with_capacity(num_samples);
    let mut phase = 0.0_f64;
    for i in 0..num_samples {
        let t = i as f64 / num_samples as f64;
        let freq = if t < 0.45 { 660.0 } else { 880.0 };
        phase += 2.0 * std::f64::consts::PI * freq / SAMPLE_RATE as f64;
        let attack = (i as f64 / (SAMPLE_RATE as f64 * 0.008)).min(1.0);
        let decay = (-4.5 * t).exp();
        let sample = (phase.sin() * attack * decay * 0.28 * i16::MAX as f64)
            .clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        samples.push(sample);
    }
    build_mono_pcm_wav(SAMPLE_RATE, &samples)
}

#[cfg(not(target_os = "android"))]
fn spawn_cached_wav_playback(
    thread_name: &str,
    wav_filename: &'static str,
    wav_builder: fn() -> Vec<u8>,
    try_linux_send_theme: bool,
) {
    let _ = std::thread::Builder::new()
        .name(thread_name.to_owned())
        .spawn(move || {
            let wav_path = crate::model::app_data_dir().join(wav_filename);
            let wav_ready = if wav_path.metadata().map(|m| m.len() > 44).unwrap_or(false) {
                true
            } else {
                if let Some(parent) = wav_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&wav_path, wav_builder()).is_ok()
            };

            #[cfg(target_os = "linux")]
            {
                if try_linux_send_theme {
                    let system_sounds = [
                        "/usr/share/sounds/freedesktop/stereo/message-sent-instant.oga",
                        "/usr/share/sounds/ocean/stereo/message-sent-instant.oga",
                        "/usr/share/sounds/freedesktop/stereo/audio-volume-change.oga",
                        "/usr/share/sounds/ocean/stereo/audio-volume-change.oga",
                    ];
                    if let Some(path) = system_sounds.iter().find(|p| Path::new(p).is_file()) {
                        for player in ["paplay", "pw-play"] {
                            if std::process::Command::new(player)
                                .arg(path)
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                            {
                                return;
                            }
                        }
                    }
                }
                if wav_ready {
                    for player in ["paplay", "pw-play", "aplay"] {
                        if std::process::Command::new(player)
                            .arg(&wav_path)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false)
                        {
                            return;
                        }
                    }
                }
                if try_linux_send_theme {
                    let _ = std::process::Command::new("canberra-gtk-play")
                        .args(["-i", "message-sent-instant"])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            }
            #[cfg(target_os = "macos")]
            {
                let mut ok = false;
                if try_linux_send_theme {
                    let pop = "/System/Library/Sounds/Pop.aiff";
                    if Path::new(pop).is_file() {
                        ok = std::process::Command::new("afplay")
                            .args(["-v", "0.45", pop])
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false);
                    }
                }
                if !ok && wav_ready {
                    let _ = std::process::Command::new("afplay")
                        .arg(&wav_path)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            }
            #[cfg(target_os = "windows")]
            {
                let played = if wav_ready {
                    let ps = "(New-Object Media.SoundPlayer $env:OBS_SEND_WAV).PlaySync()";
                    std::process::Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
                        .env("OBS_SEND_WAV", &wav_path)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                } else {
                    false
                };
                if !played {
                    let _ = std::process::Command::new("powershell")
                        .args([
                            "-NoProfile",
                            "-WindowStyle",
                            "Hidden",
                            "-Command",
                            "[System.Media.SystemSounds]::Asterisk.Play()",
                        ])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            }
        });
}

/// Plays a subtle pop sound when the user sends a message.
pub fn play_send_sound() {
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_play_send_sound();
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        spawn_cached_wav_playback(
            "obsidian-send-sound",
            "send_pop.wav",
            generate_send_pop_wav,
            true,
        );
    }
}

/// Plays a gentle tone when a new message arrives in the open chat.
pub fn play_incoming_sound() {
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_play_incoming_sound();
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        spawn_cached_wav_playback(
            "obsidian-incoming-sound",
            "incoming_chime.wav",
            generate_incoming_chime_wav,
            false,
        );
    }
}

/// Manages real local audio playback for received WhatsApp voice notes.
#[derive(Default)]
pub struct AudioPlayer {
    #[cfg(not(target_os = "android"))]
    child: Option<std::process::Child>,
}

impl AudioPlayer {
    pub fn play(&mut self, path: &Path, start_secs: f32, speed: f32) -> bool {
        self.stop();
        let start_secs = start_secs.max(0.0);
        let speed = speed.clamp(0.5, 2.5);
        #[cfg(target_os = "android")]
        {
            crate::android_bridge::android_audio_play(&path.to_string_lossy(), start_secs, speed)
        }
        #[cfg(not(target_os = "android"))]
        {
            let path_str = path.to_string_lossy().to_string();
            #[cfg(target_os = "linux")]
            {
                let mut ffplay_args: Vec<String> = vec![
                    "-nodisp".into(),
                    "-autoexit".into(),
                    "-loglevel".into(),
                    "quiet".into(),
                ];
                if start_secs > 0.05 {
                    ffplay_args.push("-ss".into());
                    ffplay_args.push(format!("{start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    ffplay_args.push("-af".into());
                    ffplay_args.push(format!("atempo={speed:.2}"));
                }
                ffplay_args.push("-i".into());
                ffplay_args.push(path_str.clone());

                let mut mpv_args: Vec<String> = vec!["--no-video".into(), "--really-quiet".into()];
                if start_secs > 0.05 {
                    mpv_args.push(format!("--start={start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    mpv_args.push(format!("--speed={speed:.2}"));
                }
                mpv_args.push("--".into());
                mpv_args.push(path_str.clone());

                let attempts: &[(&str, Vec<String>)] = &[
                    ("ffplay", ffplay_args),
                    ("mpv", mpv_args),
                    ("paplay", vec!["--".into(), path_str.clone()]),
                    ("pw-play", vec!["--".into(), path_str]),
                ];
                for (bin, args) in attempts {
                    let mut cmd = std::process::Command::new(bin);
                    cmd.args(args)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    if let Ok(child) = cmd.spawn() {
                        self.child = Some(child);
                        return true;
                    }
                }
                false
            }
            #[cfg(target_os = "macos")]
            {
                let mut ffplay_args: Vec<String> = vec![
                    "-nodisp".into(),
                    "-autoexit".into(),
                    "-loglevel".into(),
                    "quiet".into(),
                ];
                if start_secs > 0.05 {
                    ffplay_args.push("-ss".into());
                    ffplay_args.push(format!("{start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    ffplay_args.push("-af".into());
                    ffplay_args.push(format!("atempo={speed:.2}"));
                }
                ffplay_args.push("-i".into());
                ffplay_args.push(path_str.clone());

                let mut mpv_args: Vec<String> = vec!["--no-video".into(), "--really-quiet".into()];
                if start_secs > 0.05 {
                    mpv_args.push(format!("--start={start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    mpv_args.push(format!("--speed={speed:.2}"));
                }
                mpv_args.push("--".into());
                mpv_args.push(path_str.clone());

                let mut af_args: Vec<String> = Vec::new();
                if (speed - 1.0).abs() > 0.01 {
                    af_args.push("-r".into());
                    af_args.push(format!("{speed:.2}"));
                }
                af_args.push("--".into());
                af_args.push(path_str);

                for (bin, args) in [("ffplay", ffplay_args), ("mpv", mpv_args), ("afplay", af_args)] {
                    if let Ok(child) = std::process::Command::new(bin)
                        .args(&args)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        self.child = Some(child);
                        return true;
                    }
                }
                false
            }
            #[cfg(target_os = "windows")]
            {
                let mut ffplay_args: Vec<String> = vec![
                    "-nodisp".into(),
                    "-autoexit".into(),
                    "-loglevel".into(),
                    "quiet".into(),
                ];
                if start_secs > 0.05 {
                    ffplay_args.push("-ss".into());
                    ffplay_args.push(format!("{start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    ffplay_args.push("-af".into());
                    ffplay_args.push(format!("atempo={speed:.2}"));
                }
                ffplay_args.push("-i".into());
                ffplay_args.push(path_str.clone());

                let mut mpv_args: Vec<String> = vec!["--no-video".into(), "--really-quiet".into()];
                if start_secs > 0.05 {
                    mpv_args.push(format!("--start={start_secs:.2}"));
                }
                if (speed - 1.0).abs() > 0.01 {
                    mpv_args.push(format!("--speed={speed:.2}"));
                }
                mpv_args.push("--".into());
                mpv_args.push(path_str.clone());

                for (bin, args) in [("ffplay", ffplay_args), ("mpv", mpv_args)] {
                    if let Ok(child) = std::process::Command::new(bin)
                        .args(&args)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        self.child = Some(child);
                        return true;
                    }
                }
                let ps = format!(
                    "Add-Type -AssemblyName presentationCore; \
                     $p = New-Object System.Windows.Media.MediaPlayer; \
                     $p.Open([uri]$env:OBS_AUDIO_PATH); \
                     for ($i=0; $i -lt 40 -and -not $p.NaturalDuration.HasTimeSpan; $i++) {{ Start-Sleep -Milliseconds 100 }}; \
                     $p.SpeedRatio = {speed:.2}; \
                     $p.Position = [TimeSpan]::FromSeconds({start_secs:.2}); \
                     $p.Play(); \
                     if ($p.NaturalDuration.HasTimeSpan) {{ \
                       $dur = $p.NaturalDuration.TimeSpan.TotalSeconds; \
                       $rem = [Math]::Max(0.2, ($dur - {start_secs:.2}) / {speed:.2} + 0.35); \
                       Start-Sleep -Milliseconds ([int]($rem * 1000)) \
                     }} else {{ Start-Sleep -Seconds 15 }}; \
                     $p.Close()"
                );
                if let Ok(child) = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                    .env("OBS_AUDIO_PATH", &path_str)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    self.child = Some(child);
                    return true;
                }
                false
            }
        }
    }

    pub fn stop(&mut self) {
        #[cfg(target_os = "android")]
        crate::android_bridge::android_audio_stop();
        #[cfg(not(target_os = "android"))]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn is_finished(&mut self) -> bool {
        #[cfg(target_os = "android")]
        return !crate::android_bridge::android_audio_is_playing();
        #[cfg(not(target_os = "android"))]
        {
            if let Some(c) = &mut self.child {
                if let Ok(Some(_)) = c.try_wait() {
                    self.child = None;
                    return true;
                }
                return false;
            }
            true
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Records real microphone voice messages as WhatsApp-native OGG Opus files.
#[derive(Default)]
pub struct VoiceRecorder {
    #[cfg(not(target_os = "android"))]
    child: Option<std::process::Child>,
    output_path: Option<PathBuf>,
    started_at: Option<std::time::Instant>,
}

impl VoiceRecorder {
    pub fn is_recording(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn elapsed_secs(&self) -> u32 {
        self.started_at
            .map(|t| t.elapsed().as_secs() as u32)
            .unwrap_or(0)
    }

    /// Generates smooth animated waveform bars while recording.
    pub fn live_bars(&self) -> Vec<u8> {
        let elapsed_ms = self
            .started_at
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let phase = (elapsed_ms / 110) as usize;
        (0..28)
            .map(|i| {
                let v = (((i + phase) * 37) % 100) as f32 * 0.0628;
                let amp = (v.sin().abs() * 0.65 + (v * 2.1).cos().abs() * 0.35).clamp(0.18, 0.96);
                (amp * 92.0) as u8
            })
            .collect()
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.cancel();
        #[cfg(target_os = "android")]
        {
            let dir = crate::model::app_data_dir().join("voice_recordings");
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Could not prepare recordings folder: {e}"))?;
            let ts = chrono::Utc::now().timestamp_millis();
            let out_path = dir.join(format!("voice_{ts}.m4a"));
            let out_str = out_path.to_string_lossy().to_string();
            match crate::android_bridge::android_record_start(&out_str) {
                Ok(()) => {
                    self.output_path = Some(out_path);
                    self.started_at = Some(std::time::Instant::now());
                    Ok(())
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&out_path);
                    Err(e)
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let dir = crate::model::app_data_dir().join("voice_recordings");
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Could not prepare recordings folder: {e}"))?;
            let ts = chrono::Utc::now().timestamp_millis();
            let out_path = dir.join(format!("voice_{ts}.ogg"));
            let out_str = out_path.to_string_lossy().to_string();

            #[cfg(target_os = "linux")]
            let attempts: &[(&str, Vec<String>)] = &[
                (
                    "ffmpeg",
                    vec![
                        "-y".into(),
                        "-loglevel".into(),
                        "error".into(),
                        "-f".into(),
                        "pulse".into(),
                        "-i".into(),
                        "default".into(),
                        "-ac".into(),
                        "1".into(),
                        "-ar".into(),
                        "16000".into(),
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        "24k".into(),
                        out_str.clone(),
                    ],
                ),
                (
                    "ffmpeg",
                    vec![
                        "-y".into(),
                        "-loglevel".into(),
                        "error".into(),
                        "-f".into(),
                        "alsa".into(),
                        "-i".into(),
                        "default".into(),
                        "-ac".into(),
                        "1".into(),
                        "-ar".into(),
                        "16000".into(),
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        "24k".into(),
                        out_str,
                    ],
                ),
            ];
            #[cfg(target_os = "macos")]
            let attempts: &[(&str, Vec<String>)] = &[(
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-f".into(),
                    "avfoundation".into(),
                    "-i".into(),
                    ":0".into(),
                    "-ac".into(),
                    "1".into(),
                    "-ar".into(),
                    "16000".into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "24k".into(),
                    out_str.clone(),
                ],
            )];
            #[cfg(target_os = "windows")]
            let dshow_device: String = {
                let mut found = None;
                if let Ok(out) = std::process::Command::new("ffmpeg")
                    .args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .output()
                {
                    let log = String::from_utf8_lossy(&out.stderr);
                    let mut in_audio = false;
                    for line in log.lines() {
                        if line.contains("(audio)") {
                            if let Some(first_q) = line.find('"') {
                                if let Some(rest) = line.get(first_q + 1..) {
                                    if let Some(end_q) = rest.find('"') {
                                        found = Some(format!("audio={}", &rest[..end_q]));
                                        break;
                                    }
                                }
                            }
                        } else if line.contains("DirectShow audio devices") {
                            in_audio = true;
                        } else if in_audio {
                            if let Some(first_q) = line.find('"') {
                                if let Some(rest) = line.get(first_q + 1..) {
                                    if let Some(end_q) = rest.find('"') {
                                        found = Some(format!("audio={}", &rest[..end_q]));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                found.unwrap_or_else(|| "audio=default".to_owned())
            };
            #[cfg(target_os = "windows")]
            let attempts: &[(&str, Vec<String>)] = &[(
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-f".into(),
                    "dshow".into(),
                    "-i".into(),
                    dshow_device,
                    "-ac".into(),
                    "1".into(),
                    "-ar".into(),
                    "16000".into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "24k".into(),
                    out_str.clone(),
                ],
            )];

            for (bin, args) in attempts {
                let mut cmd = std::process::Command::new(bin);
                cmd.args(args)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if let Ok(mut child) = cmd.spawn() {
                    // Verify ffmpeg didn't immediately fail (e.g. bad input device)
                    std::thread::sleep(std::time::Duration::from_millis(90));
                    if matches!(child.try_wait(), Ok(None)) {
                        self.child = Some(child);
                        self.output_path = Some(out_path);
                        self.started_at = Some(std::time::Instant::now());
                        return Ok(());
                    }
                    let _ = child.wait();
                }
            }
            let _ = std::fs::remove_file(&out_path);
            Err("Could not start microphone recording (make sure ffmpeg and a microphone are available).".to_owned())
        }
    }

    /// Gracefully stops recording so OGG Opus headers flush cleanly, returning `(path, duration_secs, bars)`.
    pub fn stop(&mut self) -> Option<(PathBuf, u32, Vec<u8>)> {
        let dur = self.elapsed_secs().max(1);
        let bars = self.live_bars();
        self.started_at = None;
        #[cfg(target_os = "android")]
        {
            let ok_stop = crate::android_bridge::android_record_stop();
            let path = self.output_path.take()?;
            let ok_len = std::fs::metadata(&path)
                .map(|m| m.len() > 128)
                .unwrap_or(false);
            if ok_stop && ok_len {
                Some((path, dur, bars))
            } else {
                let _ = std::fs::remove_file(&path);
                None
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(mut ch) = self.child.take() {
                if let Some(mut stdin) = ch.stdin.take() {
                    use std::io::Write;
                    let _ = stdin.write_all(b"q\n");
                    let _ = stdin.flush();
                }
                for _ in 0..24 {
                    if matches!(ch.try_wait(), Ok(Some(_))) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(35));
                }
                if matches!(ch.try_wait(), Ok(None)) {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
            }
            let path = self.output_path.take()?;
            let ok = std::fs::metadata(&path)
                .map(|m| m.len() > 128)
                .unwrap_or(false);
            if ok {
                Some((path, dur, bars))
            } else {
                let _ = std::fs::remove_file(&path);
                None
            }
        }
    }

    pub fn cancel(&mut self) {
        self.started_at = None;
        #[cfg(target_os = "android")]
        {
            crate::android_bridge::android_record_cancel();
            if let Some(path) = self.output_path.take() {
                let _ = std::fs::remove_file(path);
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(mut ch) = self.child.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            if let Some(path) = self.output_path.take() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

impl Drop for VoiceRecorder {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Opens a native OS file picker on a background thread and returns the selected path.
pub fn pick_file_async() -> mpsc::Receiver<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel();
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_pick_file(tx);
        return rx;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-file-picker".to_owned())
            .spawn(move || {
                let picked = run_native_file_picker();
                let _ = tx.send(picked);
            });
        rx
    }
}

#[cfg(not(target_os = "android"))]
fn run_native_file_picker() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // Prefer kdialog on KDE, zenity on GTK/GNOME
        let is_kde = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.to_ascii_lowercase().contains("kde"))
            .unwrap_or(false);
        let order: &[(&str, &[&str])] = if is_kde {
            &[
                ("kdialog", &["--getopenfilename", ".", "All files (*)"]),
                (
                    "zenity",
                    &["--file-selection", "--title=Attach photo or file"],
                ),
            ]
        } else {
            &[
                (
                    "zenity",
                    &["--file-selection", "--title=Attach photo or file"],
                ),
                ("kdialog", &["--getopenfilename", ".", "All files (*)"]),
            ]
        };
        for (bin, args) in order {
            if let Ok(out) = std::process::Command::new(bin).args(*args).output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                    if !s.is_empty() {
                        return Some(PathBuf::from(s));
                    }
                }
                return None;
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .args([
                "-e",
                "POSIX path of (choose file with prompt \"Attach photo or file\")",
            ])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; \
                  $f = New-Object System.Windows.Forms.OpenFileDialog; \
                  $f.Title = 'Attach photo or file'; \
                  if ($f.ShowDialog() -eq 'OK') { Write-Output $f.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", ps])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
}

/// Attempts to read an image (screenshot or copied picture) from the desktop clipboard
/// and encode it to PNG bytes.
pub fn read_clipboard_image_png() -> Option<Vec<u8>> {
    #[cfg(target_os = "android")]
    {
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cb = arboard::Clipboard::new().ok()?;
        let img = cb.get_image().ok()?;
        if img.width == 0 || img.height == 0 {
            return None;
        }
        let rgba = image::RgbaImage::from_raw(
            img.width as u32,
            img.height as u32,
            img.bytes.into_owned(),
        )?;
        let mut buf = std::io::Cursor::new(Vec::new());
        rgba.write_to(&mut buf, image::ImageFormat::Png).ok()?;
        Some(buf.into_inner())
    }
}

pub fn read_clipboard_text() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::read_from_clipboard()
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cb = arboard::Clipboard::new().ok()?;
        cb.get_text().ok().filter(|s| !s.is_empty())
    }
}

/// Returns true if a file extension represents an executable/script that should never be
/// auto-executed when opened from an untrusted chat attachment.
pub fn is_dangerous_executable_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "exe"
            | "bat"
            | "cmd"
            | "com"
            | "scr"
            | "msi"
            | "ps1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "lnk"
            | "sh"
            | "bash"
            | "zsh"
            | "desktop"
            | "command"
            | "app"
            | "jar"
            | "apk"
            | "appimage"
    )
}

/// Opens a local file or folder in the operating system's default viewer.
/// Refuses to launch dangerous executable/script attachments directly.
pub fn open_local_file(path: &Path) {
    if path.is_file() && is_dangerous_executable_path(path) {
        return;
    }
    #[cfg(target_os = "android")]
    {
        let (mime, _) = classify_file(path);
        let _ = crate::android_bridge::android_open_local_file(&path.to_string_lossy(), &mime);
    }
    #[cfg(not(target_os = "android"))]
    {
        let p = path.to_string_lossy().to_string();
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open")
            .args(["--", &p])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open")
            .args(["--", &p])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("explorer.exe")
            .arg(&p)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Guesses MIME type and whether a file path is a supported raster image.
pub fn classify_file(path: &Path) -> (String, bool) {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => ("image/png".to_owned(), true),
        "jpg" | "jpeg" => ("image/jpeg".to_owned(), true),
        "webp" => ("image/webp".to_owned(), true),
        "gif" => ("image/gif".to_owned(), true),
        "pdf" => ("application/pdf".to_owned(), false),
        "txt" | "md" | "log" => ("text/plain".to_owned(), false),
        "zip" => ("application/zip".to_owned(), false),
        "mp4" | "m4v" => ("video/mp4".to_owned(), false),
        "webm" => ("video/webm".to_owned(), false),
        "mkv" => ("video/x-matroska".to_owned(), false),
        "mov" => ("video/quicktime".to_owned(), false),
        "3gp" => ("video/3gpp".to_owned(), false),
        "mp3" => ("audio/mpeg".to_owned(), false),
        "m4a" | "aac" => ("audio/mp4".to_owned(), false),
        "wav" => ("audio/wav".to_owned(), false),
        "ogg" | "opus" => ("audio/ogg".to_owned(), false),
        "doc" | "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_owned(),
            false,
        ),
        "xls" | "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            false,
        ),
        _ => ("application/octet-stream".to_owned(), false),
    }
}

/// Checks GitHub Releases (`bariscetinbc/onyxhub`) for a newer version in a background thread.
pub fn check_github_updates_async(
    current_version: &'static str,
) -> mpsc::Receiver<UpdateCheckState> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("obsidian-update-check".to_owned())
        .spawn(move || {
            let state = fetch_latest_github_release(current_version);
            let _ = tx.send(state);
        });
    rx
}

fn fetch_latest_github_release(current_version: &str) -> UpdateCheckState {
    let url = "https://api.github.com/repos/bariscetinbc/onyxhub/releases/latest";
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build();
    let agent: ureq::Agent = config.into();
    let resp = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", &format!("ObsidianChat/{current_version}"))
        .call();
    let mut response = match resp {
        Ok(r) => r,
        Err(e) => return UpdateCheckState::Error(format!("Could not reach GitHub: {e}")),
    };
    let text = match response.body_mut().read_to_string() {
        Ok(t) => t,
        Err(e) => return UpdateCheckState::Error(format!("Invalid response: {e}")),
    };
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return UpdateCheckState::Error(format!("Could not parse release info: {e}")),
    };
    let latest_tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if latest_tag.is_empty() {
        return UpdateCheckState::Error("No releases found on GitHub.".to_owned());
    }
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/bariscetinbc/onyxhub/releases")
        .to_owned();
    let notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();

    if parse_semver(&latest_tag) > parse_semver(current_version) {
        let assets = json
            .get("assets")
            .and_then(|v| v.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let picked = pick_platform_release_asset(assets);
        UpdateCheckState::UpdateAvailable {
            latest_tag,
            release_url,
            notes,
            download_url: picked.as_ref().map(|(u, _)| u.clone()),
            asset_name: picked.map(|(_, n)| n),
        }
    } else {
        UpdateCheckState::UpToDate { latest_tag }
    }
}

/// Picks the best GitHub release installer/archive asset `(browser_download_url, name)`
/// for the current platform.
pub fn pick_platform_release_asset(assets: &[serde_json::Value]) -> Option<(String, String)> {
    let preferred_suffixes: &[&str] = if cfg!(target_os = "android") {
        &["-android-arm64.apk", ".apk"]
    } else if cfg!(target_os = "windows") {
        &["-windows-x86_64.zip", "-windows-x86_64.exe", "-windows.zip"]
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            &["-macos-arm64.tar.gz", "-macos-x86_64.tar.gz"]
        } else {
            &["-macos-x86_64.tar.gz", "-macos-arm64.tar.gz"]
        }
    } else if cfg!(target_arch = "aarch64") {
        &[
            "-linux-arm64.AppImage",
            "-linux-aarch64.AppImage",
            "-linux-arm64.deb",
            "-linux-arm64.tar.gz",
            "-linux-aarch64.tar.gz",
        ]
    } else {
        &[
            "-linux-x86_64.AppImage",
            "-linux-amd64.deb",
            "-linux-x86_64.tar.gz",
        ]
    };

    for suffix in preferred_suffixes {
        let suffix_lc = suffix.to_ascii_lowercase();
        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if name.to_ascii_lowercase().ends_with(&suffix_lc)
                && url.starts_with("https://github.com/bariscetinbc/onyxhub/releases/download/")
            {
                return Some((url.to_owned(), name.to_owned()));
            }
        }
    }
    None
}

/// Downloads a GitHub release asset to `dest_path` asynchronously (150 MB cap, atomic rename).
pub fn download_release_asset_async(
    url: String,
    dest_path: PathBuf,
) -> mpsc::Receiver<Result<PathBuf, String>> {
    const MAX_BYTES: u64 = 150 * 1024 * 1024;
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("onyxhub-update-dl".to_owned())
        .spawn(move || {
            let res = (|| -> Result<PathBuf, String> {
                if !url.starts_with("https://github.com/bariscetinbc/onyxhub/releases/download/") {
                    return Err("Refusing untrusted update URL.".to_owned());
                }
                if let Some(parent) = dest_path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Could not prepare update folder: {e}"))?;
                }
                let config = ureq::Agent::config_builder()
                    .https_only(true)
                    .max_redirects(5)
                    .timeout_global(Some(std::time::Duration::from_secs(120)))
                    .build();
                let agent: ureq::Agent = config.into();
                // Fetch optional SHA256SUMS.txt published alongside the release to verify integrity.
                let expected_sha256: Option<String> = url.rsplit_once('/').and_then(|(base, asset_name)| {
                    let sums_url = format!("{base}/SHA256SUMS.txt");
                    let mut sums_resp = agent
                        .get(&sums_url)
                        .header("User-Agent", "OnyxHub-Updater")
                        .call()
                        .ok()?;
                    let text = sums_resp.body_mut().read_to_string().ok()?;
                    for line in text.lines() {
                        let mut parts = line.split_whitespace();
                        let hash = parts.next()?.trim();
                        let fname = parts.next()?.trim().trim_start_matches('*');
                        if fname == asset_name
                            && hash.len() == 64
                            && hash.chars().all(|c| c.is_ascii_hexdigit())
                        {
                            return Some(hash.to_ascii_lowercase());
                        }
                    }
                    None
                });
                let mut resp = agent
                    .get(&url)
                    .header("User-Agent", "OnyxHub-Updater")
                    .call()
                    .map_err(|e| format!("Download failed: {e}"))?;
                let mut part_os = dest_path.as_os_str().to_os_string();
                part_os.push(".part");
                let part_path = PathBuf::from(part_os);
                let write_res: Result<(), String> = (|| {
                    use std::io::{Read, Write};
                    let mut out = std::fs::File::create(&part_path)
                        .map_err(|e| format!("Could not create temp update file: {e}"))?;
                    let mut reader = resp.body_mut().as_reader().take(MAX_BYTES + 1);
                    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
                    let mut buf = [0u8; 32768];
                    let mut total = 0usize;
                    loop {
                        let n = reader
                            .read(&mut buf)
                            .map_err(|e| format!("Read error during update download: {e}"))?;
                        if n == 0 {
                            break;
                        }
                        total += n;
                        if total > MAX_BYTES as usize {
                            return Err("Downloaded update exceeded 150 MB size limit.".to_owned());
                        }
                        hasher.update(&buf[..n]);
                        out.write_all(&buf[..n])
                            .map_err(|e| format!("Write error saving update: {e}"))?;
                    }
                    if total < 1024 {
                        return Err("Downloaded update file was unexpectedly empty.".to_owned());
                    }
                    if let Some(expected) = expected_sha256 {
                        let digest = hasher.finish();
                        let mut actual = String::with_capacity(64);
                        for b in digest.as_ref() {
                            use std::fmt::Write as _;
                            let _ = write!(&mut actual, "{b:02x}");
                        }
                        if actual != expected {
                            return Err(
                                "Update integrity check failed (SHA-256 checksum mismatch)."
                                    .to_owned(),
                            );
                        }
                    }
                    let _ = out.sync_all();
                    Ok(())
                })();
                if let Err(err) = write_res {
                    let _ = std::fs::remove_file(&part_path);
                    return Err(err);
                }
                if let Err(e) = std::fs::rename(&part_path, &dest_path) {
                    let _ = std::fs::remove_file(&part_path);
                    return Err(format!("Could not finalize update file: {e}"));
                }
                #[cfg(target_os = "linux")]
                if dest_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.ends_with(".AppImage"))
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(
                        &dest_path,
                        std::fs::Permissions::from_mode(0o755),
                    );
                }
                Ok(dest_path)
            })();
            let _ = tx.send(res);
        });
    rx
}

fn parse_semver(raw: &str) -> (u32, u32, u32) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean
        .split(['.', '-'])
        .filter_map(|s| s.parse::<u32>().ok());
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// Builds a crisp 32x32 RGBA faceted Obsidian Chat crystal gem icon (with optional unread dot).
#[cfg(not(target_os = "android"))]
fn build_tray_rgba(size: u32, has_unread: bool) -> Vec<u8> {
    crate::theme::render_obsidian_gem_rgba(size, has_unread)
}

// ---------- System Tray Implementation ----------

#[cfg(target_os = "linux")]
mod tray_imp {
    use super::{TrayAction, build_tray_rgba};
    use std::sync::mpsc;

    struct ObsidianLinuxTray {
        tx: mpsc::Sender<TrayAction>,
        unread: usize,
        dnd: bool,
    }

    impl ksni::Tray for ObsidianLinuxTray {
        fn id(&self) -> String {
            "obsidian-chat".to_owned()
        }

        fn title(&self) -> String {
            if self.unread > 0 {
                format!("OnyxHub ({} unread)", self.unread)
            } else {
                "OnyxHub".to_owned()
            }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let mut icons = Vec::with_capacity(2);
            for size in [32u32, 64u32] {
                let rgba = build_tray_rgba(size, self.unread > 0);
                // ksni expects ARGB32 in network byte order (A, R, G, B)
                let mut argb = Vec::with_capacity(rgba.len());
                for px in rgba.as_chunks::<4>().0 {
                    argb.push(px[3]);
                    argb.push(px[0]);
                    argb.push(px[1]);
                    argb.push(px[2]);
                }
                icons.push(ksni::Icon {
                    width: size as i32,
                    height: size as i32,
                    data: argb,
                });
            }
            icons
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.send(TrayAction::ShowWindow);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::*;
            vec![
                StandardItem {
                    label: "Show OnyxHub".to_owned(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::ShowWindow);
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "Do Not Disturb".to_owned(),
                    checked: self.dnd,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::ToggleDnd);
                    }),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: "Quit OnyxHub".to_owned(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub struct TrayManager {
        handle: ksni::Handle<ObsidianLinuxTray>,
        rx: mpsc::Receiver<TrayAction>,
        last_unread: usize,
        last_dnd: bool,
    }

    impl TrayManager {
        pub fn start() -> Self {
            let (tx, rx) = mpsc::channel();
            let tray = ObsidianLinuxTray {
                tx,
                unread: 0,
                dnd: false,
            };
            let service = ksni::TrayService::new(tray);
            let handle = service.handle();
            service.spawn();
            Self {
                handle,
                rx,
                last_unread: 0,
                last_dnd: false,
            }
        }

        pub fn update(&mut self, unread: usize, dnd: bool) {
            if unread == self.last_unread && dnd == self.last_dnd {
                return;
            }
            self.last_unread = unread;
            self.last_dnd = dnd;
            self.handle.update(move |t| {
                t.unread = unread;
                t.dnd = dnd;
            });
        }

        pub fn poll(&self) -> Vec<TrayAction> {
            let mut out = Vec::new();
            while let Ok(a) = self.rx.try_recv() {
                out.push(a);
            }
            out
        }
    }

    impl Drop for TrayManager {
        fn drop(&mut self) {
            self.handle.shutdown();
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod tray_imp {
    use super::{TrayAction, build_tray_rgba};
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct TrayManager {
        tray: Option<TrayIcon>,
        show_id: MenuId,
        dnd_id: MenuId,
        quit_id: MenuId,
        last_unread: usize,
    }

    impl TrayManager {
        pub fn start() -> Self {
            let menu = Menu::new();
            let show_item = MenuItem::new("Show OnyxHub", true, None);
            let dnd_item = MenuItem::new("Toggle Do Not Disturb", true, None);
            let quit_item = MenuItem::new("Quit OnyxHub", true, None);
            let show_id = show_item.id().clone();
            let dnd_id = dnd_item.id().clone();
            let quit_id = quit_item.id().clone();
            let _ = menu.append(&show_item);
            let _ = menu.append(&dnd_item);
            let _ = menu.append(&quit_item);

            let rgba = build_tray_rgba(32, false);
            let tray = Icon::from_rgba(rgba, 32, 32).ok().and_then(|icon| {
                TrayIconBuilder::new()
                    .with_tooltip("OnyxHub")
                    .with_menu(Box::new(menu))
                    .with_icon(icon)
                    .build()
                    .ok()
            });
            Self {
                tray,
                show_id,
                dnd_id,
                quit_id,
                last_unread: 0,
            }
        }

        pub fn update(&mut self, unread: usize, _dnd: bool) {
            if unread == self.last_unread {
                return;
            }
            self.last_unread = unread;
            if let Some(t) = &self.tray {
                let tip = if unread > 0 {
                    format!("OnyxHub ({unread} unread)")
                } else {
                    "OnyxHub".to_owned()
                };
                let _ = t.set_tooltip(Some(&tip));
                let rgba = build_tray_rgba(32, unread > 0);
                if let Ok(icon) = Icon::from_rgba(rgba, 32, 32) {
                    let _ = t.set_icon(Some(icon));
                }
            }
        }

        pub fn poll(&self) -> Vec<TrayAction> {
            let mut out = Vec::new();
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == self.show_id {
                    out.push(TrayAction::ShowWindow);
                } else if ev.id == self.dnd_id {
                    out.push(TrayAction::ToggleDnd);
                } else if ev.id == self.quit_id {
                    out.push(TrayAction::Quit);
                }
            }
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if matches!(
                    ev,
                    TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }
                ) {
                    out.push(TrayAction::ShowWindow);
                }
            }
            out
        }
    }
}

#[cfg(target_os = "android")]
mod tray_imp {
    use super::TrayAction;

    pub struct TrayManager;

    impl TrayManager {
        pub fn start() -> Self {
            Self
        }
        pub fn update(&mut self, _unread: usize, _dnd: bool) {}
        pub fn poll(&self) -> Vec<TrayAction> {
            Vec::new()
        }
    }
}

pub use tray_imp::TrayManager;

#[derive(Clone, Debug)]
pub struct LinkPreview {
    pub url: String,
    pub domain: String,
    pub title: String,
    pub description: Option<String>,
}

fn extract_domain(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn extract_meta_content(html: &str, key: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let needle = key.to_ascii_lowercase();
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("<meta") {
        let tag_start = search_from + rel;
        let Some(tag_end_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel + 1;
        let tag_l = &lower[tag_start..tag_end];
        let tag_orig = &html[tag_start..tag_end];
        if tag_l.contains(&needle) {
            if let Some(c_pos) = tag_l.find("content=") {
                let after = &tag_orig[c_pos + 8..];
                let quote = after.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let inner = &after[1..];
                    if let Some(end_q) = inner.find(quote) {
                        let val = decode_html_entities(inner[..end_q].trim());
                        if !val.is_empty() {
                            return Some(val);
                        }
                    }
                }
            }
        }
        search_from = tag_end;
    }
    None
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title>")? + open_end;
    let raw = html[open_end..close].trim();
    let cleaned = decode_html_entities(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
    (!cleaned.is_empty()).then_some(cleaned)
}

fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let octets = v4.octets();
            let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || is_cgnat
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(std::net::IpAddr::V4(mapped));
            }
            let seg = v6.segments();
            let is_ula = (seg[0] & 0xfe00) == 0xfc00;
            let is_link_local = (seg[0] & 0xffc0) == 0xfe80;
            v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || is_ula || is_link_local
        }
    }
}

/// Validates that a URL targets a public HTTP(S) host and blocks loopback/LAN/metadata SSRF targets.
pub fn is_safe_public_url(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let (default_port, after_scheme) = if let Some(r) = url.strip_prefix("https://") {
        (443u16, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (80u16, r)
    } else {
        return false;
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((v6_host, after_bracket)) = rest.split_once(']') else {
            return false;
        };
        let port = if let Some(p_str) = after_bracket.strip_prefix(':') {
            let Ok(p) = p_str.parse::<u16>() else {
                return false;
            };
            p
        } else if after_bracket.is_empty() {
            default_port
        } else {
            return false;
        };
        (v6_host, port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let Ok(p) = p_str.parse::<u16>() else {
            return false;
        };
        (h, p)
    } else {
        (authority, default_port)
    };
    let host_lc = host.trim_end_matches('.').to_ascii_lowercase();
    if host_lc.is_empty()
        || host_lc == "localhost"
        || host_lc.ends_with(".localhost")
        || host_lc.ends_with(".local")
        || host_lc.ends_with(".internal")
        || host_lc.ends_with(".home.arpa")
    {
        return false;
    }
    if let Ok(ip) = host_lc.parse::<std::net::IpAddr>() {
        return !is_forbidden_ip(ip);
    }
    if !host_lc.contains('.') {
        return false;
    }
    use std::net::ToSocketAddrs;
    if let Ok(addrs) = (host_lc.as_str(), port).to_socket_addrs() {
        let mut saw_any = false;
        for addr in addrs {
            saw_any = true;
            if is_forbidden_ip(addr.ip()) {
                return false;
            }
        }
        return saw_any;
    }
    false
}

#[cfg(not(target_os = "android"))]
pub fn set_start_on_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| "Could not determine config directory".to_owned())?;
        let dir = base.join("autostart");
        let file = dir.join("obsidian-chat.desktop");
        if !enabled {
            if file.exists() {
                std::fs::remove_file(&file)
                    .map_err(|e| format!("Could not remove autostart entry: {e}"))?;
            }
            return Ok(());
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not create autostart folder: {e}"))?;
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not locate OnyxHub executable: {e}"))?;
        let exe_escaped = exe.to_string_lossy().replace('"', "\\\"");
        let desktop = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=OnyxHub\n\
             Comment=OnyxHub Multi-Account Messaging\n\
             Exec=\"{exe_escaped}\" --background\n\
             Icon=obsidian-chat\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        );
        std::fs::write(&file, desktop)
            .map_err(|e| format!("Could not write autostart entry: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "Could not determine HOME directory".to_owned())?;
        let dir = home.join("Library").join("LaunchAgents");
        let file = dir.join("org.obsidianchat.app.plist");
        if !enabled {
            if file.exists() {
                std::fs::remove_file(&file)
                    .map_err(|e| format!("Could not remove LaunchAgent: {e}"))?;
            }
            return Ok(());
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not create LaunchAgents folder: {e}"))?;
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not locate OnyxHub executable: {e}"))?;
        let exe_xml = exe
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict>\n\
             <key>Label</key><string>org.obsidianchat.app</string>\n\
             <key>ProgramArguments</key><array><string>{exe_xml}</string><string>--background</string></array>\n\
             <key>RunAtLoad</key><true/>\n\
             </dict></plist>\n"
        );
        std::fs::write(&file, plist).map_err(|e| format!("Could not write LaunchAgent: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        if !enabled {
            let status = std::process::Command::new("reg")
                .args(["delete", key, "/v", "ObsidianChat", "/f"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map_err(|e| format!("Failed to update startup registry: {e}"))?;
            if !status.success() {
                return Ok(());
            }
            return Ok(());
        }
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not locate OnyxHub executable: {e}"))?;
        let quoted = format!("\"{}\" --background", exe.to_string_lossy());
        let status = std::process::Command::new("reg")
            .args([
                "add",
                key,
                "/v",
                "ObsidianChat",
                "/t",
                "REG_SZ",
                "/d",
                &quoted,
                "/f",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("Failed to write startup registry: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Windows startup registration returned an error".to_owned())
        }
    }
}

#[cfg(target_os = "android")]
#[allow(dead_code)]
pub fn set_start_on_login(_enabled: bool) -> Result<(), String> {
    Ok(())
}

/// Fetches a lightweight OpenGraph / HTML title preview for a shared URL (safe 3s timeout, 96KB cap).
pub fn fetch_link_preview_sync(url: &str) -> Option<LinkPreview> {
    if !is_safe_public_url(url) {
        return None;
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(3)))
        .max_redirects(0)
        .build();
    let agent: ureq::Agent = config.into();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (compatible; ObsidianChat/1.5)")
        .header("Accept", "text/html,application/xhtml+xml")
        .call()
        .ok()?;
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ctype.is_empty() && !ctype.to_ascii_lowercase().contains("html") {
        return None;
    }
    use std::io::Read;
    let mut buf = Vec::with_capacity(16384);
    let _ = resp
        .body_mut()
        .as_reader()
        .take(96 * 1024)
        .read_to_end(&mut buf);
    let html = String::from_utf8_lossy(&buf);
    let title = extract_meta_content(&html, "og:title")
        .or_else(|| extract_meta_content(&html, "twitter:title"))
        .or_else(|| extract_html_title(&html))?;
    let description = extract_meta_content(&html, "og:description")
        .or_else(|| extract_meta_content(&html, "name=\"description\""))
        .or_else(|| extract_meta_content(&html, "name='description'"))
        .map(|d| d.chars().take(140).collect());
    Some(LinkPreview {
        url: url.to_owned(),
        domain: extract_domain(url),
        title: title.chars().take(90).collect(),
        description,
    })
}

#[derive(Clone, Debug)]
pub struct GifSearchItem {
    pub title: String,
    pub preview_url: String,
    pub send_url: String,
    pub is_mp4: bool,
}

/// Extracts unique animated GIF items (WebP preview + MP4/GIF send URL) from Tenor HTML.
pub fn parse_tenor_html_gifs(html: &str) -> Vec<GifSearchItem> {
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Bucket {
        slug: String,
        webp: Option<String>,
        mp4: Option<String>,
        gif: Option<String>,
    }

    let mut buckets: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut rest = html;
    let prefix = "https://media.tenor.com/";

    while let Some(pos) = rest.find(prefix) {
        let after = &rest[pos..];
        let end = after
            .find(['"', '\'', '\\', '<', '>', ' ', '\t', '\r', '\n'])
            .unwrap_or(after.len());
        let url = &after[..end];
        rest = &after[end.max(prefix.len())..];

        let tail = &url[prefix.len()..];
        let Some((id_code, filename)) = tail.split_once('/') else {
            continue;
        };
        if filename.contains('/') || !id_code.is_ascii() || id_code.len() < 8 {
            continue;
        }
        let Some((slug, ext)) = filename.rsplit_once('.') else {
            continue;
        };
        let ext_lc = ext.to_ascii_lowercase();
        if !matches!(ext_lc.as_str(), "webp" | "mp4" | "gif") {
            continue;
        }
        let base_id = &id_code[..id_code.len().saturating_sub(5)];
        let key = format!("{base_id}/{slug}");
        if !buckets.contains_key(&key) {
            order.push(key.clone());
        }
        let entry = buckets.entry(key).or_insert_with(|| Bucket {
            slug: slug.to_owned(),
            ..Default::default()
        });
        match ext_lc.as_str() {
            "webp" if entry.webp.is_none() || id_code.ends_with("AAAA1") => {
                entry.webp = Some(url.to_owned());
            }
            "mp4" if entry.mp4.is_none() || id_code.ends_with("AAAP1") => {
                entry.mp4 = Some(url.to_owned());
            }
            "gif" if entry.gif.is_none() || id_code.ends_with("AAAAM") => {
                entry.gif = Some(url.to_owned());
            }
            _ => {}
        }
    }

    let mut out = Vec::new();
    for key in order {
        let Some(b) = buckets.remove(&key) else {
            continue;
        };
        let Some(preview_url) = b.webp.or_else(|| b.gif.clone()) else {
            continue;
        };
        let (send_url, is_mp4) = if let Some(mp4) = b.mp4 {
            (mp4, true)
        } else if let Some(gif) = b.gif {
            (gif, false)
        } else {
            continue;
        };
        let title = b.slug.replace('-', " ");
        out.push(GifSearchItem {
            title,
            preview_url,
            send_url,
            is_mp4,
        });
        if out.len() >= 18 {
            break;
        }
    }
    out
}

/// Fetches a Tenor media asset (`https://media.tenor.com/...` only) up to `max_bytes`.
pub fn fetch_tenor_media_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://media.tenor.com/")
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Invalid Tenor media URL".to_owned());
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .max_redirects(0)
        .build();
    let agent: ureq::Agent = config.into();
    let mut resp = agent
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (X11; Linux x86_64) ObsidianChat/1.5",
        )
        .call()
        .map_err(|e| format!("GIF download failed: {e}"))?;
    use std::io::Read;
    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("GIF download read error: {e}"))?;
    if buf.is_empty() {
        return Err("GIF download returned empty data".to_owned());
    }
    if (buf.len() as u64) > max_bytes {
        return Err("GIF exceeded size limit".to_owned());
    }
    Ok(buf)
}

/// Searches public GIFs on Tenor asynchronously on a background thread.
pub fn search_gifs_async(query: String) -> mpsc::Receiver<Result<Vec<GifSearchItem>, String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("obsidian-gif-search".to_owned())
        .spawn(move || {
            let slug: String = query
                .split_whitespace()
                .filter(|w| !w.is_empty())
                .map(percent_encode_utf8)
                .collect::<Vec<_>>()
                .join("-");
            let url = if slug.is_empty() {
                "https://tenor.com/".to_owned()
            } else {
                format!("https://tenor.com/search/{slug}-gifs")
            };
            let config = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(6)))
                .max_redirects(2)
                .build();
            let agent: ureq::Agent = config.into();
            let res = agent
                .get(&url)
                .header(
                    "User-Agent",
                    "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0",
                )
                .header("Accept", "text/html,application/xhtml+xml")
                .call()
                .map_err(|e| format!("GIF search failed: {e}"))
                .map(|mut resp| {
                    use std::io::Read;
                    let mut buf = Vec::with_capacity(64 * 1024);
                    let _ = resp
                        .body_mut()
                        .as_reader()
                        .take(512 * 1024)
                        .read_to_end(&mut buf);
                    let html = String::from_utf8_lossy(&buf);
                    parse_tenor_html_gifs(&html)
                });
            let _ = tx.send(res);
        });
    rx
}

pub const ENCRYPTED_BACKUP_MAGIC: &[u8; 16] = b"OBSIDIAN_ENC_V1\0";
pub const ENCRYPTED_BACKUP_MAGIC_V2: &[u8; 16] = b"OBSIDIAN_ENC_V2\0";
const PBKDF2_ITERATIONS_V1: std::num::NonZeroU32 =
    std::num::NonZeroU32::MIN.saturating_add(99_999);
const PBKDF2_ITERATIONS_V2: std::num::NonZeroU32 =
    std::num::NonZeroU32::MIN.saturating_add(599_999);

pub fn is_encrypted_backup(bytes: &[u8]) -> bool {
    bytes.len() >= 16
        && (&bytes[..16] == ENCRYPTED_BACKUP_MAGIC || &bytes[..16] == ENCRYPTED_BACKUP_MAGIC_V2)
}

pub fn encrypt_backup_bytes(plaintext: &[u8], password: &str) -> Result<Vec<u8>, String> {
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    use ring::rand::{SecureRandom, SystemRandom};
    let password = password.trim();
    if password.is_empty() {
        return Err("Enter a non-empty backup password.".to_owned());
    }
    let rng = SystemRandom::new();
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rng.fill(&mut salt)
        .map_err(|_| "Could not generate random salt.".to_owned())?;
    rng.fill(&mut nonce_bytes)
        .map_err(|_| "Could not generate random nonce.".to_owned())?;

    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        PBKDF2_ITERATIONS_V2,
        &salt,
        password.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, &key)
        .map_err(|_| "Could not initialize AES-256-GCM key.".to_owned())?;
    let aead_key = LessSafeKey::new(unbound);

    let mut in_out = plaintext.to_vec();
    aead_key
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(ENCRYPTED_BACKUP_MAGIC_V2.as_slice()),
            &mut in_out,
        )
        .map_err(|_| "Could not encrypt backup.".to_owned())?;

    let mut out = Vec::with_capacity(16 + 16 + 12 + in_out.len());
    out.extend_from_slice(ENCRYPTED_BACKUP_MAGIC_V2);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&in_out);
    Ok(out)
}

pub fn decrypt_backup_bytes(blob: &[u8], password: &str) -> Result<Vec<u8>, String> {
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    if !is_encrypted_backup(blob) || blob.len() < 16 + 16 + 12 + 16 {
        return Err("Invalid encrypted backup header.".to_owned());
    }
    let password = password.trim();
    if password.is_empty() {
        return Err("Enter your backup password.".to_owned());
    }
    let (magic, iterations) = if &blob[..16] == ENCRYPTED_BACKUP_MAGIC_V2 {
        (ENCRYPTED_BACKUP_MAGIC_V2.as_slice(), PBKDF2_ITERATIONS_V2)
    } else {
        (ENCRYPTED_BACKUP_MAGIC.as_slice(), PBKDF2_ITERATIONS_V1)
    };
    let salt = &blob[16..32];
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes.copy_from_slice(&blob[32..44]);
    let mut buf = blob[44..].to_vec();

    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        password.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, &key)
        .map_err(|_| "Wrong password or corrupted backup file.".to_owned())?;
    let aead_key = LessSafeKey::new(unbound);
    let plain_len = aead_key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(magic),
            &mut buf,
        )
        .map_err(|_| "Wrong password or corrupted backup file.".to_owned())?
        .len();
    buf.truncate(plain_len);
    Ok(buf)
}

pub fn parse_maps_coords(input: &str) -> Option<(f64, f64)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let extract_pair = |s: &str| -> Option<(f64, f64)> {
        let mut parts = s.split(',');
        let a: f64 = parts.next()?.trim().parse().ok()?;
        let rest = parts.next()?.trim();
        let b_str: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '+' || *c == '.')
            .collect();
        let b: f64 = b_str.parse().ok()?;
        if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) {
            Some((a, b))
        } else {
            None
        }
    };
    if let Some(idx) = trimmed.find('@') {
        if let Some(p) = extract_pair(&trimmed[idx + 1..]) {
            return Some(p);
        }
    }
    for prefix in ["q=", "ll="] {
        if let Some(idx) = trimmed.find(prefix) {
            if let Some(p) = extract_pair(&trimmed[idx + prefix.len()..]) {
                return Some(p);
            }
        }
    }
    extract_pair(trimmed)
}

fn percent_encode_utf8(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

pub fn translate_text_async(
    text: String,
    target_lang: String,
) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("obsidian-translate".to_owned())
        .spawn(move || {
            let trimmed: String = text.trim().chars().take(480).collect();
            if trimmed.is_empty() {
                let _ = tx.send(Err("Nothing to translate.".to_owned()));
                return;
            }
            let lang: String = target_lang
                .trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .take(10)
                .collect();
            let lang = if lang.is_empty() {
                "en".to_owned()
            } else {
                lang
            };
            let url = format!(
                "https://api.mymemory.translated.net/get?q={}&langpair=Autodetect|{}",
                percent_encode_utf8(&trimmed),
                lang
            );
            let config = ureq::Agent::config_builder()
                .https_only(true)
                .timeout_global(Some(std::time::Duration::from_secs(8)))
                .build();
            let agent: ureq::Agent = config.into();
            let res = agent
                .get(&url)
                .header("User-Agent", "OnyxHub/2.0")
                .call()
                .map_err(|e| format!("Translation request failed: {e}"))
                .and_then(|mut resp| {
                    let body_str = resp
                        .body_mut()
                        .read_to_string()
                        .map_err(|e| format!("Could not read translation response: {e}"))?;
                    let val: serde_json::Value = serde_json::from_str(&body_str)
                        .map_err(|e| format!("Invalid translation JSON: {e}"))?;
                    if val
                        .get("responseStatus")
                        .and_then(|v| v.as_u64())
                        .is_some_and(|code| code != 200)
                    {
                        let details = val
                            .get("responseDetails")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Translation service returned an error.");
                        return Err(details.to_owned());
                    }
                    let translated = val
                        .get("responseData")
                        .and_then(|rd| rd.get("translatedText"))
                        .and_then(|v| v.as_str())
                        .map(decode_html_entities)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| {
                            !s.is_empty() && !s.to_ascii_uppercase().starts_with("MYMEMORY WARNING")
                        })
                        .ok_or_else(|| "No translation returned.".to_owned())?;
                    Ok(translated)
                });
            let _ = tx.send(res);
        });
    rx
}

pub fn transcribe_voice_async(
    audio_path: PathBuf,
    api_url: String,
    api_key: String,
) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("obsidian-transcribe".to_owned())
        .spawn(move || {
            #[cfg(not(target_os = "android"))]
            {
                let out_dir = crate::model::app_data_dir().join("transcripts");
                let _ = std::fs::create_dir_all(&out_dir);
                let out_stem = out_dir.join(format!("tr_{}", chrono::Utc::now().timestamp_millis()));
                let txt_candidate = out_stem.with_extension("txt");
                let in_str = audio_path.to_string_lossy().to_string();
                let out_str = out_stem.to_string_lossy().to_string();
                if let Ok(status) = std::process::Command::new("whisper-cli")
                    .args(["-f", &in_str, "-otxt", "-of", &out_str, "--no-timestamps"])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                {
                    let txt_res = if status.success() {
                        std::fs::read_to_string(&txt_candidate).ok()
                    } else {
                        None
                    };
                    let _ = std::fs::remove_file(&txt_candidate);
                    if let Some(txt) = txt_res {
                        let clean = txt.trim().to_owned();
                        if !clean.is_empty() {
                            let _ = tx.send(Ok(clean));
                            return;
                        }
                    }
                }
            }
            let endpoint = api_url.trim().to_owned();
            if endpoint.is_empty() {
                let msg = if cfg!(target_os = "android") {
                    "Set an HTTPS Whisper API URL in Settings → Privacy & Downloads to transcribe voice notes."
                } else {
                    "Install local whisper-cli or set an HTTPS Whisper API URL in Settings → Privacy & Downloads."
                };
                let _ = tx.send(Err(msg.to_owned()));
                return;
            }
            let is_local_http = endpoint.starts_with("http://127.0.0.1")
                || endpoint.starts_with("http://localhost")
                || endpoint.starts_with("http://[::1]");
            if !(endpoint.starts_with("https://") || is_local_http) {
                let _ = tx.send(Err(
                    "Whisper API URL must use HTTPS (or local http://127.0.0.1).".to_owned(),
                ));
                return;
            }
            let Ok(bytes) = std::fs::read(&audio_path) else {
                let _ = tx.send(Err("Audio file is not downloaded yet.".to_owned()));
                return;
            };
            let boundary = format!("----OnyxHubBoundary{}", chrono::Utc::now().timestamp_millis());
            let mut body: Vec<u8> = Vec::with_capacity(bytes.len() + 512);
            let raw_fname = audio_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("voice.ogg");
            let fname: String = raw_fname
                .chars()
                .filter(|c| !matches!(c, '"' | '\r' | '\n' | '\0' | '\\'))
                .collect();
            let fname = if fname.is_empty() {
                "voice.ogg".to_owned()
            } else {
                fname
            };
            let content_type = match audio_path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("m4a") | Some("mp4") => "audio/mp4",
                Some("mp3") => "audio/mpeg",
                Some("wav") => "audio/wav",
                _ => "audio/ogg",
            };
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{fname}\"\r\nContent-Type: {content_type}\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(&bytes);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            let config = ureq::Agent::config_builder()
                .max_redirects(0)
                .timeout_global(Some(std::time::Duration::from_secs(25)))
                .build();
            let agent: ureq::Agent = config.into();
            let mut req = agent
                .post(&endpoint)
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                );
            if !api_key.trim().is_empty() {
                req = req.header("Authorization", format!("Bearer {}", api_key.trim()));
            }
            let res = req
                .send(&body[..])
                .map_err(|e| format!("Transcription failed: {e}"))
                .and_then(|mut resp| {
                    let s = resp
                        .body_mut()
                        .read_to_string()
                        .map_err(|e| format!("Invalid response: {e}"))?;
                    let v: serde_json::Value = serde_json::from_str(&s)
                        .map_err(|e| format!("Invalid transcription JSON: {e}"))?;
                    v.get("text")
                        .and_then(|t| t.as_str())
                        .map(|t| t.trim().to_owned())
                        .filter(|t| !t.is_empty())
                        .ok_or_else(|| "Empty transcription returned.".to_owned())
                });
            let _ = tx.send(res);
        });
    rx
}

#[cfg(test)]
mod link_preview_tests {
    use super::*;

    #[test]
    fn extracts_og_and_title() {
        let html = r#"<html><head>
            <meta property="og:title" content="Obsidian Chat &amp; Notes">
            <meta property="og:description" content="Fast native messaging.">
            <title>Fallback</title>
        </head></html>"#;
        assert_eq!(
            extract_meta_content(html, "og:title").as_deref(),
            Some("Obsidian Chat & Notes")
        );
        assert_eq!(
            extract_meta_content(html, "og:description").as_deref(),
            Some("Fast native messaging.")
        );
        assert_eq!(extract_html_title(html).as_deref(), Some("Fallback"));
        assert_eq!(
            extract_domain("https://www.github.com/org/repo"),
            "github.com"
        );
    }

    #[test]
    fn blocks_ssrf_and_allows_public_urls() {
        assert!(!is_safe_public_url("http://127.0.0.1/a"));
        assert!(!is_safe_public_url("http://127.0.0.1?a.b"));
        assert!(!is_safe_public_url("http://169.254.169.254#a.b"));
        assert!(!is_safe_public_url("http://localhost:8080"));
        assert!(!is_safe_public_url("http://169.254.169.254/latest"));
        assert!(!is_safe_public_url("http://192.168.1.5/"));
        assert!(!is_safe_public_url("http://[::1]/"));
        assert!(!is_safe_public_url("https://user:pass@1.1.1.1/"));
        assert!(!is_safe_public_url("file:///etc/passwd"));
        assert!(is_safe_public_url("https://1.1.1.1/"));
        assert!(is_dangerous_executable_path(Path::new("/tmp/invoice.exe")));
        assert!(is_dangerous_executable_path(Path::new("/tmp/dropper.apk")));
        assert!(!is_dangerous_executable_path(Path::new("/tmp/video.mp4")));
    }

    #[test]
    fn parses_tenor_gifs_from_html() {
        let sample = r#"
            <img src="https://media.tenor.com/1S3s5iesWX0AAAA1/despierto-gato.webp">
            <video src="https://media.tenor.com/1S3s5iesWX0AAAP1/despierto-gato.mp4"></video>
            <img src="https://media.tenor.com/1S3s5iesWX0AAAAM/despierto-gato.gif">
        "#;
        let items = parse_tenor_html_gifs(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "despierto gato");
        assert!(items[0].is_mp4);
        assert!(items[0].preview_url.ends_with(".webp"));
        assert!(items[0].send_url.ends_with(".mp4"));
    }

    #[test]
    fn encrypted_backup_roundtrip_and_wrong_password() {
        let plain = br#"{"hello":"obsidian-2.0","count":42}"#;
        let blob = encrypt_backup_bytes(plain, "s3cr3t-pass").expect("encrypt");
        assert!(is_encrypted_backup(&blob));
        let recovered = decrypt_backup_bytes(&blob, "s3cr3t-pass").expect("decrypt");
        assert_eq!(recovered, plain);
        assert!(decrypt_backup_bytes(&blob, "wrong-pass").is_err());
    }

    #[test]
    fn parse_maps_coords_variants() {
        assert_eq!(
            parse_maps_coords("41.0082, 28.9784"),
            Some((41.0082, 28.9784))
        );
        assert_eq!(
            parse_maps_coords("https://www.google.com/maps/@40.7128,-74.0060,15z"),
            Some((40.7128, -74.006))
        );
        assert_eq!(
            parse_maps_coords("https://maps.google.com/?q=51.5074,-0.1278"),
            Some((51.5074, -0.1278))
        );
        assert_eq!(parse_maps_coords("999.0, 20.0"), None);
    }

    #[test]
    fn picks_platform_release_asset_correctly() {
        let base = "https://github.com/bariscetinbc/onyxhub/releases/download/v2.5.0";
        let assets = vec![
            serde_json::json!({
                "name": "onyxhub-v2.5.0-linux-x86_64.tar.gz",
                "browser_download_url": format!("{base}/onyxhub-v2.5.0-linux-x86_64.tar.gz")
            }),
            serde_json::json!({
                "name": "onyxhub-v2.5.0-linux-x86_64.AppImage",
                "browser_download_url": format!("{base}/onyxhub-v2.5.0-linux-x86_64.AppImage")
            }),
            serde_json::json!({
                "name": "onyxhub-v2.5.0-linux-arm64.AppImage",
                "browser_download_url": format!("{base}/onyxhub-v2.5.0-linux-arm64.AppImage")
            }),
            serde_json::json!({
                "name": "onyxhub-v2.5.0-android-arm64.apk",
                "browser_download_url": format!("{base}/onyxhub-v2.5.0-android-arm64.apk")
            }),
            serde_json::json!({
                "name": "onyxhub-v2.5.0-windows-x86_64.zip",
                "browser_download_url": format!("{base}/onyxhub-v2.5.0-windows-x86_64.zip")
            }),
        ];
        let picked = pick_platform_release_asset(&assets).expect("platform asset should match");
        assert!(picked.0.starts_with(base));
        assert!(!picked.1.is_empty());

        let untrusted = vec![serde_json::json!({
            "name": "onyxhub-v2.5.0-linux-x86_64.AppImage",
            "browser_download_url": "https://evil.example.com/OnyxHub.AppImage"
        })];
        assert!(pick_platform_release_asset(&untrusted).is_none());
    }

    #[test]
    fn generates_valid_send_pop_wav() {
        let wav = generate_send_pop_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let expected_samples = (22_050.0 * 0.085) as usize;
        assert_eq!(wav.len(), 44 + expected_samples * 2);
        let max_abs = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).abs())
            .max()
            .unwrap_or(0);
        assert!(max_abs > 1000, "generated send pop should not be silent");
    }

    #[test]
    fn generates_valid_incoming_chime_wav() {
        let wav = generate_incoming_chime_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let expected_samples = (22_050.0 * 0.120) as usize;
        assert_eq!(wav.len(), 44 + expected_samples * 2);
        let max_abs = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).abs())
            .max()
            .unwrap_or(0);
        assert!(max_abs > 1000, "generated incoming chime should not be silent");
    }
}
