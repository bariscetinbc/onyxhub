use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use chrono::TimeZone;

use crate::desktop_services::{
    AudioPlayer, DesktopNotificationHub, GifSearchItem, LinkPreview, NotificationReplyEvent,
    TrayManager, UpdateCheckState, UpdateDownloadState, VoiceRecorder, check_github_updates_async,
    classify_file, decrypt_backup_bytes, download_release_asset_async, encrypt_backup_bytes,
    fetch_link_preview_sync, fetch_tenor_media_bytes, is_encrypted_backup, parse_maps_coords,
    pick_file_async, play_notification_tone, read_clipboard_image_png, search_gifs_async,
    send_os_notification, transcribe_voice_async, translate_text_async,
};
#[cfg(not(target_os = "android"))]
use crate::desktop_services::{TrayAction, format_window_title, open_local_file};
use crate::live::{
    GroupAdminOp, JournalEvent, LiveChatSync, LiveCommand, LiveEvent, LiveLinkStatus, LiveManager,
    LiveMessageData, has_saved_session, live_journal_seq, load_live_journal, media_cache_path,
    prune_live_journal_up_to, purge_account_local_files, session_db_path,
};
use crate::model::{
    Account, AccountProvider, AppSettings, Chat, ChatFilter, DeliveryStatus, DocAttachment,
    DownloadItem, LogEntry, MainView, MediaDownloadSpec, MediaKind, Message, MessageReminder,
    MobileTab, NotificationTone, PersistedState, QuotedReply, ScheduledMessage, SettingsSection,
    SharedLocation, SharedPoll, StatusUpdate, ToastNotification, default_teams_url, initial_state,
    now_hhmm,
};
use crate::teams::{TeamsManager, TeamsStatus, normalize_teams_url};
use crate::theme::Palette;

pub type GifSendPayload = (u64, u64, Option<QuotedReply>, String, Vec<u8>, bool, Option<Vec<u8>>);
pub type MsgAsyncTextRx = (
    u64,
    u64,
    u64,
    std::sync::mpsc::Receiver<Result<String, String>>,
);
type PollVoteArgs = (String, String, String, Vec<u8>, Vec<String>);
pub type SenderDisplayCache = (
    (u64, usize, usize, usize, bool),
    Arc<HashMap<u64, (String, egui::Color32)>>,
);
#[derive(Clone, Debug)]
pub struct MessageReceiptInfo {
    pub status: DeliveryStatus,
    pub is_group: bool,
    pub is_voice: bool,
    pub expected_others: Option<usize>,
    pub played_rows: Vec<(String, Option<String>, Option<String>)>,
    pub read_rows: Vec<(String, Option<String>, Option<String>)>,
    pub delivered_rows: Vec<(String, Option<String>, Option<String>)>,
    pub direct_delivered_time: Option<String>,
    pub direct_read_time: Option<String>,
    pub direct_played_time: Option<String>,
    pub preview: String,
    pub timestamp: String,
}

#[derive(Clone, Debug, Default)]
pub struct AccountForm {
    pub open: bool,
    pub editing_id: Option<u64>,
    pub provider: AccountProvider,
    pub name: String,
    pub phone: String,
    pub teams_url: String,
    pub color_idx: usize,
    pub enabled: bool,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PhoneDialogState {
    pub open: bool,
    pub country_code: String,
    pub phone_number: String,
    pub initial_message: String,
}

#[derive(Clone, Debug)]
pub struct SyncedContactEntry {
    pub account_id: u64,
    pub jid: String,
    pub name: String,
    pub phone: String,
    pub existing_chat_id: Option<u64>,
    pub avatar_seed: u32,
}

#[derive(Clone, Debug, Default)]
pub struct HistoryFetchState {
    pub inflight_since: Option<Instant>,
    pub last_attempt_at: Option<Instant>,
    pub prev_msg_count: usize,
    pub auto_continue: bool,
    pub exhausted: bool,
    pub pages_loaded: u32,
}

pub const ACCOUNT_SWATCHES: &[[u8; 3]] = &[
    [0x22, 0xc5, 0x5e], // WhatsApp green
    [0x62, 0x64, 0xa7], // Teams indigo
    [0x29, 0xa9, 0xeb], // Telegram sky
    [0x58, 0x65, 0xf2], // Discord blurple
    [0x61, 0x1f, 0x69], // Slack aubergine
    [0x00, 0x84, 0xff], // Messenger / Google blue
    [0xe1, 0x30, 0x6c], // Instagram rose
    [0x00, 0xa8, 0x84], // Obsidian emerald
    [0xf5, 0x9e, 0x0b], // Amber
    [0xef, 0x44, 0x44], // Crimson
];

#[derive(Clone, Debug)]
pub struct PendingAttachment {
    pub bytes: Arc<Vec<u8>>,
    pub filename: String,
    pub mimetype: String,
    pub is_image: bool,
    pub preview_path: Option<String>,
}

struct ImageDecodeJob {
    is_avatar: bool,
    cache_key: String,
    decode_path: String,
}

struct DecodedImageResult {
    is_avatar: bool,
    cache_key: String,
    image: Option<egui::ColorImage>,
}

#[derive(Clone, Debug)]
pub struct LightboxGalleryItem {
    pub msg_id: u64,
    pub path: String,
    pub caption: String,
    pub sender: String,
    pub timestamp: String,
    pub is_video: bool,
    pub is_sticker: bool,
    pub wa_id: Option<String>,
    pub spec: Option<MediaDownloadSpec>,
    pub outgoing: bool,
    pub sender_jid: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LightboxState {
    pub account_id: u64,
    pub chat_id: u64,
    pub msg_id: u64,
    pub centered_msg_id: Option<u64>,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub last_scroll_at: f64,
    pub requested_wa_ids: HashSet<String>,
    pub swipe_offset: [f32; 2],
    pub swipe_axis: u8,
    pub swipe_velocity_x: f32,
    pub pinch_active: bool,
    pub pinch_cooldown_until: f64,
    pub cached_chat_jid: String,
    pub cached_items: Arc<Vec<LightboxGalleryItem>>,
    pub cached_sig: u64,
}

pub fn is_video_path(path: &str) -> bool {
    let Some(ext) = std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
    else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" | "3gp"
    )
}

pub fn is_message_video(m: &Message) -> bool {
    matches!(
        m.media_spec.as_ref().map(|s| s.kind),
        Some(MediaKind::Video)
    ) || m.media_path.as_deref().is_some_and(is_video_path)
        || m.media_caption
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case("video"))
}

pub fn is_gallery_media(m: &Message) -> bool {
    m.voice_note.is_none()
        && m.attachment.is_none()
        && (m.media_path.is_some()
            || m.media_caption.is_some()
            || matches!(
                m.media_spec.as_ref().map(|s| s.kind),
                Some(MediaKind::Image | MediaKind::Video | MediaKind::Sticker)
            ))
}

/// Resolves a renderable image path for a photo, sticker, or video.
/// For downloaded `.mp4` videos, looks up the sibling `_thumb_*.jpg` preview so
/// video thumbnails keep rendering in both chat bubbles and the media gallery.
pub fn preview_image_path_for_media(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    if is_video_path(path) {
        let p = std::path::Path::new(path);
        let fname = p.file_name()?.to_str()?;
        let thumb_name = fname.replacen("_full_", "_thumb_", 1);
        let thumb_path = p.with_file_name(thumb_name).with_extension("jpg");
        if thumb_path.is_file() {
            return Some(thumb_path.to_string_lossy().into_owned());
        }
        return None;
    }
    Some(path.to_owned())
}

pub type PendingReceipt = (Option<String>, Option<String>, DeliveryStatus, i64);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct DesiredNativeComposer {
    pub chat_id: u64,
    pub rect: egui::Rect,
    pub hint: String,
    pub font_size_dp: f32,
    pub text_argb: i32,
    pub hint_argb: i32,
    pub accent_argb: i32,
    pub enter_to_send: bool,
}

pub struct ObsidianApp {
    pub settings: AppSettings,
    pub accounts: Vec<Account>,
    pub active_account_id: u64,
    pub downloads: Vec<DownloadItem>,
    pub scheduled_messages: Vec<ScheduledMessage>,
    pub reminders: Vec<MessageReminder>,

    pub view: MainView,
    pub settings_section: SettingsSection,
    pub chat_filter: ChatFilter,
    pub chat_search: String,
    pub conv_search_open: bool,
    pub conv_search_query: String,
    pub conv_search_filter: crate::search::SearchFilterKind,
    pub conv_search_filter_only: bool,
    pub conv_search_match_idx: usize,
    pub conv_search_last_key: String,

    // Composer & interactive conversation state
    pub replying_to: Option<QuotedReply>,
    pub editing_message_id: Option<u64>,
    pub emoji_picker_open: bool,
    pub gif_picker_open: bool,
    pub gif_search_query: String,
    pub gif_results: Vec<GifSearchItem>,
    pub gif_thumb_paths: HashMap<String, String>,
    pub gif_loading: bool,
    pub gif_sending: bool,
    pub gif_search_rx: Option<std::sync::mpsc::Receiver<Result<Vec<GifSearchItem>, String>>>,
    pub gif_thumb_rx: Option<std::sync::mpsc::Receiver<(String, String)>>,
    pub gif_send_rx: Option<std::sync::mpsc::Receiver<Result<GifSendPayload, String>>>,
    pub attach_menu_open: bool,
    pub pending_attachment: Option<PendingAttachment>,
    pub attachment_preview_open: bool,
    pub attachment_caption: String,
    pub file_picker_rx: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    pub lightbox_image: Option<LightboxState>,
    pub pending_open_video_wa_id: Option<String>,
    pub playing_voice_id: Option<u64>,
    pub voice_progress: f32,
    pub voice_speed: f32,
    pub audio_player: AudioPlayer,
    pub voice_recorder: VoiceRecorder,
    pub recorded_voice_preview: Option<(PathBuf, u32, Vec<u8>)>,
    pub quick_replies_open: bool,
    pub new_snippet_shortcut: String,
    pub new_snippet_text: String,
    pub schedule_picker_open: bool,
    pub schedule_custom_time: String,
    pub starred_view_open: bool,
    pub starred_query: String,
    pub unified_inbox_open: bool,
    pub active_custom_folder: Option<String>,
    pub folder_creator_open: bool,
    pub new_folder_input: String,
    pub format_bar_open: bool,
    pub multi_select_mode: bool,
    pub selected_msg_ids: HashSet<u64>,
    pub multi_forward_msgs: Vec<u64>,
    pub backup_restore_rx: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    pub wallpaper_picker_rx: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    wallpaper_picker_target: Option<u64>,
    pub link_previews: HashMap<String, Option<LinkPreview>>,
    link_preview_lru: HashMap<String, u64>,
    link_preview_inflight: HashSet<String>,
    link_preview_tx: Option<std::sync::mpsc::Sender<(String, Option<LinkPreview>)>>,
    link_preview_rx: Option<std::sync::mpsc::Receiver<(String, Option<LinkPreview>)>>,
    recent_self_reactions: Vec<(String, String, Instant)>,

    // Global Ctrl+K quick switcher & automatic GitHub update checker
    pub quick_switcher_open: bool,
    pub quick_switcher_query: String,
    pub quick_switcher_selected: usize,
    pub quick_switcher_tab: usize,
    pub focus_mode: bool,
    pub focus_saved_layout: Option<(bool, bool)>,
    pub scheduled_modal_open: bool,
    pub scroll_to_msg_id: Option<u64>,
    pub highlight_msg: Option<(u64, Instant)>,
    pub update_state: UpdateCheckState,
    pub update_rx: Option<std::sync::mpsc::Receiver<UpdateCheckState>>,
    pub update_download_state: UpdateDownloadState,
    pub update_download_rx: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    pub update_notify_up_to_date: bool,
    pub update_banner_dismissed: bool,
    pub pending_incoming_share: Option<crate::android_bridge::IncomingShare>,
    pub share_picker_query: String,
    pub biometric_auto_prompted: bool,
    pub contact_info_gallery_query: String,
    away_replied_chats: HashMap<(u64, u64), Instant>,

    // Desktop system tray & background mode
    pub tray: Option<TrayManager>,
    pub notif_hub: Option<DesktopNotificationHub>,
    pub force_quit: bool,
    pub start_hidden_to_tray: bool,
    pub window_focused: bool,
    pub last_window_title: String,

    // Live WhatsApp engine (ZapFast native whatsapp-rust protocol, per-account isolated sessions)
    pub live: Option<LiveManager>,
    pub link_statuses: HashMap<u64, LiveLinkStatus>,
    pub sync_progress: HashMap<u64, u32>,
    pub pending_receipts: HashMap<(u64, String), Vec<PendingReceipt>>,
    pub history_repaired_chats: HashSet<(u64, String)>,
    pub history_repair_inflight: HashSet<(u64, String)>,
    pub missed_recovery_done: HashSet<u64>,
    pub message_info_target: Option<(u64, u64)>,
    pub forward_target: Option<(u64, u64)>,
    pub forward_query: String,
    pub link_modal_account_id: Option<u64>,
    pub pair_phone_input: String,
    pub pair_use_phone_mode: bool,
    pub pending_pair_phone: HashMap<u64, String>,
    pub pairing_keepalive_until: Option<Instant>,
    pub mobile_show_conversation: bool,
    pub mobile_tab: MobileTab,
    pub mobile_inbox_account: Option<u64>,
    pub mobile_settings_in_detail: bool,
    pub mobile_msg_sheet: Option<(u64, u64)>,
    pub mobile_chat_sheet: Option<(u64, u64)>,
    pub mobile_search_open: bool,
    pub mobile_long_press: Option<(u64, Instant, egui::Pos2)>,
    pub mobile_edge_swipe_start: Option<egui::Pos2>,
    pub dragging_account_id: Option<u64>,
    pub dragging_account_start_y: f32,
    pub dragging_favorite: Option<(u64, u64)>,
    pub dragging_favorite_start_x: f32,

    // v2.0 features: split screen, polls, location, stickers, group admin, status, encrypted backups, AI helpers
    pub split_pane: Option<(u64, u64)>,
    pub split_pane_draft: String,
    pub poll_modal_open: bool,
    pub poll_question_input: String,
    pub poll_options_input: String,
    pub poll_multi_select: bool,
    pub location_modal_open: bool,
    pub location_lat_input: String,
    pub location_lon_input: String,
    pub location_name_input: String,
    pub location_address_input: String,
    pub location_maps_url_input: String,
    pub new_group_modal_open: bool,
    pub new_group_name_input: String,
    pub new_group_members_input: String,
    pub status_modal_open: bool,
    pub status_compose_input: String,
    pub status_bg_index: usize,
    pub emoji_picker_tab: usize,
    pub emoji_search_query: String,
    pub emoji_category_idx: usize,
    pub emoji_react_target_msg: Option<u64>,
    pub open_chat_unread_divider: Option<(u64, u64, usize)>,
    pub force_scroll_to_bottom_chat: Option<u64>,
    pub backup_password_input: String,
    pub backup_restore_password_input: String,
    pub pending_encrypted_backup_path: Option<PathBuf>,
    pub group_edit_name_input: String,
    pub group_edit_desc_input: String,
    pub group_add_member_input: String,
    pub requested_group_names: HashSet<(u64, String)>,
    pub history_fetch_meta: HashMap<(u64, String), HistoryFetchState>,
    pub full_history_queue: VecDeque<(u64, u64)>,
    pub contacts_sync_inflight: HashSet<u64>,
    pub phone_dialog_tab: u8,
    pub contacts_search: String,
    pub server_read_receipts: HashMap<u64, bool>,
    pub server_read_receipt_sync_sent: HashSet<u64>,
    pub server_last_seen: HashMap<u64, bool>,
    pub server_last_seen_sync_sent: HashSet<u64>,
    pub composer_long_press: Option<(Instant, egui::Pos2)>,
    pub composer_action_bar_open: bool,
    pub desired_native_composer: Option<DesiredNativeComposer>,
    pub native_composer_acked: Option<(u64, u64, String)>,
    pub native_composer_height_px: i32,
    pub native_composer_focus_gen: u32,
    pub translate_rx: Option<MsgAsyncTextRx>,
    pub transcribe_rx: Option<MsgAsyncTextRx>,

    // Built-in embedded WebView manager (Teams, Telegram, Discord, Slack, Messenger, Instagram, etc.)
    pub teams: TeamsManager,
    pub desired_webview: Option<(u64, String, egui::Rect)>,
    pub webview_url_inputs: HashMap<u64, String>,

    // ZapZap panels & modals
    pub phone_dialog: PhoneDialogState,
    pub account_form: AccountForm,
    pub downloads_open: bool,
    pub shortcuts_open: bool,
    pub floating_monitor_open: bool,

    // App lock
    pub locked: bool,
    pub lock_pin_input: String,
    pub lock_error: Option<String>,
    pub lock_failed_attempts: u8,
    pub lock_cooldown_until: Option<Instant>,
    pub last_activity_at: Instant,
    journal_drained_seq: u64,

    // View & menu animation timestamps (seconds from egui input time)
    pub view_anim_start: f64,
    pub settings_anim_start: f64,
    pub account_anim_start: f64,
    pub chat_anim_start: f64,
    pub chat_slide_dir: f32,
    pub contact_info_open: bool,
    pub contact_info_tab: u8,
    pub avatar_textures: HashMap<String, Option<egui::TextureHandle>>,
    pub media_textures: HashMap<String, Option<egui::TextureHandle>>,
    avatar_lru: HashMap<String, u64>,
    media_lru: HashMap<String, u64>,
    cache_tick: u64,
    pub conv_row_heights_key: (u64, i32, i32, u8, bool),
    pub conv_row_heights: HashMap<u64, f32>,
    pub conv_sender_cache: Option<SenderDisplayCache>,
    img_req_tx: Option<std::sync::mpsc::Sender<ImageDecodeJob>>,
    img_res_rx: Option<std::sync::mpsc::Receiver<DecodedImageResult>>,
    pub img_inflight: HashSet<(bool, String)>,
    pub media_auto_inflight: HashSet<(u64, String)>,
    pub media_auto_failed_at: HashMap<(u64, String), (Instant, u8)>,

    // Cached theme/zoom so we don't rebuild egui visuals on every frame
    pub last_applied_palette_key: Option<(
        crate::theme::ThemeMode,
        crate::theme::AccentPreset,
        u16,
        bool,
        bool,
    )>,
    pub last_applied_zoom: f32,

    // Background async state saver (debounced, atomic write, zero UI stalls)
    save_tx: Option<std::sync::mpsc::Sender<(PathBuf, PersistedState, u64)>>,
    last_save_at: std::time::Instant,
    last_mute_sweep_at: std::time::Instant,

    // Toasts & Diagnostics
    pub toasts: Vec<ToastNotification>,
    pub logs: Vec<LogEntry>,
    pub next_id: u64,
    pub last_time_sec: f64,

    // Persistence & screenshot automation
    pub state_path: Option<PathBuf>,
    pub startup_load_rx: Option<std::sync::mpsc::Receiver<StartupLoadPayload>>,
    pub screenshot_path: Option<PathBuf>,
    pub screenshot_started: std::time::Instant,
    pub frames_drawn: u32,
    pub logic_ticks: u32,
    pub screenshot_requested: bool,
    pub screenshot_saved: Arc<AtomicBool>,
    pub dirty: bool,
}

pub struct StartupLoadPayload {
    persisted: PersistedState,
    healed_ids: bool,
    max_id: u64,
    replayed_journal: Vec<JournalEvent>,
    journal_seq: u64,
}

fn prepare_persisted_state(state_path: Option<&PathBuf>, is_screenshot: bool) -> StartupLoadPayload {
    let mut persisted = if let Some(p) = state_path {
        match std::fs::read_to_string(p) {
            Ok(raw) => match serde_json::from_str::<PersistedState>(&raw) {
                Ok(st) => st,
                Err(_) => {
                    let bak = p.with_extension(format!(
                        "json.corrupt.{}",
                        chrono::Utc::now().timestamp()
                    ));
                    let _ = std::fs::copy(p, &bak);
                    initial_state()
                }
            },
            Err(_) => initial_state(),
        }
    } else {
        initial_state()
    };
    if persisted.settings.app_lock_enabled
        && !persisted.settings.app_lock_pin.trim().is_empty()
        && !persisted.settings.app_lock_pin.starts_with("pbkdf2$")
    {
        persisted.settings.app_lock_pin =
            crate::model::hash_app_lock_pin(&persisted.settings.app_lock_pin);
    }

    // Compute the highest existing ID across all persisted entities so `alloc_id()`
    // NEVER collides after a restart, and self-heal any duplicate account IDs already
    // saved in state.json (which previously caused clicking one web app to open another).
    let mut max_id: u64 = 10_000;
    for acc in &persisted.accounts {
        max_id = max_id.max(acc.id);
        for chat in &acc.chats {
            max_id = max_id.max(chat.id);
            for msg in &chat.messages {
                max_id = max_id.max(msg.id);
            }
        }
    }
    for dl in &persisted.downloads {
        max_id = max_id.max(dl.id);
    }
    let mut healed_ids = false;
    let mut seen_acc_ids: HashSet<u64> = HashSet::new();
    for acc in &mut persisted.accounts {
        if !seen_acc_ids.insert(acc.id) {
            max_id += 1;
            acc.id = max_id;
            seen_acc_ids.insert(acc.id);
            healed_ids = true;
        }
        let mut seen_chat_ids: HashSet<u64> = HashSet::new();
        for chat in &mut acc.chats {
            if !seen_chat_ids.insert(chat.id) {
                max_id += 1;
                chat.id = max_id;
                seen_chat_ids.insert(chat.id);
                healed_ids = true;
            }
        }
    }

    // Ensure logged-out or unlinked WhatsApp accounts never keep stale chats on disk/screen
    for acc in &mut persisted.accounts {
        if acc.provider == AccountProvider::WhatsApp {
            if !has_saved_session(acc.id) {
                acc.chats.clear();
                acc.active_chat_id = None;
                acc.contact_names.clear();
                acc.lid_pn_map.clear();
                acc.live_synced = false;
                acc.phone = "Not linked".to_owned();
            } else if !acc.live_synced {
                acc.chats.retain(|c| c.wa_jid.is_some());
                if acc
                    .active_chat_id
                    .is_some_and(|id| !acc.chats.iter().any(|c| c.id == id))
                {
                    acc.active_chat_id = acc.chats.first().map(|c| c.id);
                }
            }
        }
        if acc.provider == AccountProvider::WhatsApp {
            if sanitize_account_lid_pn_state(acc) {
                healed_ids = true;
            }
            let before_len = acc.chats.len();
            merge_duplicate_chats(acc);
            if acc.chats.len() != before_len {
                healed_ids = true;
            }
        }
    }
    persisted.downloads.retain(|d| {
        !matches!(
            d.filename.as_str(),
            "Courier_Manifest.pdf" | "Release_Checklist_v2.pdf" | "Obsidian_UI_Specs.pdf"
        )
    });

    if state_path.is_none_or(|p| !p.exists()) && persisted.accounts.is_empty() {
        let fallback = initial_state();
        persisted.accounts = fallback.accounts;
        persisted.active_account_id = fallback.active_account_id;
    }

    let replayed_journal = if is_screenshot {
        Vec::new()
    } else {
        sweep_old_shared_inbox_files();
        load_live_journal()
    };
    let journal_seq = live_journal_seq();

    StartupLoadPayload {
        persisted,
        healed_ids,
        max_id,
        replayed_journal,
        journal_seq,
    }
}

impl ObsidianApp {
    pub fn new(screenshot_path: Option<PathBuf>) -> Self {
        Self::new_with_options(screenshot_path, false)
    }

    pub fn new_with_options(screenshot_path: Option<PathBuf>, start_background: bool) -> Self {
        let is_screenshot = screenshot_path.is_some();
        let state_path = if is_screenshot {
            None
        } else {
            default_state_path()
        };

        // On Android, offload cold-start disk I/O, state.json parsing, PBKDF2 migration,
        // journal replay, and live session startup to a background thread so `eframe`
        // renders Frame 1 immediately and `NativeActivity` never triggers a startup ANR.
        let async_android_startup = cfg!(target_os = "android") && !is_screenshot;
        let (startup_load_rx, sync_payload) = if async_android_startup {
            let (tx, rx) = std::sync::mpsc::channel::<StartupLoadPayload>();
            let bg_state_path = state_path.clone();
            let _ = std::thread::Builder::new()
                .name("onyxhub-startup-load".to_owned())
                .spawn(move || {
                    let payload = prepare_persisted_state(bg_state_path.as_ref(), false);
                    let _ = tx.send(payload);
                });
            (Some(rx), None)
        } else {
            (
                None,
                Some(prepare_persisted_state(state_path.as_ref(), is_screenshot)),
            )
        };

        let (mut persisted, healed_ids, max_id, replayed_journal, journal_seq) =
            if let Some(p) = sync_payload {
                (
                    p.persisted,
                    p.healed_ids,
                    p.max_id,
                    p.replayed_journal,
                    p.journal_seq,
                )
            } else {
                (initial_state(), false, 10_000, Vec::new(), 0)
            };

        let floating_open = persisted.settings.floating_panel_enabled
            && matches!(
                persisted.settings.floating_panel_mode,
                crate::model::FloatingPanelMode::Always
            );

        let locked = persisted.settings.app_lock_enabled && !is_screenshot && !async_android_startup;
        let start_hidden_to_tray =
            start_background && !is_screenshot && persisted.settings.run_in_background;
        if start_hidden_to_tray {
            persisted.settings.show_tray_icon = true;
            persisted.settings.close_to_tray = true;
        }
        let show_tray_on_start =
            !is_screenshot && !async_android_startup && persisted.settings.show_tray_icon;
        let live = if is_screenshot || async_android_startup {
            None
        } else {
            crate::live::mark_ui_attached();
            crate::live::sync_bg_notify_config(&persisted.settings, &persisted.accounts);
            Some(LiveManager::spawn())
        };

        // Spawn background image decoder worker (offloads fs::read + PNG/JPG/WebP decoding + resize)
        let (img_req_tx, img_res_rx) = if is_screenshot {
            (None, None)
        } else {
            let (req_tx, req_rx) = std::sync::mpsc::channel::<ImageDecodeJob>();
            let (res_tx, res_rx) = std::sync::mpsc::channel::<DecodedImageResult>();
            let _ = std::thread::Builder::new()
                .name("obsidian-img-decode".to_owned())
                .spawn(move || {
                    while let Ok(job) = req_rx.recv() {
                        let image = if job.is_avatar {
                            decode_circular_avatar_image(&job.decode_path)
                        } else {
                            decode_media_image(&job.decode_path)
                        };
                        if res_tx
                            .send(DecodedImageResult {
                                is_avatar: job.is_avatar,
                                cache_key: job.cache_key,
                                image,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                });
            (Some(req_tx), Some(res_rx))
        };

        // Spawn background atomic JSON state saver (zero UI thread disk I/O stalls)
        let save_tx = if is_screenshot {
            None
        } else {
            let (tx, rx) = std::sync::mpsc::channel::<(PathBuf, PersistedState, u64)>();
            let _ = std::thread::Builder::new()
                .name("obsidian-state-saver".to_owned())
                .spawn(move || {
                    while let Ok(mut latest) = rx.recv() {
                        // Coalesce bursty queued saves so we only write the newest snapshot
                        while let Ok(newer) = rx.try_recv() {
                            latest = newer;
                        }
                        let (path, state, journal_seq) = latest;
                        if write_state_atomic(&path, &state) && journal_seq > 0 {
                            prune_live_journal_up_to(journal_seq);
                        }
                    }
                });
            Some(tx)
        };

        let init_mobile_account = if persisted.settings.unified_chat {
            None
        } else {
            Some(persisted.active_account_id)
        };
        let mut app = Self {
            settings: persisted.settings,
            accounts: persisted.accounts,
            active_account_id: persisted.active_account_id,
            downloads: persisted.downloads,
            scheduled_messages: persisted.scheduled_messages,
            reminders: persisted.reminders,

            view: MainView::Chats,
            settings_section: SettingsSection::Appearance,
            chat_filter: ChatFilter::All,
            chat_search: String::new(),
            conv_search_open: false,
            conv_search_query: String::new(),
            conv_search_filter: crate::search::SearchFilterKind::All,
            conv_search_filter_only: false,
            conv_search_match_idx: 0,
            conv_search_last_key: String::new(),

            replying_to: None,
            editing_message_id: None,
            emoji_picker_open: false,
            gif_picker_open: false,
            gif_search_query: String::new(),
            gif_results: Vec::new(),
            gif_thumb_paths: HashMap::new(),
            gif_loading: false,
            gif_sending: false,
            gif_search_rx: None,
            gif_thumb_rx: None,
            gif_send_rx: None,
            attach_menu_open: false,
            pending_attachment: None,
            attachment_preview_open: false,
            attachment_caption: String::new(),
            file_picker_rx: None,
            lightbox_image: None,
            pending_open_video_wa_id: None,
            playing_voice_id: None,
            voice_progress: 0.0,
            voice_speed: 1.0,
            audio_player: AudioPlayer::default(),
            voice_recorder: VoiceRecorder::default(),
            recorded_voice_preview: None,
            quick_replies_open: false,
            new_snippet_shortcut: String::new(),
            new_snippet_text: String::new(),
            schedule_picker_open: false,
            schedule_custom_time: "09:00".to_owned(),
            starred_view_open: false,
            starred_query: String::new(),
            unified_inbox_open: false,
            active_custom_folder: None,
            folder_creator_open: false,
            new_folder_input: String::new(),
            format_bar_open: false,
            multi_select_mode: false,
            selected_msg_ids: HashSet::new(),
            multi_forward_msgs: Vec::new(),
            backup_restore_rx: None,
            wallpaper_picker_rx: None,
            wallpaper_picker_target: None,
            link_previews: HashMap::new(),
            link_preview_lru: HashMap::new(),
            link_preview_inflight: HashSet::new(),
            link_preview_tx: None,
            link_preview_rx: None,
            recent_self_reactions: Vec::new(),

            quick_switcher_open: false,
            quick_switcher_query: String::new(),
            quick_switcher_selected: 0,
            quick_switcher_tab: 0,
            focus_mode: false,
            focus_saved_layout: None,
            scheduled_modal_open: false,
            scroll_to_msg_id: None,
            highlight_msg: None,
            update_state: if is_screenshot || async_android_startup {
                UpdateCheckState::Idle
            } else {
                UpdateCheckState::Checking
            },
            update_rx: if is_screenshot || async_android_startup {
                None
            } else {
                Some(check_github_updates_async(env!("CARGO_PKG_VERSION")))
            },
            update_download_state: UpdateDownloadState::Idle,
            update_download_rx: None,
            update_notify_up_to_date: false,
            update_banner_dismissed: false,
            pending_incoming_share: None,
            share_picker_query: String::new(),
            biometric_auto_prompted: false,
            contact_info_gallery_query: String::new(),
            away_replied_chats: HashMap::new(),

            tray: if show_tray_on_start {
                Some(TrayManager::start())
            } else {
                None
            },
            notif_hub: None,
            force_quit: false,
            start_hidden_to_tray,
            window_focused: true,
            last_window_title: "OnyxHub".to_owned(),

            live,
            link_statuses: HashMap::new(),
            sync_progress: HashMap::new(),
            pending_receipts: HashMap::new(),
            history_repaired_chats: HashSet::new(),
            history_repair_inflight: HashSet::new(),
            missed_recovery_done: HashSet::new(),
            message_info_target: None,
            forward_target: None,
            forward_query: String::new(),
            link_modal_account_id: None,
            pair_phone_input: String::new(),
            pair_use_phone_mode: cfg!(target_os = "android"),
            pending_pair_phone: HashMap::new(),
            pairing_keepalive_until: None,
            mobile_show_conversation: false,
            mobile_tab: MobileTab::Inbox,
            mobile_inbox_account: init_mobile_account,
            mobile_settings_in_detail: false,
            mobile_msg_sheet: None,
            mobile_chat_sheet: None,
            mobile_search_open: false,
            mobile_long_press: None,
            mobile_edge_swipe_start: None,
            dragging_account_id: None,
            dragging_account_start_y: 0.0,
            dragging_favorite: None,
            dragging_favorite_start_x: 0.0,

            split_pane: None,
            split_pane_draft: String::new(),
            poll_modal_open: false,
            poll_question_input: String::new(),
            poll_options_input: String::new(),
            poll_multi_select: false,
            location_modal_open: false,
            location_lat_input: String::new(),
            location_lon_input: String::new(),
            location_name_input: String::new(),
            location_address_input: String::new(),
            location_maps_url_input: String::new(),
            new_group_modal_open: false,
            new_group_name_input: String::new(),
            new_group_members_input: String::new(),
            status_modal_open: false,
            status_compose_input: String::new(),
            status_bg_index: 0,
            emoji_picker_tab: 0,
            emoji_search_query: String::new(),
            emoji_category_idx: 0,
            emoji_react_target_msg: None,
            open_chat_unread_divider: None,
            force_scroll_to_bottom_chat: None,
            backup_password_input: String::new(),
            backup_restore_password_input: String::new(),
            pending_encrypted_backup_path: None,
            group_edit_name_input: String::new(),
            group_edit_desc_input: String::new(),
            group_add_member_input: String::new(),
            requested_group_names: HashSet::new(),
            history_fetch_meta: HashMap::new(),
            full_history_queue: VecDeque::new(),
            contacts_sync_inflight: HashSet::new(),
            phone_dialog_tab: 0,
            contacts_search: String::new(),
            server_read_receipts: HashMap::new(),
            server_read_receipt_sync_sent: HashSet::new(),
            server_last_seen: HashMap::new(),
            server_last_seen_sync_sent: HashSet::new(),
            composer_long_press: None,
            composer_action_bar_open: false,
            desired_native_composer: None,
            native_composer_acked: None,
            native_composer_height_px: 0,
            native_composer_focus_gen: 0,
            translate_rx: None,
            transcribe_rx: None,

            teams: TeamsManager::new(),
            desired_webview: None,
            webview_url_inputs: HashMap::new(),

            phone_dialog: PhoneDialogState {
                open: false,
                country_code: "+1".to_owned(),
                phone_number: String::new(),
                initial_message: String::new(),
            },
            account_form: AccountForm::default(),
            downloads_open: false,
            shortcuts_open: false,
            floating_monitor_open: floating_open,

            locked,
            lock_pin_input: String::new(),
            lock_error: None,
            lock_failed_attempts: 0,
            lock_cooldown_until: None,
            last_activity_at: Instant::now(),
            journal_drained_seq: journal_seq,

            view_anim_start: -10.0,
            settings_anim_start: -10.0,
            account_anim_start: -10.0,
            chat_anim_start: -10.0,
            chat_slide_dir: 1.0,
            contact_info_open: false,
            contact_info_tab: 0,
            avatar_textures: HashMap::new(),
            media_textures: HashMap::new(),
            avatar_lru: HashMap::new(),
            media_lru: HashMap::new(),
            cache_tick: 0,
            conv_row_heights_key: (0, 0, 0, 0, false),
            conv_row_heights: HashMap::new(),
            conv_sender_cache: None,
            img_req_tx,
            img_res_rx,
            img_inflight: HashSet::new(),
            media_auto_inflight: HashSet::new(),
            media_auto_failed_at: HashMap::new(),
            last_applied_palette_key: None,
            last_applied_zoom: 0.0,
            save_tx,
            last_save_at: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(5))
                .unwrap_or_else(std::time::Instant::now),
            last_mute_sweep_at: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(5))
                .unwrap_or_else(std::time::Instant::now),

            toasts: Vec::new(),
            logs: vec![
                LogEntry {
                    time: now_hhmm(),
                    level: "INFO",
                    message: "OnyxHub initialized with native live WhatsApp engine.".to_owned(),
                },
                LogEntry {
                    time: now_hhmm(),
                    level: "INFO",
                    message: "Isolated multi-account SQLite sessions ready.".to_owned(),
                },
            ],
            next_id: max_id,
            last_time_sec: 0.0,

            state_path,
            startup_load_rx,
            screenshot_path,
            screenshot_started: std::time::Instant::now(),
            frames_drawn: 0,
            logic_ticks: 0,
            screenshot_requested: false,
            screenshot_saved: Arc::new(AtomicBool::new(false)),
            dirty: healed_ids,
        };

        if !is_screenshot && !async_android_startup {
            app.replay_journal_events(replayed_journal);
            if app.settings.unified_chat && app.focus_unified_chat_if_needed() {
                app.dirty = true;
            }
            app.start_live_accounts_after_load();
        }

        app
    }

    fn replay_journal_events(&mut self, replayed: Vec<JournalEvent>) {
        if replayed.is_empty() {
            return;
        }
        for ev in replayed {
            match ev {
                JournalEvent::InboundMessage {
                    account_id,
                    chat_jid,
                    alt_jid,
                    chat_name,
                    is_group,
                    msg,
                } => {
                    self.ingest_inbound_message(
                        account_id, chat_jid, alt_jid, chat_name, is_group, *msg, true,
                    );
                }
                JournalEvent::MessageEdited {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                    new_body,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = new_body;
                                m.edited = true;
                                self.dirty = true;
                            }
                        }
                    }
                }
                JournalEvent::MessageRevoked {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = "This message was deleted".to_owned();
                                m.media_path = None;
                                m.media_caption = None;
                                m.media_spec = None;
                                m.attachment = None;
                                m.voice_note = None;
                                m.location = None;
                                m.contact_card = None;
                                m.poll = None;
                                m.voice_transcript = None;
                                m.translated_body = None;
                                m.reactions.clear();
                                self.dirty = true;
                            }
                        }
                    }
                }
                JournalEvent::ReactionReceived {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                    emoji,
                } => {
                    self.apply_incoming_reaction(
                        account_id,
                        &chat_jid,
                        alt_jid.as_deref(),
                        &target_wa_id,
                        &emoji,
                    );
                }
            }
        }
    }

    fn start_live_accounts_after_load(&mut self) {
        #[cfg(target_os = "android")]
        crate::android_bridge::set_android_background_enabled(self.settings.run_in_background);
        if !self.accounts.is_empty() {
            let saved_ids: Vec<u64> = self
                .accounts
                .iter()
                .filter(|a| {
                    a.provider == AccountProvider::WhatsApp && a.enabled && has_saved_session(a.id)
                })
                .map(|a| a.id)
                .collect();
            for id in &saved_ids {
                self.ensure_live_connected(*id);
            }
            let active_id = self.active_account_id;
            let active_is_wa = self.accounts.iter().any(|a| {
                a.id == active_id && a.provider == AccountProvider::WhatsApp && a.enabled
            });
            if active_is_wa && !saved_ids.contains(&active_id) {
                self.start_live_connect(active_id, false);
            }
        }
    }

    fn finish_async_startup(&mut self, payload: StartupLoadPayload, ctx: &egui::Context) {
        self.settings = payload.persisted.settings;
        self.accounts = payload.persisted.accounts;
        self.active_account_id = payload.persisted.active_account_id;
        self.downloads = payload.persisted.downloads;
        self.scheduled_messages = payload.persisted.scheduled_messages;
        self.reminders = payload.persisted.reminders;
        self.next_id = self.next_id.max(payload.max_id);
        self.dirty = payload.healed_ids;
        self.locked = self.settings.app_lock_enabled;
        self.last_activity_at = Instant::now();
        self.journal_drained_seq = payload.journal_seq;
        self.mobile_inbox_account = if self.settings.unified_chat {
            None
        } else {
            Some(self.active_account_id)
        };
        self.last_applied_palette_key = None;

        self.replay_journal_events(payload.replayed_journal);
        if self.settings.unified_chat && self.focus_unified_chat_if_needed() {
            self.dirty = true;
        }

        crate::live::mark_ui_attached();
        crate::live::sync_bg_notify_config(&self.settings, &self.accounts);
        self.live = Some(LiveManager::spawn());
        self.start_live_accounts_after_load();
        self.update_state = UpdateCheckState::Checking;
        self.update_rx = Some(check_github_updates_async(env!("CARGO_PKG_VERSION")));
        ctx.request_repaint();
    }

    pub fn link_status(&self, account_id: u64) -> LiveLinkStatus {
        self.link_statuses
            .get(&account_id)
            .cloned()
            .unwrap_or(LiveLinkStatus::Offline)
    }

    pub fn ensure_live_connected(&mut self, account_id: u64) {
        let Some(live) = &self.live else {
            return;
        };
        let db_path = session_db_path(account_id);
        if !self.link_status(account_id).is_connected() {
            self.link_statuses
                .insert(account_id, LiveLinkStatus::Connecting);
        }
        live.send(LiveCommand::EnsureConnected {
            account_id,
            db_path,
        });
    }

    pub fn set_run_in_background(&mut self, enabled: bool) {
        self.settings.run_in_background = enabled;
        self.settings.bg_permission_dismissed = true;
        self.dirty = true;
        crate::live::sync_bg_notify_config(&self.settings, &self.accounts);
        #[cfg(target_os = "android")]
        {
            if enabled {
                self.settings.battery_opt_banner_dismissed = false;
                if !crate::android_bridge::android_has_notification_permission() {
                    crate::android_bridge::android_request_notification_permission();
                } else if !crate::android_bridge::android_is_ignoring_battery_optimizations() {
                    crate::android_bridge::android_request_ignore_battery_optimizations();
                }
                crate::android_bridge::set_android_background_enabled(true);
                self.push_toast(
                    "Background Sync Enabled",
                    "OnyxHub will stay connected to deliver messages before you open the app.",
                    "System",
                );
            } else {
                crate::android_bridge::set_android_background_enabled(false);
                self.push_toast(
                    "Background Sync Off",
                    "OnyxHub will no longer run in the background.",
                    "System",
                );
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            if enabled {
                self.settings.show_tray_icon = true;
                self.settings.close_to_tray = true;
                self.settings.start_on_login = true;
                if let Err(err) = crate::desktop_services::set_start_on_login(true) {
                    self.push_toast("Startup Permission Notice", err, "System");
                } else {
                    self.push_toast(
                        "Background Sync Enabled",
                        "OnyxHub will stay in your tray and start quietly on login.",
                        "System",
                    );
                }
            } else {
                self.settings.start_on_login = false;
                self.settings.close_to_tray = false;
                let _ = crate::desktop_services::set_start_on_login(false);
                self.push_toast(
                    "Background Sync Off",
                    "OnyxHub will close completely when you exit the window.",
                    "System",
                );
            }
        }
    }

    pub fn start_live_connect(&mut self, account_id: u64, open_modal: bool) {
        if open_modal {
            self.link_modal_account_id = Some(account_id);
        }
        let Some(live) = &self.live else {
            return;
        };
        let db_path = session_db_path(account_id);
        self.link_statuses
            .insert(account_id, LiveLinkStatus::Connecting);
        live.send(LiveCommand::Connect {
            account_id,
            db_path,
        });
        self.log(
            "INFO",
            format!("Connecting account #{account_id} to WhatsApp…"),
        );
    }

    pub fn request_pair_code(&mut self, account_id: u64, phone: String) {
        let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 7 {
            self.push_toast(
                "Invalid Phone Number",
                "Include country code (e.g. +90 555 123 4567).",
                "WhatsApp Pairing",
            );
            return;
        }
        crate::android_bridge::start_pairing_keepalive();
        self.pairing_keepalive_until = Some(Instant::now() + std::time::Duration::from_secs(240));
        let status = self.link_status(account_id);
        if matches!(
            status,
            LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut | LiveLinkStatus::Error(_)
        ) {
            // Connect automatically and fire PairWithPhone as soon as the session is ready
            self.pending_pair_phone.insert(account_id, digits);
            self.start_live_connect(account_id, false);
            return;
        }
        if matches!(status, LiveLinkStatus::Connecting) {
            self.pending_pair_phone.insert(account_id, digits);
            return;
        }
        if let Some(live) = &self.live {
            live.send(LiveCommand::PairWithPhone {
                account_id,
                phone: digits,
            });
        }
    }

    pub fn copy_and_open_whatsapp(&self, code: &str) {
        #[cfg(target_os = "android")]
        {
            crate::android_bridge::start_pairing_keepalive();
            let _ = crate::android_bridge::copy_and_open_whatsapp(code);
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = code;
            let _ = self.teams.open_in_system_browser("https://wa.me/");
        }
    }

    pub fn disconnect_live(&mut self, account_id: u64) {
        if let Some(live) = &self.live {
            live.send(LiveCommand::Disconnect { account_id });
        }
        self.link_statuses
            .insert(account_id, LiveLinkStatus::Offline);
        self.sync_progress.remove(&account_id);
        self.contacts_sync_inflight.remove(&account_id);
        self.full_history_queue.retain(|(aid, _)| *aid != account_id);
        self.media_auto_inflight
            .retain(|(aid, _)| *aid != account_id);
        for ((aid, _), st) in &mut self.history_fetch_meta {
            if *aid == account_id {
                st.inflight_since = None;
                st.auto_continue = false;
            }
        }
    }

    /// Completely clears all chats, contacts, avatars, and local session state for an account
    /// so nothing remains visible or persisted after logging out.
    pub fn clear_account_session_data(&mut self, account_id: u64) {
        self.pending_receipts
            .retain(|(aid, _), _| *aid != account_id);
        self.history_repaired_chats
            .retain(|(aid, _)| *aid != account_id);
        self.history_repair_inflight
            .retain(|(aid, _)| *aid != account_id);
        self.history_fetch_meta
            .retain(|(aid, _), _| *aid != account_id);
        self.full_history_queue.retain(|(aid, _)| *aid != account_id);
        self.contacts_sync_inflight.remove(&account_id);
        self.missed_recovery_done.remove(&account_id);
        let avatar_prefix = format!("acc_{account_id}_");
        self.avatar_textures
            .retain(|k, _| !k.contains(&avatar_prefix));
        self.avatar_lru.retain(|k, _| !k.contains(&avatar_prefix));
        self.media_textures
            .retain(|k, _| !k.contains(&avatar_prefix));
        self.media_lru.retain(|k, _| !k.contains(&avatar_prefix));
        self.media_auto_inflight
            .retain(|(aid, _)| *aid != account_id);
        self.media_auto_failed_at
            .retain(|(aid, _), _| *aid != account_id);
        if self
            .lightbox_image
            .as_ref()
            .is_some_and(|lb| lb.account_id == account_id)
        {
            self.lightbox_image = None;
        }
        purge_account_local_files(account_id);

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            acc.chats.clear();
            acc.active_chat_id = None;
            acc.contact_names.clear();
            acc.lid_pn_map.clear();
            acc.live_synced = false;
            acc.phone = match acc.provider {
                AccountProvider::WhatsApp => "Not linked".to_owned(),
                _ => "Not signed in".to_owned(),
            };
        }

        if self.active_account_id == account_id {
            self.replying_to = None;
            self.editing_message_id = None;
            self.playing_voice_id = None;
            self.contact_info_open = false;
            self.conv_search_open = false;
            self.conv_search_query.clear();
            self.chat_search.clear();
            self.mobile_msg_sheet = None;
            self.mobile_chat_sheet = None;
        }
        self.sync_progress.remove(&account_id);
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn logout_live(&mut self, account_id: u64) {
        let acc_name = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("Account #{account_id}"));
        if let Some(live) = &self.live {
            live.send(LiveCommand::Logout {
                account_id,
                db_path: session_db_path(account_id),
            });
        }
        self.link_statuses
            .insert(account_id, LiveLinkStatus::LoggedOut);
        self.clear_account_session_data(account_id);
        self.log(
            "INFO",
            format!("Logged out '{acc_name}' and cleared all local chats."),
        );
        self.push_toast(
            "Logged Out",
            "All local chats and session data were cleared.",
            acc_name,
        );
    }

    pub fn teams_status(&self, account_id: u64) -> TeamsStatus {
        self.teams.status(account_id)
    }

    pub fn launch_teams(&mut self, account_id: u64, url_override: Option<&str>) {
        let Some((acc_name, provider, default_url)) =
            self.accounts.iter().find(|a| a.id == account_id).map(|a| {
                let raw = if a.teams_url.trim().is_empty() {
                    a.provider.default_url()
                } else {
                    a.teams_url.as_str()
                };
                (a.name.clone(), a.provider, normalize_teams_url(raw))
            })
        else {
            return;
        };
        let target_url = url_override.map(normalize_teams_url).unwrap_or(default_url);
        self.active_account_id = account_id;
        self.set_view(MainView::Chats);
        self.webview_url_inputs
            .insert(account_id, target_url.clone());
        self.teams.navigate(account_id, &target_url);
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            a.phone = provider.default_host().to_owned();
        }
        self.dirty = true;
        self.log(
            "INFO",
            format!(
                "Opened {} '{}' embedded inside OnyxHub.",
                provider.label(),
                acc_name
            ),
        );
    }

    pub fn reload_teams(&mut self, account_id: u64) {
        self.teams.reload_embedded(account_id);
        self.log(
            "INFO",
            format!("Reloaded embedded web app for account #{account_id}."),
        );
    }

    pub fn logout_teams(&mut self, account_id: u64) {
        let (acc_name, prov_label) = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| (a.name.clone(), a.provider.label()))
            .unwrap_or_else(|| (format!("Account #{account_id}"), "Web App"));
        self.teams.logout_and_wipe(account_id);
        self.webview_url_inputs.remove(&account_id);
        self.clear_account_session_data(account_id);
        self.log(
            "INFO",
            format!("Logged out {prov_label} '{acc_name}' and wiped isolated profile."),
        );
        self.push_toast(
            format!("{prov_label} Logged Out"),
            "Signed out and wiped all cookies, cache, and local session data.",
            acc_name,
        );
    }

    pub fn logout_account(&mut self, account_id: u64) {
        let provider = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.provider)
            .unwrap_or(AccountProvider::WhatsApp);
        if provider.is_web_app() {
            self.logout_teams(account_id);
        } else {
            self.logout_live(account_id);
        }
    }

    pub fn poll_live_events(&mut self, ctx: &egui::Context) {
        self.teams.poll();
        if self
            .pairing_keepalive_until
            .is_some_and(|until| Instant::now() >= until)
            && !self.link_statuses.values().any(|s| {
                matches!(
                    s,
                    LiveLinkStatus::PairCode { .. }
                        | LiveLinkStatus::RequestingPairCode { .. }
                        | LiveLinkStatus::Paired { .. }
                )
            })
        {
            self.pairing_keepalive_until = None;
            crate::android_bridge::stop_pairing_keepalive();
        }
        let seq_before_drain = live_journal_seq();
        let (events, has_more) = if let Some(live) = &self.live {
            live.waker.set_ctx(ctx.clone());
            if cfg!(target_os = "android") {
                live.drain_events_limited(16)
            } else {
                (live.drain_events(), false)
            }
        } else {
            return;
        };
        if has_more {
            ctx.request_repaint();
        }
        self.journal_drained_seq = self.journal_drained_seq.max(seq_before_drain);

        let mut accounts_need_sender_refresh: Vec<u64> = Vec::new();
        let mut accounts_need_dedup: Vec<u64> = Vec::new();

        for ev in events {
            match ev {
                LiveEvent::LinkStatus { account_id, status } => {
                    let was_connected = self.link_status(account_id).is_connected();
                    if matches!(status, LiveLinkStatus::QrCode(_)) {
                        if let Some(pending_phone) = self.pending_pair_phone.remove(&account_id) {
                            if let Some(live) = &self.live {
                                live.send(LiveCommand::PairWithPhone {
                                    account_id,
                                    phone: pending_phone,
                                });
                            }
                        }
                    }
                    if let LiveLinkStatus::Paired { jid } | LiveLinkStatus::Connected { jid } =
                        &status
                    {
                        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                            if let Some(j) = jid {
                                let phone = crate::live::friendly_jid_name(j);
                                if !phone.is_empty() {
                                    acc.phone = phone;
                                }
                            }
                        }
                    }
                    if let LiveLinkStatus::Connected { .. } = &status {
                        if !was_connected {
                            let name = self
                                .accounts
                                .iter()
                                .find(|a| a.id == account_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| format!("Account #{account_id}"));
                            self.push_toast(
                                "WhatsApp Linked",
                                "Connected live — syncing contacts & conversations…",
                                name,
                            );
                            if self.link_modal_account_id == Some(account_id) {
                                self.link_modal_account_id = None;
                            }
                            self.contacts_sync_inflight.insert(account_id);
                            for ((aid, _), st) in &mut self.history_fetch_meta {
                                if *aid == account_id {
                                    st.inflight_since = None;
                                }
                            }
                            if let Some(live) = &self.live {
                                live.send(LiveCommand::SyncContactsAndGroups { account_id });
                                // Also enrich any already-persisted chats on reconnect
                                let targets: Vec<(String, Option<String>, bool)> = self
                                    .accounts
                                    .iter()
                                    .find(|a| a.id == account_id)
                                    .map(|a| {
                                        a.chats
                                            .iter()
                                            .take(30)
                                            .filter_map(|c| {
                                                c.wa_jid
                                                    .clone()
                                                    .map(|j| (j, c.alt_jid.clone(), c.is_group))
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                if !targets.is_empty() {
                                    live.send(LiveCommand::EnrichChats {
                                        account_id,
                                        targets,
                                    });
                                }
                            }
                        }
                    }
                    let is_logged_out = matches!(status, LiveLinkStatus::LoggedOut);
                    let just_connected =
                        matches!(status, LiveLinkStatus::Connected { .. }) && !was_connected;
                    if matches!(
                        status,
                        LiveLinkStatus::PairCode { .. }
                            | LiveLinkStatus::RequestingPairCode { .. }
                            | LiveLinkStatus::Paired { .. }
                    ) {
                        crate::android_bridge::start_pairing_keepalive();
                        self.pairing_keepalive_until =
                            Some(Instant::now() + std::time::Duration::from_secs(240));
                    } else if matches!(status, LiveLinkStatus::Connected { .. }) {
                        if self.pairing_keepalive_until.is_some() {
                            self.pairing_keepalive_until =
                                Some(Instant::now() + std::time::Duration::from_secs(45));
                        }
                    } else if matches!(status, LiveLinkStatus::LoggedOut | LiveLinkStatus::Error(_))
                    {
                        let other_active = self.link_statuses.iter().any(|(&aid, st)| {
                            aid != account_id
                                && matches!(
                                    st,
                                    LiveLinkStatus::PairCode { .. }
                                        | LiveLinkStatus::RequestingPairCode { .. }
                                        | LiveLinkStatus::Paired { .. }
                                )
                        });
                        if !other_active {
                            self.pairing_keepalive_until = None;
                            crate::android_bridge::stop_pairing_keepalive();
                        }
                    }
                    // WhatsApp always triggers a brief stream-515 reconnect right after PairSuccess;
                    // keep showing Paired while the authenticated session comes up.
                    if matches!(status, LiveLinkStatus::Disconnected(_))
                        && matches!(
                            self.link_statuses.get(&account_id),
                            Some(LiveLinkStatus::Paired { .. })
                        )
                    {
                        self.log(
                            "INFO",
                            format!("Account #{account_id} completing post-pairing reconnect…"),
                        );
                        continue;
                    }
                    self.log(
                        "INFO",
                        format!("Account #{account_id} link status: {}", status.label()),
                    );
                    self.link_statuses.insert(account_id, status);
                    if is_logged_out {
                        self.clear_account_session_data(account_id);
                    } else if just_connected {
                        self.media_auto_failed_at
                            .retain(|(aid, _), _| *aid != account_id);
                        if let Some(active_cid) = self
                            .accounts
                            .iter()
                            .find(|a| a.id == account_id)
                            .and_then(|a| a.active_chat_id)
                        {
                            self.preload_chat_media(account_id, active_cid);
                        }
                        // Automatically recover any messages decrypted into the SQLite session
                        // store during the last 72h that didn't finish flushing to state.json.
                        self.request_missed_message_recovery(account_id, None, false);

                        // Automatically repair legacy group chats that have old messages with
                        // missing sender_jid or stale group-title sender names.
                        let group_ids_to_check: Vec<u64> = self
                            .accounts
                            .iter()
                            .find(|a| a.id == account_id)
                            .map(|a| {
                                let mut ids = Vec::new();
                                if let Some(active_cid) = a.active_chat_id {
                                    if a.chats.iter().any(|c| c.id == active_cid && c.is_group) {
                                        ids.push(active_cid);
                                    }
                                }
                                for c in a.chats.iter().filter(|c| c.is_group).take(6) {
                                    if !ids.contains(&c.id) {
                                        ids.push(c.id);
                                    }
                                }
                                ids
                            })
                            .unwrap_or_default();
                        for cid in group_ids_to_check {
                            self.request_group_history_repair(account_id, cid, false);
                        }
                    }
                }
                LiveEvent::HistoryBatch {
                    account_id,
                    chats,
                    pushnames,
                    lid_pn_mappings,
                    progress,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    if let Some(p) = progress {
                        if p >= 100 {
                            self.sync_progress.remove(&account_id);
                        } else {
                            self.sync_progress.insert(account_id, p);
                        }
                    }
                    let enrich_targets: Vec<(String, Option<String>, bool)> = chats
                        .iter()
                        .take(30)
                        .map(|c| (c.jid.clone(), c.alt_jid.clone(), c.is_group))
                        .collect();
                    self.ingest_history_batch(account_id, chats, pushnames, lid_pn_mappings);
                    if !enrich_targets.is_empty() {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::EnrichChats {
                                account_id,
                                targets: enrich_targets,
                            });
                        }
                    }
                }
                LiveEvent::ContactName {
                    account_id,
                    jid,
                    alt_jid,
                    full_name,
                    first_name,
                } => {
                    let best = full_name.or(first_name);
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(alt) = &alt_jid {
                            acc.lid_pn_map
                                .entry(jid.clone())
                                .or_insert_with(|| alt.clone());
                            acc.lid_pn_map
                                .entry(alt.clone())
                                .or_insert_with(|| jid.clone());
                        }
                        if let Some(name) = best {
                            let mut changed = acc.contact_names.get(&jid).map(String::as_str)
                                != Some(name.as_str());
                            acc.contact_names.insert(jid.clone(), name.clone());
                            if let Some(alt) = &alt_jid {
                                if acc.contact_names.get(alt).map(String::as_str)
                                    != Some(name.as_str())
                                {
                                    changed = true;
                                }
                                acc.contact_names.insert(alt.clone(), name.clone());
                            }
                            for chat in &mut acc.chats {
                                if !chat.is_group
                                    && chat_matches_jid(
                                        chat,
                                        &jid,
                                        alt_jid.as_deref(),
                                        &acc.lid_pn_map,
                                    )
                                {
                                    if chat.name != name {
                                        chat.name = name.clone();
                                        chat.initials = make_initials(&name);
                                        changed = true;
                                    }
                                    if assign_chat_alt_jid(
                                        chat,
                                        alt_jid.as_deref(),
                                        &acc.lid_pn_map,
                                    ) {
                                        changed = true;
                                    }
                                    if let Some(pn) = best_phone_from_jids(
                                        chat.wa_jid.as_deref(),
                                        chat.alt_jid.as_deref(),
                                    ) {
                                        if chat.phone != pn {
                                            chat.phone = pn;
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            if changed {
                                if !accounts_need_sender_refresh.contains(&account_id) {
                                    accounts_need_sender_refresh.push(account_id);
                                }
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::ContactDetails {
                    account_id,
                    jid,
                    pn_jid,
                    lid_jid,
                    display_name,
                    about,
                    is_business,
                    participant_count,
                    participants,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let (Some(pn), Some(lid)) = (&pn_jid, &lid_jid) {
                            if record_lid_pn_pair(&mut acc.lid_pn_map, pn, lid, true)
                                && !accounts_need_dedup.contains(&account_id)
                            {
                                accounts_need_dedup.push(account_id);
                            }
                        }
                        for p in &participants {
                            if let (Some(pn), Some(lid)) = (&p.phone_jid, &p.lid_jid) {
                                record_lid_pn_pair(&mut acc.lid_pn_map, pn, lid, false);
                            }
                            if let Some(dname) = p.display_name.as_deref() {
                                if !dname.trim().is_empty() && !looks_like_raw_number(dname) {
                                    acc.contact_names
                                        .entry(p.jid.clone())
                                        .or_insert_with(|| dname.to_owned());
                                    if let Some(pn) = &p.phone_jid {
                                        acc.contact_names
                                            .entry(pn.clone())
                                            .or_insert_with(|| dname.to_owned());
                                    }
                                    if let Some(lid) = &p.lid_jid {
                                        acc.contact_names
                                            .entry(lid.clone())
                                            .or_insert_with(|| dname.to_owned());
                                    }
                                }
                            }
                        }
                        let alt = pn_jid.as_deref().or(lid_jid.as_deref());
                        for chat in &mut acc.chats {
                            if chat_matches_jid(chat, &jid, alt, &acc.lid_pn_map) {
                                if let Some(pn) = &pn_jid {
                                    assign_chat_alt_jid(chat, Some(pn.as_str()), &acc.lid_pn_map);
                                    if let Some(best_phone) = best_phone_from_jids(
                                        chat.wa_jid.as_deref(),
                                        chat.alt_jid.as_deref(),
                                    ) {
                                        chat.phone = best_phone;
                                    }
                                }
                                if let Some(lid) = &lid_jid {
                                    assign_chat_alt_jid(chat, Some(lid.as_str()), &acc.lid_pn_map);
                                }
                                if let Some(dname) = display_name
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                {
                                    let looks_raw = chat.name.starts_with('+')
                                        || chat.name.chars().all(|c| c.is_ascii_digit());
                                    if chat.is_group || looks_raw {
                                        chat.name = dname.to_owned();
                                        chat.initials = make_initials(dname);
                                    }
                                }
                                // Also re-check saved phonebook contact_names now that PN/LID is known
                                if !chat.is_group {
                                    if let Some(saved) = resolve_saved_name(
                                        &acc.contact_names,
                                        &acc.lid_pn_map,
                                        chat.wa_jid.as_deref(),
                                        chat.alt_jid.as_deref(),
                                    ) {
                                        chat.name = saved.clone();
                                        chat.initials = make_initials(&saved);
                                    }
                                }
                                if let Some(ab) = &about {
                                    chat.about = Some(ab.clone());
                                }
                                if is_business {
                                    chat.is_business = true;
                                }
                                if let Some(cnt) = participant_count {
                                    chat.participant_count = Some(cnt);
                                    chat.subtitle = format!("{cnt} members");
                                }
                                if !participants.is_empty() {
                                    chat.participants = participants
                                        .iter()
                                        .map(|p| {
                                            p.phone_jid
                                                .as_deref()
                                                .map(crate::live::friendly_jid_name)
                                                .unwrap_or_else(|| {
                                                    crate::live::friendly_jid_name(&p.jid)
                                                })
                                        })
                                        .collect();
                                    chat.participant_entries = participants.clone();
                                }
                                if chat.is_group {
                                    recompute_group_chat_statuses(chat, &acc.lid_pn_map);
                                }
                                self.dirty = true;
                            }
                        }
                        if !participants.is_empty()
                            && !accounts_need_sender_refresh.contains(&account_id)
                        {
                            accounts_need_sender_refresh.push(account_id);
                        }
                    }
                }
                LiveEvent::AvatarLoaded {
                    account_id,
                    jid,
                    path,
                } => {
                    let path_str = path.to_string_lossy().to_string();
                    self.avatar_textures.remove(&path_str);
                    self.avatar_lru.remove(&path_str);
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if chat_matches_jid(chat, &jid, None, &acc.lid_pn_map) {
                                if chat.avatar_path.as_deref() != Some(path_str.as_str()) {
                                    chat.avatar_path = Some(path_str.clone());
                                    self.dirty = true;
                                }
                            }
                        }
                    }
                }
                LiveEvent::PresenceUpdate {
                    account_id,
                    jid,
                    presence_text,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if !chat.is_group && chat_matches_jid(chat, &jid, None, &acc.lid_pn_map)
                            {
                                chat.presence_text = Some(presence_text.clone());
                                chat.subtitle = presence_text.clone();
                            }
                        }
                    }
                }
                LiveEvent::UserAboutUpdate {
                    account_id,
                    jid,
                    about,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if !chat.is_group
                                && chat_matches_jid(chat, &jid, None, &acc.lid_pn_map)
                                && chat.about.as_deref() != Some(about.as_str())
                            {
                                chat.about = Some(about.clone());
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::InboundMessage {
                    account_id,
                    chat_jid,
                    alt_jid,
                    chat_name,
                    is_group,
                    msg,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    self.ingest_inbound_message(
                        account_id, chat_jid, alt_jid, chat_name, is_group, *msg, false,
                    );
                }
                LiveEvent::MessageEdited {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                    new_body,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = new_body;
                                m.edited = true;
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::MessageRevoked {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = "This message was deleted".to_owned();
                                m.media_path = None;
                                m.media_caption = None;
                                m.media_spec = None;
                                m.attachment = None;
                                m.voice_note = None;
                                m.location = None;
                                m.contact_card = None;
                                m.poll = None;
                                m.voice_transcript = None;
                                m.translated_body = None;
                                m.reactions.clear();
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::ReactionReceived {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                    emoji,
                } => {
                    self.apply_incoming_reaction(
                        account_id,
                        &chat_jid,
                        alt_jid.as_deref(),
                        &target_wa_id,
                        &emoji,
                    );
                }
                LiveEvent::ChatStateSync {
                    account_id,
                    jid,
                    pinned,
                    muted,
                    archived,
                    mark_read,
                    deleted,
                    cleared,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if deleted {
                            acc.chats
                                .retain(|c| !chat_matches_jid(c, &jid, None, &acc.lid_pn_map));
                            if acc
                                .active_chat_id
                                .is_some_and(|cid| !acc.chats.iter().any(|c| c.id == cid))
                            {
                                acc.active_chat_id = acc.chats.first().map(|c| c.id);
                            }
                            self.dirty = true;
                        } else if let Some(chat) = acc
                            .chats
                            .iter_mut()
                            .find(|c| chat_matches_jid(c, &jid, None, &acc.lid_pn_map))
                        {
                            if let Some(p) = pinned {
                                chat.pinned = p;
                            }
                            if let Some(m) = muted {
                                chat.muted = m;
                            }
                            if let Some(a) = archived {
                                chat.archived = a;
                            }
                            if let Some(read) = mark_read {
                                chat.unread_count = if read { 0 } else { chat.unread_count.max(1) };
                            }
                            if cleared {
                                chat.messages.clear();
                                chat.unread_count = 0;
                            }
                            self.dirty = true;
                        }
                    }
                }
                LiveEvent::TypingUpdate {
                    account_id,
                    chat_jid,
                    alt_jid,
                    typing,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            chat.typing_text = typing;
                        }
                    }
                }
                LiveEvent::ReceiptUpdate {
                    account_id,
                    chat_jid,
                    alt_jid,
                    actor_jid,
                    actor_alt_jid,
                    wa_ids,
                    status,
                    timestamp_secs,
                } => {
                    let mut matched_ids: HashSet<String> = HashSet::new();
                    let mut need_group_meta: Option<String> = None;
                    let my_digits = self.account_own_digits(account_id);
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let (Some(aj), Some(aa)) = (&actor_jid, &actor_alt_jid) {
                            record_lid_pn_pair(&mut acc.lid_pn_map, aj, aa, false);
                        }
                        let matched_chat_idx = acc.chats.iter().position(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        });
                        let mut target_chat_indices: Vec<usize> = Vec::new();
                        if let Some(idx) = matched_chat_idx {
                            target_chat_indices.push(idx);
                        }
                        for idx in 0..acc.chats.len() {
                            if Some(idx) != matched_chat_idx {
                                target_chat_indices.push(idx);
                            }
                        }

                        for idx in target_chat_indices {
                            let is_primary = Some(idx) == matched_chat_idx;
                            let chat = &mut acc.chats[idx];
                            let is_group = chat.is_group;
                            let expected_others = group_expected_others(chat);
                            let mut max_read_ts: Option<i64> = None;
                            let mut any_matched_here = false;
                            let scan_limit = if is_primary { usize::MAX } else { 120 };
                            for m in chat.messages.iter_mut().rev().take(scan_limit) {
                                if !m.outgoing {
                                    continue;
                                }
                                let Some(mid_str) = m.wa_id.as_deref() else {
                                    continue;
                                };
                                if wa_ids.iter().any(|w| w == mid_str) {
                                    let mid_owned = mid_str.to_owned();
                                    any_matched_here = true;
                                    if apply_receipt_to_message(
                                        m,
                                        is_group,
                                        expected_others,
                                        &my_digits,
                                        actor_jid.as_deref(),
                                        actor_alt_jid.as_deref(),
                                        &acc.lid_pn_map,
                                        status,
                                        timestamp_secs,
                                    ) {
                                        self.dirty = true;
                                    }
                                    if !is_group
                                        && matches!(
                                            status,
                                            DeliveryStatus::Read | DeliveryStatus::Played
                                        )
                                    {
                                        max_read_ts =
                                            Some(max_read_ts.map_or(m.timestamp_secs, |t| {
                                                t.max(m.timestamp_secs)
                                            }));
                                    }
                                    matched_ids.insert(mid_owned);
                                }
                            }
                            if any_matched_here && is_group && expected_others.is_none() {
                                need_group_meta = chat.wa_jid.clone();
                            }
                            // In 1-on-1 chats, reading a message means all earlier outgoing
                            // messages in that chat have also been read (never Played).
                            if let Some(read_ts) = max_read_ts {
                                if !is_group {
                                    for m in chat.messages.iter_mut().rev() {
                                        if m.outgoing && m.timestamp_secs <= read_ts {
                                            if m.wa_id
                                                .as_deref()
                                                .is_some_and(|w| matched_ids.contains(w))
                                            {
                                                continue;
                                            }
                                            let next = m.status.advance(DeliveryStatus::Read);
                                            if next == m.status {
                                                break;
                                            }
                                            m.status = next;
                                            if timestamp_secs > 0 {
                                                if m.direct_read_at.is_none() {
                                                    m.direct_read_at = Some(timestamp_secs);
                                                }
                                                if m.direct_delivered_at.is_none() {
                                                    m.direct_delivered_at = Some(timestamp_secs);
                                                }
                                            }
                                            self.dirty = true;
                                        }
                                    }
                                }
                            }
                            if matched_ids.len() >= wa_ids.len() || (is_primary && any_matched_here)
                            {
                                break;
                            }
                        }
                    }

                    if let Some(gjid) = need_group_meta {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::FetchContactDetails {
                                account_id,
                                jid: gjid,
                                alt_jid: None,
                                is_group: true,
                            });
                        }
                    }

                    // Buffer any receipt whose message hasn't received its wa_id yet.
                    for wid in wa_ids {
                        if !matched_ids.contains(&wid) && !wid.is_empty() {
                            if self.pending_receipts.len() > 256 {
                                self.pending_receipts.clear();
                            }
                            self.pending_receipts
                                .entry((account_id, wid))
                                .or_default()
                                .push((
                                    actor_jid.clone(),
                                    actor_alt_jid.clone(),
                                    status,
                                    timestamp_secs,
                                ));
                        }
                    }
                }
                LiveEvent::MessageSent {
                    account_id,
                    local_msg_id,
                    wa_id,
                    ok,
                    error,
                } => {
                    if ok {
                        let buffered = wa_id.as_ref().and_then(|wid| {
                            self.pending_receipts.remove(&(account_id, wid.clone()))
                        });
                        let my_digits = self.account_own_digits(account_id);
                        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                            'outer: for chat in &mut acc.chats {
                                let is_group = chat.is_group;
                                let expected_others = group_expected_others(chat);
                                for m in chat.messages.iter_mut().rev() {
                                    if m.id == local_msg_id {
                                        if let Some(ref real_wa_id) = wa_id {
                                            m.wa_id = Some(real_wa_id.clone());
                                        }
                                        m.status = m.status.advance(DeliveryStatus::Sent);
                                        if let Some(list) = buffered {
                                            for (aj, aa, st, ts) in list {
                                                apply_receipt_to_message(
                                                    m,
                                                    is_group,
                                                    expected_others,
                                                    &my_digits,
                                                    aj.as_deref(),
                                                    aa.as_deref(),
                                                    &acc.lid_pn_map,
                                                    st,
                                                    ts,
                                                );
                                            }
                                        }
                                        self.dirty = true;
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    } else {
                        let err = error.unwrap_or_else(|| "Unknown send error".to_owned());
                        self.log(
                            "WARN",
                            format!("Send failed on account #{account_id}: {err}"),
                        );
                        self.push_toast("Message Not Sent", err, format!("Account #{account_id}"));
                    }
                }
                LiveEvent::MediaDownloaded {
                    account_id,
                    chat_jid,
                    wa_id,
                    local_path,
                    saved_download_path,
                    filename,
                    size_bytes,
                    auto_play_voice,
                    refreshed_direct_path,
                } => {
                    self.media_auto_inflight
                        .remove(&(account_id, wa_id.clone()));
                    self.media_auto_failed_at
                        .remove(&(account_id, wa_id.clone()));
                    let path_str = local_path.to_string_lossy().into_owned();
                    self.media_textures.remove(&path_str);
                    self.media_lru.remove(&path_str);
                    self.img_inflight.remove(&(false, path_str.clone()));
                    let mut voice_msg_id: Option<u64> = None;
                    let mut old_media_path: Option<String> = None;
                    let mut updated_msg_id: Option<u64> = None;
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, None, &acc.lid_pn_map)
                                || c.messages
                                    .iter()
                                    .any(|m| m.wa_id.as_deref() == Some(wa_id.as_str()))
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(wa_id.as_str()))
                            {
                                if m.media_path.as_deref() != Some(path_str.as_str()) {
                                    old_media_path = m.media_path.clone();
                                }
                                updated_msg_id = Some(m.id);
                                m.media_path = Some(path_str.clone());
                                if let Some(ref fresh_dp) = refreshed_direct_path {
                                    if let Some(ref mut spec) = m.media_spec {
                                        spec.direct_path = fresh_dp.clone();
                                    }
                                }
                                if m.media_caption.as_deref() == Some("Sticker")
                                    && !acc.saved_stickers.contains(&path_str)
                                {
                                    acc.saved_stickers.insert(0, path_str.clone());
                                    if acc.saved_stickers.len() > 64 {
                                        acc.saved_stickers.truncate(64);
                                    }
                                }
                                if auto_play_voice {
                                    voice_msg_id = Some(m.id);
                                }
                                self.dirty = true;
                            }
                        }
                    }
                    if let Some(old_p) = old_media_path {
                        self.media_textures.remove(&old_p);
                        self.media_lru.remove(&old_p);
                        self.img_inflight.remove(&(false, old_p));
                    }
                    if let Some(mid) = updated_msg_id {
                        self.conv_row_heights.remove(&mid);
                    }
                    if let Some(dl_path) = saved_download_path {
                        self.record_download_at(&filename, size_bytes, &dl_path.to_string_lossy());
                    }
                    if self.pending_open_video_wa_id.as_deref() == Some(wa_id.as_str()) {
                        self.pending_open_video_wa_id = None;
                        crate::desktop_services::open_local_file(&local_path);
                    }
                    if let Some(mid) = voice_msg_id {
                        if self.audio_player.play(&local_path, 0.0, self.voice_speed) {
                            self.playing_voice_id = Some(mid);
                            self.voice_progress = 0.0;
                        } else {
                            self.push_toast(
                                "Audio Saved",
                                format!("Voice note saved to {}", local_path.display()),
                                "Audio",
                            );
                        }
                    }
                }
                LiveEvent::MediaDownloadFailed {
                    account_id,
                    wa_id,
                    error,
                    silent,
                } => {
                    self.media_auto_inflight
                        .remove(&(account_id, wa_id.clone()));
                    let entry = self
                        .media_auto_failed_at
                        .entry((account_id, wa_id.clone()))
                        .or_insert((Instant::now(), 0));
                    entry.0 = Instant::now();
                    entry.1 = entry.1.saturating_add(1);
                    self.log(
                        "WARN",
                        format!(
                            "Media download failed ({wa_id}) on account #{account_id}: {error}"
                        ),
                    );
                    if !silent {
                        self.push_toast(
                            "Media Download Failed",
                            error,
                            format!("Account #{account_id}"),
                        );
                    }
                }
                LiveEvent::PollCreated {
                    account_id,
                    chat_jid,
                    wa_id,
                    question,
                    options,
                    selectable_count,
                    secret,
                    creator_jid,
                } => {
                    let msg_id = self.alloc_id();
                    let now_secs = chrono::Utc::now().timestamp();
                    let time_label = now_hhmm();
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc
                            .chats
                            .iter_mut()
                            .find(|c| chat_matches_jid(c, &chat_jid, None, &acc.lid_pn_map))
                        {
                            let poll = SharedPoll {
                                question: question.clone(),
                                options,
                                selectable_count,
                                secret,
                                creator_jid: Some(creator_jid),
                                votes: std::collections::HashMap::new(),
                                my_votes: Vec::new(),
                            };
                            chat.messages.push(Message {
                                id: msg_id,
                                wa_id: Some(wa_id),
                                sender: "You".to_owned(),
                                sender_jid: None,
                                outgoing: true,
                                timestamp_secs: now_secs,
                                timestamp: time_label.clone(),
                                date_header: None,
                                body: question,
                                status: DeliveryStatus::Sent,
                                edited: false,
                                starred: false,
                                reply_to: None,
                                attachment: None,
                                voice_note: None,
                                media_caption: None,
                                media_path: None,
                                media_spec: None,
                                location: None,
                                contact_card: None,
                                poll: Some(poll),
                                voice_transcript: None,
                                translated_body: None,
                                delivered_by: Vec::new(),
                                read_by: Vec::new(),
                                played_by: Vec::new(),
                                delivered_at: HashMap::new(),
                                read_at: HashMap::new(),
                                played_at: HashMap::new(),
                                direct_delivered_at: None,
                                direct_read_at: None,
                                direct_played_at: None,
                                reactions: vec![],
                            });
                            chat.last_timestamp_secs = now_secs;
                            chat.last_time = time_label;
                            update_trailing_date_header(&mut chat.messages);
                            self.dirty = true;
                        }
                    }
                }
                LiveEvent::PollVotesUpdated {
                    account_id,
                    chat_jid,
                    poll_msg_id,
                    voter_jid,
                    selected_options,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc
                            .chats
                            .iter_mut()
                            .find(|c| chat_matches_jid(c, &chat_jid, None, &acc.lid_pn_map))
                        {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(poll_msg_id.as_str()))
                            {
                                if let Some(poll) = m.poll.as_mut() {
                                    poll.votes
                                        .insert(voter_jid.clone(), selected_options.clone());
                                    if voter_jid == "me" {
                                        poll.my_votes = selected_options;
                                    }
                                    self.dirty = true;
                                }
                            }
                        }
                    }
                }
                LiveEvent::StatusReceived { account_id, update } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        let sender_name = resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            Some(&update.sender_jid),
                            None,
                        )
                        .unwrap_or_else(|| update.sender_name.clone());
                        let mut stored = update;
                        stored.sender_name = sender_name;
                        acc.status_updates.retain(|s| s.id != stored.id);
                        acc.status_updates.insert(0, stored);
                        let cutoff = chrono::Utc::now().timestamp() - 48 * 3600;
                        acc.status_updates.retain(|s| s.timestamp_secs >= cutoff);
                        if acc.status_updates.len() > 100 {
                            acc.status_updates.truncate(100);
                        }
                        self.dirty = true;
                    }
                }
                LiveEvent::GroupCreated {
                    account_id,
                    group_jid,
                    subject,
                } => {
                    let chat_id = self.alloc_id();
                    let now_secs = chrono::Utc::now().timestamp();
                    let time_label = now_hhmm();
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if !acc
                            .chats
                            .iter()
                            .any(|c| c.wa_jid.as_deref() == Some(group_jid.as_str()))
                        {
                            acc.chats.insert(
                                0,
                                Chat {
                                    id: chat_id,
                                    wa_jid: Some(group_jid.clone()),
                                    alt_jid: None,
                                    name: subject.clone(),
                                    nickname: None,
                                    initials: make_initials(&subject),
                                    phone: group_jid.clone(),
                                    subtitle: "Group chat".to_owned(),
                                    about: None,
                                    presence_text: None,
                                    participant_count: None,
                                    participants: Vec::new(),
                                    participant_entries: Vec::new(),
                                    avatar_path: None,
                                    is_business: false,
                                    is_group: true,
                                    pinned: false,
                                    muted: false,
                                    muted_until_secs: None,
                                    archived: false,
                                    favorite: false,
                                    favorite_order: 0,
                                    notes: String::new(),
                                    folders: Vec::new(),
                                    pinned_message_id: None,
                                    custom_wallpaper_path: None,
                                    disappearing_secs: 0,
                                    notify_sound: None,
                                    read_receipt_mode: crate::model::ReadReceiptMode::Default,
                                    unread_count: 0,
                                    typing_text: None,
                                    avatar_seed: hash_seed(&group_jid),
                                    last_timestamp_secs: now_secs,
                                    last_time: time_label,
                                    messages: Vec::new(),
                                    draft: String::new(),
                                },
                            );
                            acc.active_chat_id = Some(chat_id);
                            self.dirty = true;
                        }
                    }
                    if let Some(live) = &self.live {
                        live.send(LiveCommand::FetchContactDetails {
                            account_id,
                            jid: group_jid,
                            alt_jid: None,
                            is_group: true,
                        });
                    }
                    self.push_toast(
                        "Group Created",
                        format!("Created group '{subject}'."),
                        "Groups",
                    );
                }
                LiveEvent::GroupInviteLink {
                    account_id,
                    group_jid: _,
                    link,
                } => {
                    #[cfg(not(target_os = "android"))]
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(link.clone());
                    }
                    #[cfg(target_os = "android")]
                    crate::android_bridge::copy_to_clipboard(&link);
                    self.push_toast(
                        "Invite Link Copied",
                        format!("Copied invite link for account #{account_id}: {link}"),
                        "Groups",
                    );
                }
                LiveEvent::GroupAdminResult {
                    account_id,
                    group_jid,
                    message,
                    left_group,
                } => {
                    if left_group {
                        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                            acc.chats
                                .retain(|c| c.wa_jid.as_deref() != Some(group_jid.as_str()));
                            if acc
                                .active_chat_id
                                .is_some_and(|id| !acc.chats.iter().any(|c| c.id == id))
                            {
                                acc.active_chat_id = acc.chats.first().map(|c| c.id);
                            }
                            self.dirty = true;
                        }
                    } else if !group_jid.is_empty() && group_jid.ends_with("@g.us") {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::FetchContactDetails {
                                account_id,
                                jid: group_jid,
                                alt_jid: None,
                                is_group: true,
                            });
                        }
                    }
                    self.push_toast("Group Updated", message, "Groups");
                }
                LiveEvent::ServerReadReceiptsState {
                    account_id,
                    enabled,
                } => {
                    self.server_read_receipts.insert(account_id, enabled);
                    if !enabled
                        && self.settings.keep_receiving_read_receipts
                        && self.any_chat_hiding_read_receipts()
                        && self.server_read_receipt_sync_sent.insert(account_id)
                    {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::SyncServerReadReceipts {
                                account_id,
                                ensure_enabled: true,
                            });
                        }
                    }
                }
                LiveEvent::ServerLastSeenState {
                    account_id,
                    enabled,
                } => {
                    self.server_last_seen.insert(account_id, enabled);
                    if !enabled
                        && self.settings.hide_my_online_status
                        && self.settings.keep_seeing_others_last_seen
                        && self.server_last_seen_sync_sent.insert(account_id)
                    {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::SyncServerLastSeen {
                                account_id,
                                ensure_enabled: true,
                            });
                        }
                    }
                }
                LiveEvent::ContactsSyncComplete { account_id, synced } => {
                    self.contacts_sync_inflight.remove(&account_id);
                    let count = self
                        .accounts
                        .iter()
                        .find(|a| a.id == account_id)
                        .map(|a| collect_synced_contacts(a).len())
                        .unwrap_or(0);
                    self.log(
                        "INFO",
                        format!(
                            "Contact sync {} on account #{account_id} ({count} contacts ready).",
                            if synced { "finished" } else { "completed" }
                        ),
                    );
                }
                LiveEvent::HistoryFetchResult {
                    account_id,
                    chat_jid,
                    ok,
                    error,
                } => {
                    if !ok {
                        if let Some(st) = self
                            .history_fetch_meta
                            .get_mut(&(account_id, chat_jid.clone()))
                        {
                            st.inflight_since = None;
                            st.auto_continue = false;
                        }
                        if let Some(err) = error {
                            self.log(
                                "WARN",
                                format!("History request for {chat_jid} (#{account_id}): {err}"),
                            );
                        }
                    }
                }
                LiveEvent::Log { level, message } => {
                    self.log(level, message);
                }
            }
        }

        for acc_id in accounts_need_dedup {
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == acc_id) {
                merge_duplicate_chats(acc);
            }
        }
        for acc_id in accounts_need_sender_refresh {
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == acc_id) {
                refresh_group_message_senders(acc);
            }
        }
    }

    fn ingest_history_batch(
        &mut self,
        account_id: u64,
        batch: Vec<LiveChatSync>,
        pushnames: Vec<(String, String)>,
        lid_pn_mappings: Vec<(String, String)>,
    ) {
        let mut allocs: Vec<u64> = Vec::new();
        let needed: usize = batch.iter().map(|c| 1 + c.messages.len()).sum();
        for _ in 0..needed {
            allocs.push(self.alloc_id());
        }
        let mut ids = allocs.into_iter();

        let mut repaired_jids: HashSet<String> = HashSet::new();
        for item in &batch {
            if self
                .history_repair_inflight
                .remove(&(account_id, item.jid.clone()))
            {
                repaired_jids.insert(item.jid.clone());
            }
        }

        let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) else {
            return;
        };

        for (pn, lid) in lid_pn_mappings {
            record_lid_pn_pair(&mut acc.lid_pn_map, &pn, &lid, true);
        }
        for (jid, pname) in pushnames {
            acc.contact_names.entry(jid).or_insert(pname);
        }

        // First live history sync replaces offline sample placeholder chats cleanly
        if !acc.live_synced {
            acc.chats.clear();
            acc.active_chat_id = None;
            acc.live_synced = true;
        }

        let mut batch_outcomes: Vec<(String, Option<String>, Option<String>, u64, usize)> =
            Vec::new();
        for item in batch {
            let item_jid_key = item.jid.clone();
            let item_alt_key = item.alt_jid.clone();
            if let Some(alt) = &item.alt_jid {
                record_lid_pn_pair(&mut acc.lid_pn_map, &item.jid, alt, false);
            }
            let resolved_name = if !item.is_group {
                resolve_saved_name(
                    &acc.contact_names,
                    &acc.lid_pn_map,
                    Some(item.jid.as_str()),
                    item.alt_jid.as_deref(),
                )
                .unwrap_or_else(|| item.name.clone())
            } else {
                item.name.clone()
            };

            let mut added_count: usize = 0;
            let mut matched_chat_wa_jid: Option<String> = None;
            let chat_id = if let Some(existing) = acc
                .chats
                .iter_mut()
                .find(|c| chat_matches_jid(c, &item.jid, item.alt_jid.as_deref(), &acc.lid_pn_map))
            {
                matched_chat_wa_jid = existing.wa_jid.clone();
                if !resolved_name.is_empty() && !resolved_name.starts_with('+') {
                    existing.name = resolved_name.clone();
                    existing.initials = make_initials(&resolved_name);
                }
                assign_chat_alt_jid(existing, item.alt_jid.as_deref(), &acc.lid_pn_map);
                if let Some(pn) =
                    best_phone_from_jids(existing.wa_jid.as_deref(), existing.alt_jid.as_deref())
                {
                    existing.phone = pn;
                }
                existing.unread_count = existing.unread_count.max(item.unread_count);
                existing.pinned = item.pinned;
                existing.muted = item.muted;
                existing.archived = item.archived;
                let mut wa_id_index: HashMap<String, usize> =
                    HashMap::with_capacity(existing.messages.len());
                for (idx, m) in existing.messages.iter().enumerate() {
                    if let Some(wid) = m.wa_id.as_deref().filter(|w| !w.is_empty()) {
                        wa_id_index.insert(wid.to_owned(), idx);
                    }
                }
                let mut added_any = false;
                for lm in item.messages {
                    if !lm.outgoing {
                        if let Some(sj) = lm.sender_jid.as_deref() {
                            if !lm.sender.trim().is_empty()
                                && !looks_like_raw_number(&lm.sender)
                                && lm.sender != resolved_name
                            {
                                acc.contact_names
                                    .entry(sj.to_owned())
                                    .or_insert_with(|| lm.sender.clone());
                            }
                        }
                    }
                    let resolved_sender = if lm.outgoing {
                        "You".to_owned()
                    } else if existing.is_group {
                        resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            lm.sender_jid.as_deref(),
                            lm.sender_alt_jid.as_deref(),
                        )
                        .unwrap_or_else(|| lm.sender.clone())
                    } else {
                        lm.sender.clone()
                    };

                    // If this historical message is already saved in state.json, merge its
                    // per-user receipts, sender_jid, resolved sender, and status rather than skipping!
                    if !lm.wa_id.is_empty() {
                        if let Some(&prev_idx) = wa_id_index.get(lm.wa_id.as_str()) {
                            let prev = &mut existing.messages[prev_idx];
                            if prev.sender_jid.is_none() && lm.sender_jid.is_some() {
                                prev.sender_jid = lm.sender_jid.clone();
                            }
                            if !prev.outgoing
                                && !resolved_sender.trim().is_empty()
                                && resolved_sender != existing.name
                                && (prev.sender == existing.name
                                    || (looks_like_raw_number(&prev.sender)
                                        && !looks_like_raw_number(&resolved_sender)))
                            {
                                prev.sender = resolved_sender;
                            }
                            for u in &lm.read_by {
                                let c = canonical_actor_key(u, None, &acc.lid_pn_map);
                                push_unique_actor(&mut prev.read_by, &c, &acc.lid_pn_map);
                                push_unique_actor(&mut prev.delivered_by, &c, &acc.lid_pn_map);
                            }
                            for u in &lm.delivered_by {
                                let c = canonical_actor_key(u, None, &acc.lid_pn_map);
                                push_unique_actor(&mut prev.delivered_by, &c, &acc.lid_pn_map);
                            }
                            if prev.outgoing {
                                prev.status = prev.status.advance(lm.status);
                            }
                            if prev.reactions.is_empty() && !lm.reactions.is_empty() {
                                prev.reactions = lm.reactions;
                            }
                            if backfill_and_invalidate_media(
                                prev,
                                lm.media_spec.as_ref(),
                                lm.media_path.as_ref(),
                                &mut self.media_textures,
                                &mut self.media_lru,
                                &mut self.img_inflight,
                                &mut self.conv_row_heights,
                            ) {
                                self.dirty = true;
                            }
                            continue;
                        }
                    }
                    added_any = true;
                    added_count += 1;
                    let mut reply_to = lm.reply_to;
                    if let Some(qr) = reply_to.as_mut() {
                        if let Some(resolved) = resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            qr.participant.as_deref(),
                            None,
                        ) {
                            qr.author = resolved;
                        }
                    }
                    let new_msg_idx = existing.messages.len();
                    if !lm.wa_id.is_empty() {
                        wa_id_index.insert(lm.wa_id.clone(), new_msg_idx);
                    }
                    existing.messages.push(Message {
                        id: ids.next().unwrap_or(0),
                        wa_id: Some(lm.wa_id),
                        sender: resolved_sender,
                        sender_jid: lm.sender_jid,
                        outgoing: lm.outgoing,
                        timestamp_secs: lm.timestamp_secs,
                        timestamp: lm.time_label,
                        date_header: None,
                        body: lm.body,
                        status: lm.status,
                        edited: false,
                        starred: false,
                        reply_to,
                        attachment: lm.attachment,
                        voice_note: lm.voice_note,
                        media_caption: lm.media_caption,
                        media_path: lm.media_path,
                        media_spec: lm.media_spec,
                        location: lm.location,
                        contact_card: lm.contact_card,
                        poll: lm.poll,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: lm.delivered_by,
                        read_by: lm.read_by,
                        played_by: lm.played_by,
                        delivered_at: lm.delivered_at,
                        read_at: lm.read_at,
                        played_at: lm.played_at,
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: lm.reactions,
                    });
                }
                if existing.is_group {
                    recompute_group_chat_statuses(existing, &acc.lid_pn_map);
                }
                if added_any {
                    existing.messages.sort_by_key(|m| m.timestamp_secs);
                    rebuild_date_headers(&mut existing.messages);
                }
                if item.last_timestamp_secs >= existing.last_timestamp_secs {
                    existing.last_timestamp_secs = item.last_timestamp_secs;
                }
                if let Some(last_m) = existing.messages.last() {
                    if last_m.timestamp_secs >= existing.last_timestamp_secs {
                        existing.last_timestamp_secs = last_m.timestamp_secs;
                    }
                    if !last_m.timestamp.is_empty() {
                        existing.last_time = last_m.timestamp.clone();
                    }
                }
                existing.id
            } else {
                let new_chat_id = ids.next().unwrap_or(0);
                let mut messages = Vec::new();
                for lm in item.messages {
                    if !lm.outgoing {
                        if let Some(sj) = lm.sender_jid.as_deref() {
                            if !lm.sender.trim().is_empty()
                                && !looks_like_raw_number(&lm.sender)
                                && lm.sender != resolved_name
                            {
                                acc.contact_names
                                    .entry(sj.to_owned())
                                    .or_insert_with(|| lm.sender.clone());
                            }
                        }
                    }
                    let resolved_sender = if lm.outgoing {
                        "You".to_owned()
                    } else if item.is_group {
                        resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            lm.sender_jid.as_deref(),
                            lm.sender_alt_jid.as_deref(),
                        )
                        .unwrap_or_else(|| lm.sender.clone())
                    } else {
                        lm.sender.clone()
                    };
                    let mut reply_to = lm.reply_to;
                    if let Some(qr) = reply_to.as_mut() {
                        if let Some(resolved) = resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            qr.participant.as_deref(),
                            None,
                        ) {
                            qr.author = resolved;
                        }
                    }
                    messages.push(Message {
                        id: ids.next().unwrap_or(0),
                        wa_id: Some(lm.wa_id),
                        sender: resolved_sender,
                        sender_jid: lm.sender_jid,
                        outgoing: lm.outgoing,
                        timestamp_secs: lm.timestamp_secs,
                        timestamp: lm.time_label,
                        date_header: None,
                        body: lm.body,
                        status: lm.status,
                        edited: false,
                        starred: false,
                        reply_to,
                        attachment: lm.attachment,
                        voice_note: lm.voice_note,
                        media_caption: lm.media_caption,
                        media_path: lm.media_path,
                        media_spec: lm.media_spec,
                        location: lm.location,
                        contact_card: lm.contact_card,
                        poll: lm.poll,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: lm.delivered_by,
                        read_by: lm.read_by,
                        played_by: lm.played_by,
                        delivered_at: lm.delivered_at,
                        read_at: lm.read_at,
                        played_at: lm.played_at,
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: lm.reactions,
                    });
                }
                messages.sort_by_key(|m| m.timestamp_secs);
                rebuild_date_headers(&mut messages);
                added_count = messages.len();
                let last_ts = item
                    .last_timestamp_secs
                    .max(messages.last().map(|m| m.timestamp_secs).unwrap_or(0));
                let last_time = messages
                    .last()
                    .map(|m| m.timestamp.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| crate::live::format_unix_ts(last_ts).0);
                let initials = make_initials(&resolved_name);
                let seed = hash_seed(&item.jid);
                let valid_alt = item
                    .alt_jid
                    .as_deref()
                    .filter(|a| !item.is_group && is_valid_lid_pn_pair(&item.jid, a))
                    .map(normalize_jid_key);
                let phone = best_phone_from_jids(Some(&item.jid), valid_alt.as_deref())
                    .unwrap_or_else(|| crate::live::friendly_jid_name(&item.jid));
                acc.chats.push(Chat {
                    id: new_chat_id,
                    wa_jid: Some(item.jid),
                    alt_jid: valid_alt,
                    name: resolved_name,
                    nickname: None,
                    initials,
                    phone,
                    subtitle: if item.is_group {
                        "Group chat".to_owned()
                    } else {
                        "WhatsApp".to_owned()
                    },
                    about: None,
                    presence_text: None,
                    participant_count: None,
                    participants: Vec::new(),
                    participant_entries: Vec::new(),
                    avatar_path: None,
                    is_business: false,
                    is_group: item.is_group,
                    pinned: item.pinned,
                    muted: item.muted,
                    muted_until_secs: None,
                    archived: item.archived,
                    favorite: false,
                    favorite_order: 0,
                    notes: String::new(),
                    folders: Vec::new(),
                    pinned_message_id: None,
                    custom_wallpaper_path: None,
                    disappearing_secs: 0,
                    notify_sound: None,
                    read_receipt_mode: crate::model::ReadReceiptMode::Default,
                    unread_count: item.unread_count,
                    typing_text: None,
                    avatar_seed: seed,
                    last_timestamp_secs: last_ts,
                    last_time,
                    messages,
                    draft: String::new(),
                });
                new_chat_id
            };

            if acc.active_chat_id.is_none() {
                acc.active_chat_id = Some(chat_id);
            }
            if !(added_count == 0 && repaired_jids.contains(&item_jid_key)) {
                batch_outcomes.push((
                    item_jid_key,
                    item_alt_key,
                    matched_chat_wa_jid,
                    chat_id,
                    added_count,
                ));
            }
        }
        // Heal any duplicate LID/PN chats and keep conversations sorted with newest activity first
        merge_duplicate_chats(acc);
        acc.chats
            .sort_by_key(|a| std::cmp::Reverse(a.last_timestamp_secs));
        self.dirty = true;

        let chats_to_continue = resolve_history_fetch_outcomes(
            &mut self.history_fetch_meta,
            account_id,
            batch_outcomes,
        );
        for (aid, cid) in chats_to_continue {
            let _ = self.request_chat_older_history(aid, cid, true, false);
        }
        self.pump_full_history_sync();
    }

    #[allow(clippy::too_many_arguments)]
    fn ingest_inbound_message(
        &mut self,
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        chat_name: String,
        is_group: bool,
        lm: LiveMessageData,
        from_journal_replay: bool,
    ) {
        let new_chat_id = self.alloc_id();
        let new_msg_id = self.alloc_id();
        let is_active_account = self.active_account_id == account_id;
        let is_live_connected = self.link_status(account_id).is_connected();
        let my_digits = self.account_own_digits(account_id);
        let away_cfg_enabled = self.settings.away_reply_enabled;
        let away_cfg_only_quiet = self.settings.away_reply_only_quiet_hours;
        let away_cfg_in_quiet = self.in_quiet_hours();
        let away_cfg_msg = self.settings.away_reply_message.trim().to_owned();
        let send_read_receipts = self.settings.send_read_receipts;
        let chat_screen_visible = is_chat_screen_visible(
            self.window_focused,
            self.locked,
            cfg!(target_os = "android"),
            self.view,
            self.mobile_tab,
            self.mobile_show_conversation,
        );
        let mut notify_info: Option<(u64, u64, String, String, String, String)> = None;
        let mut away_reply_target: Option<(u64, u64, String)> = None;
        let mut open_chat_mark_read: Option<(String, String, Option<String>)> = None;
        let mut fetch_group_name_target: Option<(String, Option<String>)> = None;
        let mut play_open_chat_chime = false;

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if !acc.live_synced {
                acc.chats.clear();
                acc.active_chat_id = None;
                acc.live_synced = true;
            }
            if let Some(alt) = &alt_jid {
                record_lid_pn_pair(&mut acc.lid_pn_map, &chat_jid, alt, false);
            }
            let acc_name = acc.name.clone();
            if !lm.outgoing {
                if let Some(sj) = lm.sender_jid.as_deref() {
                    if let Some(sa) = lm.sender_alt_jid.as_deref() {
                        record_lid_pn_pair(&mut acc.lid_pn_map, sj, sa, false);
                    }
                    if !lm.sender.trim().is_empty() && !looks_like_raw_number(&lm.sender) {
                        acc.contact_names
                            .entry(sj.to_owned())
                            .or_insert_with(|| lm.sender.clone());
                        if let Some(sa) = lm.sender_alt_jid.as_deref() {
                            acc.contact_names
                                .entry(sa.to_owned())
                                .or_insert_with(|| lm.sender.clone());
                        }
                    }
                }
            }
            let resolved_sender = if lm.outgoing {
                "You".to_owned()
            } else {
                resolve_saved_name(
                    &acc.contact_names,
                    &acc.lid_pn_map,
                    lm.sender_jid.as_deref(),
                    lm.sender_alt_jid.as_deref(),
                )
                .unwrap_or_else(|| lm.sender.clone())
            };
            let acc_muted = acc.muted;

            let idx =
                if let Some(pos) = acc.chats.iter().position(|c| {
                    chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                }) {
                    pos
                } else {
                    let resolved_name = if !is_group {
                        resolve_saved_name(
                            &acc.contact_names,
                            &acc.lid_pn_map,
                            Some(chat_jid.as_str()),
                            alt_jid.as_deref(),
                        )
                        .unwrap_or(chat_name)
                    } else {
                        chat_name
                    };
                    let initials = make_initials(&resolved_name);
                    let seed = hash_seed(&chat_jid);
                    let valid_alt = alt_jid
                        .as_deref()
                        .filter(|a| !is_group && is_valid_lid_pn_pair(&chat_jid, a))
                        .map(normalize_jid_key);
                    let phone = best_phone_from_jids(Some(&chat_jid), valid_alt.as_deref())
                        .unwrap_or_else(|| crate::live::friendly_jid_name(&chat_jid));
                    acc.chats.insert(
                        0,
                        Chat {
                            id: new_chat_id,
                            wa_jid: Some(chat_jid.clone()),
                            alt_jid: valid_alt,
                            name: resolved_name,
                            nickname: None,
                            initials,
                            phone,
                            subtitle: if is_group {
                                "Group chat".to_owned()
                            } else {
                                "WhatsApp".to_owned()
                            },
                            about: None,
                            presence_text: None,
                            participant_count: None,
                            participants: Vec::new(),
                            participant_entries: Vec::new(),
                            avatar_path: None,
                            is_business: false,
                            is_group,
                            pinned: false,
                            muted: false,
                            muted_until_secs: None,
                            archived: false,
                            favorite: false,
                            favorite_order: 0,
                            notes: String::new(),
                            folders: Vec::new(),
                            pinned_message_id: None,
                            custom_wallpaper_path: None,
                            disappearing_secs: 0,
                            notify_sound: None,
                            read_receipt_mode: crate::model::ReadReceiptMode::Default,
                            unread_count: 0,
                            typing_text: None,
                            avatar_seed: seed,
                            last_timestamp_secs: lm.timestamp_secs,
                            last_time: lm.time_label.clone(),
                            messages: Vec::new(),
                            draft: String::new(),
                        },
                    );
                    0
                };

            let chat = &mut acc.chats[idx];
            if !assign_chat_alt_jid(chat, alt_jid.as_deref(), &acc.lid_pn_map) {
                assign_chat_alt_jid(chat, Some(chat_jid.as_str()), &acc.lid_pn_map);
            }
            if !lm.wa_id.is_empty() {
                if let Some(prev) = chat
                    .messages
                    .iter_mut()
                    .find(|m| m.wa_id.as_deref() == Some(lm.wa_id.as_str()))
                {
                    if backfill_and_invalidate_media(
                        prev,
                        lm.media_spec.as_ref(),
                        lm.media_path.as_ref(),
                        &mut self.media_textures,
                        &mut self.media_lru,
                        &mut self.img_inflight,
                        &mut self.conv_row_heights,
                    ) {
                        self.dirty = true;
                    }
                    return;
                }
            }
            let buffered_receipts = if lm.outgoing && !lm.wa_id.is_empty() {
                self.pending_receipts
                    .remove(&(account_id, lm.wa_id.clone()))
            } else {
                None
            };
            let is_group_chat = chat.is_group;
            let expected_others = group_expected_others(chat);
            // Deduplicate our own outgoing echo if it arrives before MessageSent populated wa_id
            if lm.outgoing {
                let ts = lm.timestamp_secs;
                let media_spec = lm.media_spec.clone();
                let media_path = lm.media_path.clone();
                if let Some(local_dup) = chat.messages.iter_mut().rev().take(6).find(|m| {
                    let kind_matches = if lm.voice_note.is_some() {
                        m.voice_note.is_some()
                    } else if lm.attachment.is_some() {
                        m.attachment.is_some()
                    } else if lm.location.is_some() {
                        m.location.is_some() || (m.body.is_empty() && lm.body == "Location shared")
                    } else if lm.media_caption.is_some() {
                        m.media_caption.is_some() || m.media_path.is_some()
                    } else {
                        m.body == lm.body
                    };
                    m.outgoing
                        && m.wa_id.is_none()
                        && kind_matches
                        && (ts - m.timestamp_secs).abs() <= 120
                }) {
                    apply_outgoing_echo_metadata(
                        local_dup,
                        &lm.wa_id,
                        ts,
                        buffered_receipts,
                        is_group_chat,
                        expected_others,
                        &my_digits,
                        &acc.lid_pn_map,
                        media_spec.as_ref(),
                        media_path.as_ref(),
                        &mut self.media_textures,
                        &mut self.media_lru,
                        &mut self.img_inflight,
                        &mut self.conv_row_heights,
                    );
                    self.dirty = true;
                    return;
                }
            }

            let is_open_chat =
                is_active_account && acc.active_chat_id == Some(chat.id) && chat_screen_visible;
            let preview_text = if !lm.body.trim().is_empty() {
                lm.body.clone()
            } else if let Some(cap) = &lm.media_caption {
                cap.clone()
            } else if let Some(att) = &lm.attachment {
                format!("File: {}", att.filename)
            } else if lm.voice_note.is_some() {
                "Voice message".to_owned()
            } else {
                "New message".to_owned()
            };
            let is_recent_msg = chrono::Utc::now().timestamp() - lm.timestamp_secs <= 300;
            play_open_chat_chime =
                !lm.outgoing && is_open_chat && !from_journal_replay && is_recent_msg && !acc_muted && !chat.muted;
            if is_group_chat && looks_like_raw_number(&chat.name) && is_live_connected {
                fetch_group_name_target = Some((chat_jid.clone(), alt_jid.clone()));
            }
            if !lm.outgoing && is_open_chat && !from_journal_replay {
                if chat.read_receipt_mode.should_send(send_read_receipts)
                    && is_live_connected
                    && !lm.wa_id.is_empty()
                {
                    if let Some(cjid) = chat.wa_jid.clone() {
                        let sender_j = if is_group_chat {
                            lm.sender_jid.clone()
                        } else {
                            None
                        };
                        open_chat_mark_read = Some((cjid, lm.wa_id.clone(), sender_j));
                    }
                }
            } else if !lm.outgoing && !is_open_chat {
                chat.unread_count += 1;
                if !from_journal_replay && is_recent_msg && !acc_muted && !chat.muted {
                    let display_chat = chat.display_name();
                    let notif_sender = if is_group_chat {
                        let group_label = if looks_like_raw_number(display_chat) {
                            "Group"
                        } else {
                            display_chat
                        };
                        format!("{resolved_sender} · {group_label}")
                    } else {
                        display_chat.to_owned()
                    };
                    notify_info = Some((
                        account_id,
                        chat.id,
                        notif_sender,
                        preview_text,
                        acc_name,
                        lm.wa_id.clone(),
                    ));
                }
            }
            let is_self_chat = !my_digits.is_empty()
                && (jid_user_digits(&chat_jid) == my_digits
                    || alt_jid
                        .as_deref()
                        .is_some_and(|a| jid_user_digits(a) == my_digits)
                    || lm
                        .sender_jid
                        .as_deref()
                        .is_some_and(|s| jid_user_digits(s) == my_digits));
            if !from_journal_replay
                && !is_open_chat
                && !is_self_chat
                && is_live_connected
                && !is_group_chat
                && !acc_muted
                && !chat.muted
            {
                let fresh_for_away = chrono::Utc::now().timestamp() - lm.timestamp_secs <= 120;
                let cooldown_elapsed = self
                    .away_replied_chats
                    .get(&(account_id, chat.id))
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(1800));
                let has_content = !lm.body.trim().is_empty()
                    || lm.media_caption.is_some()
                    || lm.attachment.is_some()
                    || lm.voice_note.is_some();
                if should_send_away_reply(
                    away_cfg_enabled,
                    away_cfg_only_quiet,
                    away_cfg_in_quiet,
                    is_group_chat,
                    lm.outgoing,
                    fresh_for_away,
                    cooldown_elapsed,
                    has_content && !away_cfg_msg.is_empty(),
                ) && chat.wa_jid.is_some()
                {
                    away_reply_target = Some((account_id, chat.id, away_cfg_msg));
                }
            }
            chat.typing_text = None;
            if lm.timestamp_secs >= chat.last_timestamp_secs {
                chat.last_timestamp_secs = lm.timestamp_secs;
                chat.last_time = lm.time_label.clone();
            }
            let needs_sort = chat
                .messages
                .last()
                .is_some_and(|prev| prev.timestamp_secs > lm.timestamp_secs);
            let mut reply_to = lm.reply_to;
            if let Some(qr) = reply_to.as_mut() {
                if let Some(resolved) = resolve_saved_name(
                    &acc.contact_names,
                    &acc.lid_pn_map,
                    qr.participant.as_deref(),
                    None,
                ) {
                    qr.author = resolved;
                }
            }
            let mut new_msg = Message {
                id: new_msg_id,
                wa_id: Some(lm.wa_id),
                sender: resolved_sender,
                sender_jid: lm.sender_jid,
                outgoing: lm.outgoing,
                timestamp_secs: lm.timestamp_secs,
                timestamp: lm.time_label,
                date_header: None,
                body: lm.body,
                status: lm.status,
                edited: false,
                starred: false,
                reply_to,
                attachment: lm.attachment,
                voice_note: lm.voice_note,
                media_caption: lm.media_caption,
                media_path: lm.media_path,
                media_spec: lm.media_spec,
                location: lm.location,
                contact_card: lm.contact_card,
                poll: lm.poll,
                voice_transcript: None,
                translated_body: None,
                delivered_by: lm.delivered_by,
                read_by: lm.read_by,
                played_by: lm.played_by,
                delivered_at: lm.delivered_at,
                read_at: lm.read_at,
                played_at: lm.played_at,
                direct_delivered_at: None,
                direct_read_at: None,
                direct_played_at: None,
                reactions: lm.reactions,
            };
            if let Some(list) = buffered_receipts {
                for (aj, aa, st, ts) in list {
                    apply_receipt_to_message(
                        &mut new_msg,
                        is_group_chat,
                        expected_others,
                        &my_digits,
                        aj.as_deref(),
                        aa.as_deref(),
                        &acc.lid_pn_map,
                        st,
                        ts,
                    );
                }
            }
            chat.messages.push(new_msg);
            if needs_sort {
                chat.messages.sort_by_key(|m| m.timestamp_secs);
                rebuild_date_headers(&mut chat.messages);
            } else {
                update_trailing_date_header(&mut chat.messages);
            }

            // Keep conversation list cleanly ordered by pinned first, then newest activity
            acc.chats.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.last_timestamp_secs.cmp(&a.last_timestamp_secs))
            });
            if acc.active_chat_id.is_none() {
                acc.active_chat_id = acc.chats.first().map(|c| c.id);
            }
        }

        if play_open_chat_chime {
            self.play_open_chat_incoming_sound();
        }
        if let Some((jid, wa_id, sender_jid)) = open_chat_mark_read {
            if let Some(live) = &self.live {
                live.send(LiveCommand::MarkRead {
                    account_id,
                    jid,
                    wa_ids: vec![wa_id],
                    sender_jid,
                });
            }
        }
        if let Some((gjid, galt)) = fetch_group_name_target {
            if self.requested_group_names.insert((account_id, gjid.clone())) {
                if let Some(live) = &self.live {
                    live.send(LiveCommand::FetchContactDetails {
                        account_id,
                        jid: gjid,
                        alt_jid: galt,
                        is_group: true,
                    });
                }
            }
        }
        if let Some((acc_id, cid, title, body, acc_name, wa_id)) = notify_info {
            if !crate::live::take_bg_notified(&wa_id) {
                self.notify_incoming_message(acc_id, cid, &title, &body, &acc_name);
            }
        }
        if let Some((acc_id, cid, reply_text)) = away_reply_target {
            self.send_quick_reply_internal(acc_id, cid, &reply_text, false, true);
            self.away_replied_chats
                .insert((acc_id, cid), Instant::now());
        }
        self.dirty = true;
    }

    pub fn palette(&self, ctx: &egui::Context) -> Palette {
        let system_dark = ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or(true);
        Palette::for_theme(
            self.settings.theme,
            self.settings.darkness_depth,
            system_dark,
        )
        .with_accent(self.settings.accent)
    }

    pub fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.logs.push(LogEntry {
            time: now_hhmm(),
            level,
            message: msg.into(),
        });
        if self.logs.len() > 120 {
            self.logs.drain(0..20);
        }
    }

    pub fn push_toast(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        account: impl Into<String>,
    ) {
        let id = self.alloc_id();
        self.toasts.push(ToastNotification {
            id,
            title: title.into(),
            body: body.into(),
            account_name: account.into(),
            created_at: self.last_time_sec,
            reply_target: None,
            reply_draft: String::new(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn push_message_toast(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        account: impl Into<String>,
        account_id: u64,
        chat_id: u64,
    ) {
        let id = self.alloc_id();
        self.toasts.push(ToastNotification {
            id,
            title: title.into(),
            body: body.into(),
            account_name: account.into(),
            created_at: self.last_time_sec,
            reply_target: Some((account_id, chat_id)),
            reply_draft: String::new(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        if self.last_save_at.elapsed() < std::time::Duration::from_millis(1250) {
            return;
        }
        self.flush_save_async();
    }

    pub fn save_if_dirty_in_ui(&mut self, ctx: &egui::Context) {
        if !self.dirty {
            return;
        }
        // Defer background save-state cloning while user is touching or scrolling so frames stay silky
        let interacting =
            ctx.input(|i| i.pointer.any_down() || i.smooth_scroll_delta != egui::Vec2::ZERO);
        if interacting {
            ctx.request_repaint_after(std::time::Duration::from_millis(600));
            return;
        }
        let min_interval = if cfg!(target_os = "android") {
            std::time::Duration::from_millis(6000)
        } else {
            std::time::Duration::from_millis(3000)
        };
        let elapsed = self.last_save_at.elapsed();
        if elapsed < min_interval {
            ctx.request_repaint_after(min_interval - elapsed);
            return;
        }
        self.flush_save_async();
    }

    pub fn flush_save_async(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.last_save_at = std::time::Instant::now();
        crate::live::set_bg_app_locked(self.locked);
        crate::live::sync_bg_notify_config(&self.settings, &self.accounts);
        let Some(path) = self.state_path.clone() else {
            return;
        };
        let journal_seq = self.journal_drained_seq;
        let state = PersistedState {
            settings: self.settings.clone(),
            accounts: self.accounts.clone(),
            active_account_id: self.active_account_id,
            downloads: self.downloads.clone(),
            scheduled_messages: self.scheduled_messages.clone(),
            reminders: self.reminders.clone(),
        };
        if let Some(tx) = &self.save_tx {
            let _ = tx.send((path, state, journal_seq));
        } else if write_state_atomic(&path, &state) && journal_seq > 0 {
            prune_live_journal_up_to(journal_seq);
        }
    }

    pub fn flush_save_sync(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.last_save_at = std::time::Instant::now();
        crate::live::set_bg_app_locked(self.locked);
        crate::live::sync_bg_notify_config(&self.settings, &self.accounts);
        let Some(path) = self.state_path.clone() else {
            return;
        };
        let journal_seq = self.journal_drained_seq;
        let state = PersistedState {
            settings: self.settings.clone(),
            accounts: self.accounts.clone(),
            active_account_id: self.active_account_id,
            downloads: self.downloads.clone(),
            scheduled_messages: self.scheduled_messages.clone(),
            reminders: self.reminders.clone(),
        };
        if write_state_atomic(&path, &state) && journal_seq > 0 {
            prune_live_journal_up_to(journal_seq);
        }
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == self.active_account_id)
            .or_else(|| self.accounts.first())
    }

    pub fn active_account_mut(&mut self) -> Option<&mut Account> {
        let id = self.active_account_id;
        if let Some(pos) = self.accounts.iter().position(|a| a.id == id) {
            Some(&mut self.accounts[pos])
        } else {
            self.accounts.first_mut()
        }
    }

    pub fn set_view(&mut self, next: MainView) {
        if self.view != next {
            self.view = next;
            self.view_anim_start = self.last_time_sec;
        }
    }

    pub fn set_settings_section(&mut self, next: SettingsSection) {
        if self.settings_section != next {
            self.settings_section = next;
            self.settings_anim_start = self.last_time_sec;
        }
    }

    pub fn anim_progress(&self, ctx: &egui::Context, start: f64, duration_secs: f32) -> f32 {
        if self.screenshot_path.is_some() || self.settings.reduce_motion {
            return 1.0;
        }
        let elapsed = (self.last_time_sec - start).max(0.0) as f32;
        if elapsed >= duration_secs {
            1.0
        } else {
            ctx.request_repaint();
            let t = (elapsed / duration_secs).clamp(0.0, 1.0);
            // Smooth cubic ease-out
            1.0 - (1.0 - t).powi(3)
        }
    }

    pub fn move_account(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx >= self.accounts.len() || to_idx >= self.accounts.len() || from_idx == to_idx {
            return;
        }
        let acc = self.accounts.remove(from_idx);
        let name = acc.name.clone();
        self.accounts.insert(to_idx, acc);
        self.log(
            "INFO",
            format!("Moved account '{name}' to position {}.", to_idx + 1),
        );
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn delete_account(&mut self, id: u64) {
        let removed_name = self
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("Account #{id}"));

        // Disconnect live session and delete all local WhatsApp & Teams session files
        self.disconnect_live(id);
        self.teams.logout_and_wipe(id);
        purge_account_local_files(id);
        let avatar_prefix = format!("acc_{id}_");
        self.avatar_textures
            .retain(|k, _| !k.contains(&avatar_prefix));
        self.avatar_lru.retain(|k, _| !k.contains(&avatar_prefix));
        self.media_textures
            .retain(|k, _| !k.contains(&avatar_prefix));
        self.media_lru.retain(|k, _| !k.contains(&avatar_prefix));
        self.media_auto_inflight
            .retain(|(aid, _)| *aid != id);
        self.media_auto_failed_at
            .retain(|(aid, _), _| *aid != id);
        self.history_fetch_meta
            .retain(|(aid, _), _| *aid != id);
        self.full_history_queue.retain(|(aid, _)| *aid != id);
        self.contacts_sync_inflight.remove(&id);

        self.link_statuses.remove(&id);
        self.sync_progress.remove(&id);
        self.scheduled_messages.retain(|sm| sm.account_id != id);
        self.reminders.retain(|rm| rm.account_id != id);
        self.pending_receipts.retain(|(aid, _), _| *aid != id);
        self.pending_pair_phone.remove(&id);
        self.webview_url_inputs.remove(&id);
        if self.split_pane.is_some_and(|(aid, _)| aid == id) {
            self.split_pane = None;
        }
        if self
            .lightbox_image
            .as_ref()
            .is_some_and(|lb| lb.account_id == id)
        {
            self.lightbox_image = None;
        }
        if self.mobile_inbox_account == Some(id) {
            self.mobile_inbox_account = None;
        }
        if self.link_modal_account_id == Some(id) {
            self.link_modal_account_id = None;
        }
        if self.account_form.editing_id == Some(id) {
            self.account_form.open = false;
            self.account_form.editing_id = None;
        }

        self.accounts.retain(|a| a.id != id);
        if self.active_account_id == id {
            self.active_account_id = self.accounts.first().map(|a| a.id).unwrap_or(0);
            self.account_anim_start = self.last_time_sec;
        }

        self.log("INFO", format!("Deleted account profile '{removed_name}'."));
        self.push_toast(
            "Account Deleted",
            format!("Removed '{removed_name}' and its local session."),
            "Accounts",
        );
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn select_account(&mut self, id: u64) {
        let mut selected_name: Option<String> = None;
        let mut disabled_name: Option<String> = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == id) {
            if !acc.enabled {
                disabled_name = Some(acc.name.clone());
            } else {
                selected_name = Some(acc.name.clone());
            }
        }
        if let Some(name) = disabled_name {
            self.push_toast(
                "Account Disabled",
                "Enable this profile to open its chats.",
                name,
            );
            return;
        }
        if let Some(name) = selected_name {
            let switched = self.active_account_id != id;
            self.active_account_id = id;
            self.set_view(MainView::Chats);
            if switched {
                self.account_anim_start = self.last_time_sec;
                self.chat_anim_start = self.last_time_sec;
            }
            self.replying_to = None;
            self.editing_message_id = None;
            if self.playing_voice_id.take().is_some() {
                self.audio_player.stop();
                self.voice_progress = 0.0;
            }
            self.log("INFO", format!("Switched active profile to '{name}'."));
            self.dirty = true;
        }
        let provider = self
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.provider)
            .unwrap_or(AccountProvider::WhatsApp);

        if provider == AccountProvider::WhatsApp {
            // Only auto-connect Offline WhatsApp accounts; if the user explicitly logged out,
            // stay cleanly logged out until they choose to sign in again.
            if self.live.is_some() && matches!(self.link_status(id), LiveLinkStatus::Offline) {
                self.start_live_connect(id, false);
            }
        }
    }

    pub fn avatar_texture(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(entry) = self.avatar_textures.get(path) {
            self.cache_tick = self.cache_tick.wrapping_add(1);
            if let Some(slot) = self.avatar_lru.get_mut(path) {
                *slot = self.cache_tick;
            } else {
                self.avatar_lru.insert(path.to_owned(), self.cache_tick);
            }
            return entry.clone();
        }
        if let Some(tx) = &self.img_req_tx {
            let key = (true, path.to_owned());
            if self.img_inflight.insert(key) {
                let _ = tx.send(ImageDecodeJob {
                    is_avatar: true,
                    cache_key: path.to_owned(),
                    decode_path: path.to_owned(),
                });
            }
            return None;
        }
        let loaded = decode_circular_avatar_image(path).map(|img| {
            ctx.load_texture(format!("avatar:{path}"), img, egui::TextureOptions::LINEAR)
        });
        self.cache_tick = self.cache_tick.wrapping_add(1);
        self.avatar_lru.insert(path.to_owned(), self.cache_tick);
        self.avatar_textures.insert(path.to_owned(), loaded.clone());
        loaded
    }

    pub fn open_media_lightbox(&mut self, chat_id: u64, msg_id: u64) {
        let account_id = self.active_account_id;
        let mut lb = LightboxState {
            account_id,
            chat_id,
            msg_id,
            centered_msg_id: None,
            zoom: 1.0,
            pan: [0.0, 0.0],
            last_scroll_at: 0.0,
            requested_wa_ids: HashSet::new(),
            swipe_offset: [0.0, 0.0],
            swipe_axis: 0,
            swipe_velocity_x: 0.0,
            pinch_active: false,
            pinch_cooldown_until: 0.0,
            cached_chat_jid: String::new(),
            cached_items: Arc::new(Vec::new()),
            cached_sig: 0,
        };
        let download_req = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .and_then(|c| {
                let chat_jid = c.wa_jid.clone().unwrap_or_default();
                let m = c.messages.iter().find(|m| m.id == msg_id)?;
                let is_video = is_message_video(m);
                let path = m.media_path.as_deref().unwrap_or("");
                let failed_tex =
                    !path.is_empty() && matches!(self.media_textures.get(path), Some(None));
                let missing_file = path.is_empty() || !std::path::Path::new(path).is_file();
                if !is_video && (missing_file || failed_tex || path.contains("_thumb_")) {
                    if let (Some(wid), Some(spec)) = (m.wa_id.clone(), m.media_spec.clone()) {
                        return Some((chat_jid, wid, spec, m.outgoing, m.sender_jid.clone()));
                    }
                }
                None
            });
        if let Some((chat_jid, wid, spec, outgoing, sender_jid)) = download_req {
            lb.requested_wa_ids.insert(wid.clone());
            self.request_media_download(
                account_id, chat_jid, wid, spec, false, false, outgoing, sender_jid,
            );
        }
        self.lightbox_image = Some(lb);
    }

    pub fn media_texture(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(entry) = self.media_textures.get(path) {
            self.cache_tick = self.cache_tick.wrapping_add(1);
            if let Some(slot) = self.media_lru.get_mut(path) {
                *slot = self.cache_tick;
            } else {
                self.media_lru.insert(path.to_owned(), self.cache_tick);
            }
            return entry.clone();
        }
        let Some(resolved) = preview_image_path_for_media(path) else {
            self.cache_tick = self.cache_tick.wrapping_add(1);
            self.media_lru.insert(path.to_owned(), self.cache_tick);
            self.media_textures.insert(path.to_owned(), None);
            return None;
        };
        if let Some(tx) = &self.img_req_tx {
            let key = (false, path.to_owned());
            if self.img_inflight.insert(key) {
                let _ = tx.send(ImageDecodeJob {
                    is_avatar: false,
                    cache_key: path.to_owned(),
                    decode_path: resolved,
                });
            }
            return None;
        }
        let loaded = decode_media_image(&resolved).map(|img| {
            ctx.load_texture(
                format!("media:{resolved}"),
                img,
                egui::TextureOptions::LINEAR,
            )
        });
        self.cache_tick = self.cache_tick.wrapping_add(1);
        self.media_lru.insert(path.to_owned(), self.cache_tick);
        self.media_textures.insert(path.to_owned(), loaded.clone());
        loaded
    }

    pub fn has_pending_image_decodes(&self) -> bool {
        !self.img_inflight.is_empty()
    }

    pub fn active_playing_voice_duration_secs(&self) -> f32 {
        let Some(vid) = self.playing_voice_id else {
            return 12.0;
        };
        if vid == u64::MAX {
            return self
                .recorded_voice_preview
                .as_ref()
                .map(|(_, d, _)| (*d).max(1) as f32)
                .unwrap_or(12.0);
        }
        self.active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .and_then(|c| c.messages.iter().find(|m| m.id == vid))
            .and_then(|m| m.voice_note.as_ref())
            .map(|vn| vn.duration_secs.max(1) as f32)
            .unwrap_or(12.0)
    }

    pub fn notify_incoming_message(
        &mut self,
        account_id: u64,
        chat_id: u64,
        sender: &str,
        preview: &str,
        acc_name: &str,
    ) {
        if !self.settings.notifications_enabled || self.settings.global_mute {
            return;
        }
        if self.settings.mute_groups_only
            && self
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .is_some_and(|c| c.is_group)
        {
            return;
        }
        if self.settings.notify_hide_when_locked && self.locked {
            return;
        }
        if self.in_quiet_hours() {
            return;
        }
        let title = if self.settings.notify_show_name {
            format!("{sender} · {acc_name}")
        } else {
            format!("OnyxHub · {acc_name}")
        };
        let body = if self.settings.notify_show_preview {
            preview.to_owned()
        } else {
            "New message".to_owned()
        };
        let placeholder = format!("Reply to {sender}…");
        self.push_message_toast(
            title.clone(),
            body.clone(),
            acc_name.to_owned(),
            account_id,
            chat_id,
        );
        #[cfg(target_os = "android")]
        {
            let chat_jid = self
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| c.wa_jid.as_deref())
                .unwrap_or("");
            crate::android_bridge::android_notify_chat_message(
                account_id, chat_id, chat_jid, &title, &body,
            );
        }
        if let Some(hub) = &self.notif_hub {
            hub.notify(title, body, Some((account_id, chat_id)), placeholder);
        } else {
            send_os_notification(title, body);
        }
        if self.settings.notification_sound {
            let tone = self
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .and_then(|a| {
                    a.chats
                        .iter()
                        .find(|c| c.id == chat_id)
                        .and_then(|c| c.notify_sound)
                        .or(Some(a.notify_sound))
                })
                .unwrap_or_default();
            play_notification_tone(tone);
        }
    }

    pub fn play_outgoing_send_sound(&self) {
        if self.settings.send_message_sound
            && !self.settings.global_mute
            && self.screenshot_path.is_none()
        {
            crate::desktop_services::play_send_sound();
        }
    }

    pub fn play_open_chat_incoming_sound(&self) {
        if self.settings.incoming_chat_sound
            && !self.settings.global_mute
            && !self.in_quiet_hours()
            && self.screenshot_path.is_none()
        {
            crate::desktop_services::play_incoming_sound();
        }
    }

    /// Sends a reply directly to any account/chat (e.g. from a desktop or in-app notification)
    /// without switching away from the user's current chat or web app.
    pub fn send_quick_reply(&mut self, account_id: u64, chat_id: u64, raw_text: &str) {
        self.send_quick_reply_internal(account_id, chat_id, raw_text, true, true);
        if !raw_text.trim().is_empty() {
            self.play_outgoing_send_sound();
        }
    }

    pub(crate) fn send_quick_reply_internal(
        &mut self,
        account_id: u64,
        chat_id: u64,
        raw_text: &str,
        clear_unread: bool,
        send_over_live: bool,
    ) {
        let text = raw_text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let msg_id = self.alloc_id();
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        let is_live = send_over_live && self.link_status(account_id).is_connected();
        let mut target_jid: Option<String> = None;

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                target_jid = chat.wa_jid.clone();
                let status = if is_live && target_jid.is_some() && self.live.is_some() {
                    DeliveryStatus::Pending
                } else {
                    DeliveryStatus::Sent
                };
                if clear_unread {
                    chat.unread_count = 0;
                }
                chat.messages.push(Message {
                    id: msg_id,
                    wa_id: None,
                    sender: "You".to_owned(),
                    sender_jid: None,
                    outgoing: true,
                    timestamp_secs: now_secs,
                    timestamp: time.clone(),
                    date_header: None,
                    body: text.clone(),
                    status,
                    edited: false,
                    starred: false,
                    reply_to: None,
                    attachment: None,
                    voice_note: None,
                    media_caption: None,
                    media_path: None,
                    media_spec: None,
                    location: None,
                    contact_card: None,
                    poll: None,
                    voice_transcript: None,
                    translated_body: None,
                    delivered_by: Vec::new(),
                    read_by: Vec::new(),
                    played_by: Vec::new(),
                    delivered_at: HashMap::new(),
                    read_at: HashMap::new(),
                    played_at: HashMap::new(),
                    direct_delivered_at: None,
                    direct_read_at: None,
                    direct_played_at: None,
                    reactions: vec![],
                });
                chat.last_timestamp_secs = now_secs;
                chat.last_time = time;
                update_trailing_date_header(&mut chat.messages);
            }
            acc.chats.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.last_timestamp_secs.cmp(&a.last_timestamp_secs))
            });
        }

        if is_live {
            if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text,
                    reply_to: None,
                });
            }
        }
        self.dirty = true;
    }

    pub fn schedule_draft(&mut self, chat_id: u64, send_at_secs: i64) {
        let account_id = self.active_account_id;
        let extracted = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
            .and_then(|c| {
                let body = c.draft.trim().to_owned();
                if body.is_empty() {
                    None
                } else {
                    c.draft.clear();
                    crate::android_bridge::sync_ime_text("", 0);
                    Some((c.name.clone(), body))
                }
            });
        let Some((chat_name, body)) = extracted else {
            return;
        };
        let id = self.alloc_id();
        self.scheduled_messages.push(ScheduledMessage {
            id,
            account_id,
            chat_id,
            chat_name: chat_name.clone(),
            body,
            send_at_secs,
        });
        let when_str = chrono::Local
            .timestamp_opt(send_at_secs, 0)
            .single()
            .map(|dt| dt.format("%H:%M (%b %d)").to_string())
            .unwrap_or_else(|| "scheduled time".to_owned());
        self.push_toast(
            "Message Scheduled",
            format!("Will send to {chat_name} at {when_str}"),
            "Schedule",
        );
        self.schedule_picker_open = false;
        self.dirty = true;
    }

    pub fn send_scheduled_now(&mut self, sched_id: u64) {
        if let Some(pos) = self
            .scheduled_messages
            .iter()
            .position(|s| s.id == sched_id)
        {
            let sm = self.scheduled_messages.remove(pos);
            self.send_quick_reply(sm.account_id, sm.chat_id, &sm.body);
            self.dirty = true;
        }
    }

    pub fn cancel_scheduled(&mut self, sched_id: u64) {
        let before = self.scheduled_messages.len();
        self.scheduled_messages.retain(|s| s.id != sched_id);
        if self.scheduled_messages.len() != before {
            self.dirty = true;
        }
    }

    pub fn cancel_reminder(&mut self, rem_id: u64) {
        let before = self.reminders.len();
        self.reminders.retain(|r| r.id != rem_id);
        if self.reminders.len() != before {
            self.dirty = true;
        }
    }

    pub fn add_message_reminder(&mut self, chat_id: u64, msg_id: u64, remind_at_secs: i64) {
        let account_id = self.active_account_id;
        let info = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .and_then(|c| {
                let m = c.messages.iter().find(|m| m.id == msg_id)?;
                let prev = if !m.body.trim().is_empty() {
                    m.body.replace('\n', " ").chars().take(72).collect()
                } else if let Some(att) = &m.attachment {
                    format!("File: {}", att.filename)
                } else if m.voice_note.is_some() {
                    "Voice message".to_owned()
                } else if let Some(cap) = &m.media_caption {
                    cap.clone()
                } else {
                    "Message".to_owned()
                };
                Some((c.name.clone(), m.sender.clone(), prev))
            });
        let Some((chat_name, sender, preview)) = info else {
            return;
        };
        let id = self.alloc_id();
        self.reminders.retain(|r| {
            !(r.account_id == account_id && r.chat_id == chat_id && r.msg_id == msg_id)
        });
        self.reminders.push(MessageReminder {
            id,
            account_id,
            chat_id,
            msg_id,
            chat_name: chat_name.clone(),
            sender,
            preview,
            remind_at_secs,
        });
        let when_str = chrono::Local
            .timestamp_opt(remind_at_secs, 0)
            .single()
            .map(|dt| dt.format("%H:%M (%b %d)").to_string())
            .unwrap_or_else(|| "later".to_owned());
        self.push_toast(
            "Reminder Set",
            format!("Will remind you about {chat_name} at {when_str}"),
            "Reminder",
        );
        self.dirty = true;
    }

    pub fn copy_selected_messages_text(&self, chat_id: u64) -> String {
        let Some(chat) = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
        else {
            return String::new();
        };
        let mut lines = Vec::new();
        for m in &chat.messages {
            if self.selected_msg_ids.contains(&m.id) && !m.body.trim().is_empty() {
                lines.push(format!("[{}] {}: {}", m.timestamp, m.sender, m.body));
            }
        }
        lines.join("\n")
    }

    pub fn star_selected_messages(&mut self, chat_id: u64) {
        let selected = self.selected_msg_ids.clone();
        if let Some(chat) = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            for m in &mut chat.messages {
                if selected.contains(&m.id) {
                    m.starred = true;
                }
            }
        }
        self.multi_select_mode = false;
        self.selected_msg_ids.clear();
        self.dirty = true;
        self.push_toast(
            "Starred",
            "Selected messages added to Starred Messages.",
            "Chat",
        );
    }

    pub fn delete_selected_messages_for_me(&mut self, chat_id: u64) {
        let ids: Vec<u64> = self.selected_msg_ids.iter().copied().collect();
        for mid in ids {
            self.delete_message(chat_id, mid, false);
        }
        self.multi_select_mode = false;
        self.selected_msg_ids.clear();
    }

    pub fn forward_selected_messages(&mut self, source_chat_id: u64, target_chat_id: u64) {
        let ids: Vec<u64> = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == source_chat_id))
            .map(|c| {
                c.messages
                    .iter()
                    .filter(|m| self.multi_forward_msgs.contains(&m.id))
                    .map(|m| m.id)
                    .collect()
            })
            .unwrap_or_default();
        for mid in ids {
            self.forward_target = Some((source_chat_id, mid));
            self.forward_message_to_chat(target_chat_id);
        }
        self.forward_target = None;
        self.multi_forward_msgs.clear();
        self.multi_select_mode = false;
        self.selected_msg_ids.clear();
    }

    pub fn request_link_preview(&mut self, ctx: &egui::Context, url: &str) -> Option<LinkPreview> {
        if let Some(cached) = self.link_previews.get(url) {
            self.cache_tick = self.cache_tick.wrapping_add(1);
            if let Some(slot) = self.link_preview_lru.get_mut(url) {
                *slot = self.cache_tick;
            } else {
                self.link_preview_lru
                    .insert(url.to_owned(), self.cache_tick);
            }
            return cached.clone();
        }
        if self.screenshot_path.is_some()
            || self.link_preview_inflight.contains(url)
            || self.link_preview_inflight.len() >= 6
        {
            return None;
        }
        if self.link_preview_tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.link_preview_tx = Some(tx);
            self.link_preview_rx = Some(rx);
        }
        let tx = self.link_preview_tx.clone()?;
        let url_owned = url.to_owned();
        self.link_preview_inflight.insert(url_owned.clone());
        let wake_ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("obsidian-link-preview".to_owned())
            .spawn(move || {
                let prev = fetch_link_preview_sync(&url_owned);
                let _ = tx.send((url_owned, prev));
                wake_ctx.request_repaint();
            });
        None
    }

    pub fn mark_all_accounts_read(&mut self) {
        let mut cleared = 0usize;
        for acc in &mut self.accounts {
            for c in &mut acc.chats {
                if c.unread_count > 0 {
                    c.unread_count = 0;
                    cleared += 1;
                }
            }
        }
        if cleared > 0 {
            self.dirty = true;
            self.push_toast(
                "All Caught Up",
                format!("Marked {cleared} chat(s) as read."),
                "Inbox",
            );
        }
    }

    pub fn export_backup(&mut self) {
        let state = PersistedState {
            settings: self.settings.clone(),
            accounts: self.accounts.clone(),
            active_account_id: self.active_account_id,
            downloads: self.downloads.clone(),
            scheduled_messages: self.scheduled_messages.clone(),
            reminders: self.reminders.clone(),
        };
        let dir = crate::model::resolve_download_dir(&self.settings.download_folder);
        let _ = std::fs::create_dir_all(&dir);
        let ts = chrono::Local::now().format("%Y-%m-%d-%H%M");
        let fname = format!("onyxhub-backup-{ts}.json");
        let full = dir.join(&fname);
        match serde_json::to_string_pretty(&state) {
            Ok(json) => match crate::model::write_private_file(&full, json.as_bytes()) {
                Ok(()) => {
                    self.record_download_at(&fname, json.len() as u64, &full.to_string_lossy());
                    self.push_toast(
                        "Backup Exported",
                        format!("Saved {fname} to your Downloads folder."),
                        "Backup",
                    );
                }
                Err(e) => {
                    self.push_toast(
                        "Backup Failed",
                        format!("Could not write {fname}: {e}"),
                        "Backup",
                    );
                }
            },
            Err(e) => {
                self.push_toast(
                    "Backup Failed",
                    format!("Could not serialize state: {e}"),
                    "Backup",
                );
            }
        }
    }

    pub fn start_restore_backup(&mut self) {
        self.backup_restore_rx = Some(pick_file_async());
    }

    pub fn start_pick_wallpaper(&mut self, chat_id: Option<u64>) {
        self.wallpaper_picker_target = chat_id;
        self.wallpaper_picker_rx = Some(pick_file_async());
    }

    pub fn clear_wallpaper(&mut self, chat_id: Option<u64>) {
        if let Some(cid) = chat_id {
            if let Some(chat) = self
                .active_account_mut()
                .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
            {
                chat.custom_wallpaper_path = None;
                self.dirty = true;
            }
        } else {
            self.settings.custom_wallpaper_path = None;
            self.dirty = true;
        }
    }

    fn apply_wallpaper_file(&mut self, path: &std::path::Path) {
        let (_, is_image) = classify_file(path);
        if !is_image {
            self.push_toast(
                "Invalid Wallpaper",
                "Please choose a PNG, JPG, or WebP image.",
                "Appearance",
            );
            return;
        }
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        if meta.len() > 25 * 1024 * 1024 {
            self.push_toast(
                "Wallpaper Too Large",
                "Please pick an image under 25 MB.",
                "Appearance",
            );
            return;
        }
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
            .unwrap_or_else(|| "png".to_owned());
        let dir = crate::model::app_data_dir().join("wallpapers");
        let _ = std::fs::create_dir_all(&dir);
        let ts = chrono::Utc::now().timestamp_millis();
        let target_tag = self
            .wallpaper_picker_target
            .map(|cid| format!("chat_{cid}"))
            .unwrap_or_else(|| "global".to_owned());
        let dest = dir.join(format!("wp_{target_tag}_{ts}.{ext}"));
        if std::fs::write(&dest, &bytes).is_err() {
            return;
        }
        let dest_str = dest.to_string_lossy().into_owned();
        if let Some(cid) = self.wallpaper_picker_target {
            if let Some(chat) = self
                .active_account_mut()
                .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
            {
                chat.custom_wallpaper_path = Some(dest_str);
            }
        } else {
            self.settings.custom_wallpaper_path = Some(dest_str);
        }
        self.dirty = true;
        self.push_toast(
            "Wallpaper Updated",
            "Applied custom chat wallpaper.",
            "Appearance",
        );
    }

    fn restore_state_from_json(&mut self, raw: &str) {
        match serde_json::from_str::<PersistedState>(raw) {
            Ok(restored) => {
                if restored.accounts.is_empty() {
                    self.push_toast(
                        "Invalid Backup File",
                        "Backup does not contain any accounts.",
                        "Backup",
                    );
                    return;
                }
                let mut sanitized_settings = restored.settings;
                // Sanitize security-sensitive settings from imported backups so an untrusted
                // backup cannot silently inject a MitM proxy, CSS exfiltration, or HTTP API URL.
                sanitized_settings.webview_proxy_url.clear();
                sanitized_settings.custom_web_css.clear();
                let w_url = sanitized_settings.whisper_api_url.trim();
                if !w_url.is_empty()
                    && !w_url.starts_with("https://")
                    && !w_url.starts_with("http://127.0.0.1")
                    && !w_url.starts_with("http://localhost")
                {
                    sanitized_settings.whisper_api_url.clear();
                }
                if sanitized_settings.app_lock_enabled
                    && !sanitized_settings.app_lock_pin.trim().is_empty()
                    && !sanitized_settings.app_lock_pin.starts_with("pbkdf2$")
                {
                    sanitized_settings.app_lock_pin =
                        crate::model::hash_app_lock_pin(&sanitized_settings.app_lock_pin);
                }
                self.settings = sanitized_settings;
                self.accounts = restored.accounts;
                self.active_account_id = restored.active_account_id;
                self.downloads = restored.downloads;
                self.scheduled_messages = restored.scheduled_messages;
                self.reminders = restored.reminders;
                // Recompute next_id strictly above every restored ID to prevent collisions.
                let mut max_id = self.next_id;
                for acc in &self.accounts {
                    max_id = max_id.max(acc.id);
                    for chat in &acc.chats {
                        max_id = max_id.max(chat.id);
                        for m in &chat.messages {
                            max_id = max_id.max(m.id);
                        }
                    }
                }
                for d in &self.downloads {
                    max_id = max_id.max(d.id);
                }
                for sm in &self.scheduled_messages {
                    max_id = max_id.max(sm.id);
                }
                for rm in &self.reminders {
                    max_id = max_id.max(rm.id);
                }
                self.next_id = max_id.saturating_add(1);
                self.split_pane = None;
                self.lightbox_image = None;
                self.mobile_inbox_account = None;
                self.message_info_target = None;
                self.forward_target = None;
                self.last_applied_palette_key = None;
                self.dirty = true;
                self.flush_save_sync();
                self.push_toast(
                    "Backup Restored",
                    "Settings, quick replies, reminders, and local chat archive restored.",
                    "Backup",
                );
            }
            Err(e) => {
                self.push_toast(
                    "Invalid Backup File",
                    format!("Selected file is not a valid OnyxHub backup ({e})."),
                    "Backup",
                );
            }
        }
    }

    pub fn export_encrypted_backup(&mut self) {
        let password = self.backup_password_input.trim().to_owned();
        if password.len() < 4 {
            self.push_toast(
                "Password Required",
                "Enter a backup password of at least 4 characters first.",
                "Backup",
            );
            return;
        }
        let state = PersistedState {
            settings: self.settings.clone(),
            accounts: self.accounts.clone(),
            active_account_id: self.active_account_id,
            downloads: self.downloads.clone(),
            scheduled_messages: self.scheduled_messages.clone(),
            reminders: self.reminders.clone(),
        };
        let dir = crate::model::resolve_download_dir(&self.settings.download_folder);
        let _ = std::fs::create_dir_all(&dir);
        let ts = chrono::Local::now().format("%Y-%m-%d-%H%M");
        let fname = format!("onyxhub-backup-{ts}.obsbackup");
        let full = dir.join(&fname);
        match serde_json::to_vec(&state) {
            Ok(json) => match encrypt_backup_bytes(&json, &password) {
                Ok(blob) => match crate::model::write_private_file(&full, &blob) {
                    Ok(()) => {
                        self.record_download_at(&fname, blob.len() as u64, &full.to_string_lossy());
                        self.backup_password_input.clear();
                        self.push_toast(
                            "Encrypted Backup Saved",
                            format!("Saved AES-256 encrypted {fname} to your Downloads folder."),
                            "Backup",
                        );
                    }
                    Err(e) => {
                        self.push_toast(
                            "Backup Failed",
                            format!("Could not write {fname}: {e}"),
                            "Backup",
                        );
                    }
                },
                Err(e) => {
                    self.push_toast("Encryption Failed", e, "Backup");
                }
            },
            Err(e) => {
                self.push_toast(
                    "Backup Failed",
                    format!("Could not serialize state: {e}"),
                    "Backup",
                );
            }
        }
    }

    pub fn unlock_and_restore_encrypted_backup(&mut self) {
        let Some(path) = self.pending_encrypted_backup_path.clone() else {
            return;
        };
        let password = self.backup_restore_password_input.clone();
        if password.is_empty() {
            return;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            self.pending_encrypted_backup_path = None;
            self.push_toast(
                "Restore Failed",
                "Could not read the selected encrypted backup file.",
                "Backup",
            );
            return;
        };
        match decrypt_backup_bytes(&bytes, &password) {
            Ok(plain) => match String::from_utf8(plain) {
                Ok(raw) => {
                    self.pending_encrypted_backup_path = None;
                    self.backup_restore_password_input.clear();
                    self.restore_state_from_json(&raw);
                }
                Err(_) => {
                    self.push_toast(
                        "Invalid Backup File",
                        "Decrypted payload is not valid UTF-8 JSON.",
                        "Backup",
                    );
                }
            },
            Err(e) => {
                self.push_toast("Unlock Failed", e, "Backup");
            }
        }
    }

    pub fn apply_backup_file(&mut self, path: &std::path::Path) {
        if let Ok(meta) = std::fs::metadata(path) {
            if meta.len() > 64 * 1024 * 1024 {
                self.push_toast(
                    "Backup Too Large",
                    "Backup files larger than 64 MB cannot be restored.",
                    "Backup",
                );
                return;
            }
        }
        let Ok(bytes) = std::fs::read(path) else {
            self.push_toast(
                "Restore Failed",
                "Could not read the selected backup file.",
                "Backup",
            );
            return;
        };
        if is_encrypted_backup(&bytes) {
            self.pending_encrypted_backup_path = Some(path.to_path_buf());
            self.backup_restore_password_input.clear();
            return;
        }
        let Ok(raw) = String::from_utf8(bytes) else {
            self.push_toast(
                "Invalid Backup File",
                "Selected file is neither valid JSON nor an OnyxHub encrypted backup.",
                "Backup",
            );
            return;
        };
        self.restore_state_from_json(&raw);
    }

    pub fn mute_chat_for(&mut self, chat_id: u64, duration_secs: Option<i64>) {
        self.mute_chat_for_account(self.active_account_id, chat_id, duration_secs);
    }

    pub fn toggle_chat_favorite(&mut self, account_id: u64, chat_id: u64) {
        if toggle_favorite_in_accounts(&mut self.accounts, account_id, chat_id) {
            self.dirty = true;
        }
    }

    pub fn move_favorite_chat(
        &mut self,
        account_id: u64,
        chat_id: u64,
        delta: isize,
        scoped_account_id: Option<u64>,
    ) {
        if move_favorite_in_accounts(
            &mut self.accounts,
            account_id,
            chat_id,
            delta,
            scoped_account_id,
        ) {
            self.dirty = true;
        }
    }

    pub fn reorder_favorite_chat(
        &mut self,
        account_id: u64,
        chat_id: u64,
        target_idx: usize,
        scoped_account_id: Option<u64>,
    ) {
        if reorder_favorite_in_accounts(
            &mut self.accounts,
            account_id,
            chat_id,
            target_idx,
            scoped_account_id,
        ) {
            self.dirty = true;
        }
    }

    pub fn mute_chat_for_account(
        &mut self,
        account_id: u64,
        chat_id: u64,
        duration_secs: Option<i64>,
    ) {
        let now = chrono::Utc::now().timestamp();
        let until = duration_secs.map(|d| now + d);
        let mut chat_name = None;
        if let Some(chat) = self
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            chat.muted = true;
            chat.muted_until_secs = until;
            chat_name = Some(chat.display_name().to_owned());
            self.dirty = true;
        }
        if let Some(name) = chat_name {
            let dur_label = match duration_secs {
                Some(d) if d <= 3600 => "for 1 hour",
                Some(d) if d <= 8 * 3600 => "for 8 hours",
                Some(_) => "for 1 week",
                None => "permanently",
            };
            self.push_toast("Chat Muted", format!("Muted {name} {dur_label}."), "Mute");
        }
    }

    pub fn unmute_chat(&mut self, chat_id: u64) {
        self.unmute_chat_for_account(self.active_account_id, chat_id);
    }

    pub fn unmute_chat_for_account(&mut self, account_id: u64, chat_id: u64) {
        if let Some(chat) = self
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            chat.muted = false;
            chat.muted_until_secs = None;
            self.dirty = true;
        }
    }

    pub fn toggle_chat_folder_for_account(&mut self, account_id: u64, chat_id: u64, folder: &str) {
        if let Some(chat) = self
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            if let Some(pos) = chat.folders.iter().position(|f| f == folder) {
                chat.folders.remove(pos);
            } else {
                chat.folders.push(folder.to_owned());
            }
            self.dirty = true;
        }
    }

    pub fn create_custom_folder(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self
            .settings
            .custom_folders
            .iter()
            .any(|f| f.eq_ignore_ascii_case(trimmed))
        {
            self.settings.custom_folders.push(trimmed.to_owned());
            self.dirty = true;
        }
        self.folder_creator_open = false;
        self.new_folder_input.clear();
    }

    pub fn delete_custom_folder(&mut self, name: &str) {
        self.settings.custom_folders.retain(|f| f != name);
        if self.active_custom_folder.as_deref() == Some(name) {
            self.active_custom_folder = None;
        }
        for acc in &mut self.accounts {
            for c in &mut acc.chats {
                c.folders.retain(|f| f != name);
            }
        }
        self.dirty = true;
    }

    fn in_quiet_hours(&self) -> bool {
        if !self.settings.quiet_hours_enabled {
            return false;
        }
        let parse_mins = |s: &str| -> Option<u32> {
            let (h, m) = s.trim().split_once(':')?;
            let hh: u32 = h.parse().ok()?;
            let mm: u32 = m.parse().ok()?;
            Some(hh * 60 + mm)
        };
        let (Some(start), Some(end)) = (
            parse_mins(&self.settings.quiet_hours_start),
            parse_mins(&self.settings.quiet_hours_end),
        ) else {
            return false;
        };
        let now = chrono::Local::now();
        let cur = chrono::Timelike::hour(&now) * 60 + chrono::Timelike::minute(&now);
        if start <= end {
            cur >= start && cur < end
        } else {
            cur >= start || cur < end
        }
    }

    pub fn check_for_updates(&mut self, notify_if_up_to_date: bool) {
        self.update_state = UpdateCheckState::Checking;
        self.update_notify_up_to_date = notify_if_up_to_date;
        self.update_banner_dismissed = false;
        self.update_rx = Some(check_github_updates_async(env!("CARGO_PKG_VERSION")));
    }

    pub fn open_file_picker(&mut self) {
        if self.file_picker_rx.is_some() {
            return;
        }
        self.file_picker_rx = Some(pick_file_async());
    }

    pub fn attach_file_from_path(&mut self, path: PathBuf) {
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.len() > 64 * 1024 * 1024 {
                self.push_toast(
                    "File Too Large",
                    "WhatsApp attachments must be 64 MB or smaller.",
                    "Media",
                );
                return;
            }
        }
        let Ok(bytes) = std::fs::read(&path) else {
            self.push_toast(
                "Could Not Read File",
                format!("Unable to open {}", path.display()),
                "Media",
            );
            return;
        };
        if bytes.is_empty() {
            return;
        }
        if bytes.len() > 64 * 1024 * 1024 {
            self.push_toast(
                "File Too Large",
                "WhatsApp attachments must be 64 MB or smaller.",
                "Media",
            );
            return;
        }
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment")
            .to_owned();
        let (mimetype, is_image) = classify_file(&path);
        let preview_path = if is_image {
            Some(path.to_string_lossy().into_owned())
        } else {
            None
        };
        self.pending_attachment = Some(PendingAttachment {
            bytes: Arc::new(bytes),
            filename,
            mimetype,
            is_image,
            preview_path,
        });
        if is_image {
            self.attachment_caption = self
                .active_account()
                .and_then(|a| {
                    a.active_chat_id
                        .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
                })
                .map(|c| c.draft.clone())
                .unwrap_or_default();
            self.attachment_preview_open = true;
        }
        self.attach_menu_open = false;
    }

    pub fn attach_clipboard_image(&mut self) -> bool {
        let Some(png_bytes) = read_clipboard_image_png() else {
            return false;
        };
        let stamp = chrono::Utc::now().timestamp_millis();
        let temp_path = media_cache_path(
            self.active_account_id,
            &format!("clip_{stamp}"),
            "png",
            false,
        );
        if let Some(parent) = temp_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&temp_path, &png_bytes);
        self.pending_attachment = Some(PendingAttachment {
            bytes: Arc::new(png_bytes),
            filename: format!("clipboard_{stamp}.png"),
            mimetype: "image/png".to_owned(),
            is_image: true,
            preview_path: Some(temp_path.to_string_lossy().into_owned()),
        });
        self.attachment_caption = self
            .active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .map(|c| c.draft.clone())
            .unwrap_or_default();
        self.attachment_preview_open = true;
        self.attach_menu_open = false;
        true
    }

    pub fn rotate_pending_attachment_cw(&mut self) {
        let Some(att) = self.pending_attachment.as_mut() else {
            return;
        };
        if !att.is_image {
            return;
        }
        let Ok(img) = image::load_from_memory(&att.bytes) else {
            return;
        };
        let rotated = img.rotate90();
        let is_jpeg = att.mimetype == "image/jpeg";
        let ext = if is_jpeg { "jpg" } else { "png" };
        let fmt = if is_jpeg {
            image::ImageFormat::Jpeg
        } else {
            image::ImageFormat::Png
        };
        let mut cursor = std::io::Cursor::new(Vec::new());
        if rotated.write_to(&mut cursor, fmt).is_err() {
            return;
        }
        let encoded = cursor.into_inner();
        let ts = chrono::Utc::now().timestamp_millis();
        let new_path = media_cache_path(self.active_account_id, &format!("rot_{ts}"), ext, false);
        if let Some(parent) = new_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&new_path, &encoded).is_ok() {
            att.bytes = Arc::new(encoded);
            att.mimetype = if is_jpeg {
                "image/jpeg".to_owned()
            } else {
                "image/png".to_owned()
            };
            att.preview_path = Some(new_path.to_string_lossy().into_owned());
        }
    }

    pub fn send_pending_attachment(&mut self, caption_raw: String) {
        self.attachment_preview_open = false;
        self.attachment_caption.clear();
        let Some(att) = self.pending_attachment.take() else {
            return;
        };
        let caption = caption_raw.trim().to_owned();
        let msg_id = self.alloc_id();
        let time = now_hhmm();
        let reply = self.replying_to.take();
        let account_id = self.active_account_id;
        let is_live_connected = self.link_status(account_id).is_connected();

        // Save local cache copy so the sent photo/file renders immediately
        let ext = std::path::Path::new(&att.filename)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or(if att.is_image { "png" } else { "bin" });
        let cached = media_cache_path(account_id, &format!("local_{msg_id}"), ext, false);
        if let Some(parent) = cached.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&cached, att.bytes.as_slice());
        let cached_str = cached.to_string_lossy().into_owned();

        let mut live_target: Option<String> = None;
        if let Some(acc) = self.active_account_mut() {
            let Some(chat_id) = acc.active_chat_id else {
                return;
            };
            let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) else {
                return;
            };
            chat.draft.clear();
            crate::android_bridge::sync_ime_text("", 0);
            if is_live_connected {
                live_target = chat.wa_jid.clone();
            }
            let now_secs = chrono::Utc::now().timestamp();
            let doc_att = if !att.is_image {
                let sz = att.bytes.len() as u64;
                let size_lbl = if sz >= 1_048_576 {
                    format!("{:.1} MB", sz as f64 / 1_048_576.0)
                } else {
                    format!("{} KB", (sz / 1024).max(1))
                };
                Some(DocAttachment {
                    filename: att.filename.clone(),
                    meta: format!("{} · {size_lbl}", ext.to_ascii_uppercase()),
                    size_bytes: sz,
                })
            } else {
                None
            };
            let send_status = if live_target.is_some() {
                DeliveryStatus::Pending
            } else {
                DeliveryStatus::Sent
            };
            chat.messages.push(Message {
                id: msg_id,
                wa_id: None,
                sender: "You".to_owned(),
                sender_jid: None,
                outgoing: true,
                timestamp_secs: now_secs,
                timestamp: time.clone(),
                date_header: None,
                body: caption.clone(),
                status: send_status,
                edited: false,
                starred: false,
                reply_to: reply.clone(),
                attachment: doc_att,
                voice_note: None,
                media_caption: if att.is_image {
                    Some(if caption.is_empty() {
                        att.filename.clone()
                    } else {
                        caption.clone()
                    })
                } else {
                    None
                },
                media_path: Some(cached_str),
                media_spec: None,
                location: None,
                contact_card: None,
                poll: None,
                voice_transcript: None,
                translated_body: None,
                delivered_by: Vec::new(),
                read_by: Vec::new(),
                played_by: Vec::new(),
                delivered_at: HashMap::new(),
                read_at: HashMap::new(),
                played_at: HashMap::new(),
                direct_delivered_at: None,
                direct_read_at: None,
                direct_played_at: None,
                reactions: vec![],
            });
            chat.last_timestamp_secs = now_secs;
            chat.last_time = time;
            update_trailing_date_header(&mut chat.messages);
            if let Some(pos) = acc.chats.iter().position(|c| c.id == chat_id) {
                if pos > 0 {
                    let moved = acc.chats.remove(pos);
                    acc.chats.insert(0, moved);
                }
            }
        }

        if let Some(jid) = live_target {
            if let Some(live) = &self.live {
                let raw_bytes = Arc::try_unwrap(att.bytes).unwrap_or_else(|a| (*a).clone());
                live.send(LiveCommand::SendMedia {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    bytes: raw_bytes,
                    filename: att.filename,
                    mimetype: att.mimetype,
                    caption: (!caption.is_empty()).then_some(caption),
                    is_image: att.is_image,
                    gif_playback: false,
                    thumb_bytes: None,
                    reply_to: reply,
                });
            }
        }
        self.play_outgoing_send_sound();
        self.dirty = true;
    }

    pub fn can_queue_auto_download(
        &self,
        account_id: u64,
        wa_id: &str,
        spec: &MediaDownloadSpec,
        now: Instant,
    ) -> bool {
        should_queue_auto_download(
            self.link_status(account_id).is_connected(),
            account_id,
            wa_id,
            spec,
            &self.media_auto_inflight,
            &self.media_auto_failed_at,
            now,
        )
    }

    pub fn maybe_auto_download_media(
        &mut self,
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        spec: MediaDownloadSpec,
        outgoing: bool,
        sender_jid: Option<String>,
    ) -> bool {
        if !self.can_queue_auto_download(account_id, &wa_id, &spec, Instant::now()) {
            return false;
        }
        let Some(live) = &self.live else {
            return false;
        };
        if !self
            .media_auto_inflight
            .insert((account_id, wa_id.clone()))
        {
            return false;
        }
        live.send(LiveCommand::DownloadMedia {
            account_id,
            chat_jid,
            wa_id,
            spec,
            save_to_downloads: None,
            auto_play_voice: false,
            silent: true,
            outgoing,
            sender_jid,
        });
        true
    }

    pub fn preload_chat_media(&mut self, account_id: u64, chat_id: u64) {
        if !self.link_status(account_id).is_connected() {
            return;
        }
        let jobs: Vec<(String, String, MediaDownloadSpec, bool, Option<String>)> = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .map(|chat| {
                let chat_jid = chat.wa_jid.clone().unwrap_or_default();
                chat.messages
                    .iter()
                    .rev()
                    .filter(|m| m.voice_note.is_none() && m.attachment.is_none())
                    .filter_map(|m| {
                        let wid = m.wa_id.as_deref().filter(|w| !w.is_empty())?;
                        let spec = m
                            .media_spec
                            .as_ref()
                            .filter(|s| matches!(s.kind, MediaKind::Image | MediaKind::Sticker))?;
                        let needs_dl = match m.media_path.as_deref() {
                            None | Some("") => true,
                            Some(p) => {
                                p.contains("_thumb_") || !std::path::Path::new(p).is_file()
                            }
                        };
                        needs_dl.then(|| {
                            (
                                chat_jid.clone(),
                                wid.to_owned(),
                                spec.clone(),
                                m.outgoing,
                                m.sender_jid.clone(),
                            )
                        })
                    })
                    .take(10)
                    .collect()
            })
            .unwrap_or_default();
        for (chat_jid, wid, spec, outgoing, sender_jid) in jobs {
            let _ = self.maybe_auto_download_media(
                account_id, chat_jid, wid, spec, outgoing, sender_jid,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_media_download(
        &mut self,
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        spec: MediaDownloadSpec,
        save_to_downloads: bool,
        auto_play_voice: bool,
        outgoing: bool,
        sender_jid: Option<String>,
    ) {
        let Some(live) = &self.live else {
            return;
        };
        self.media_auto_failed_at
            .remove(&(account_id, wa_id.clone()));
        self.media_auto_inflight
            .insert((account_id, wa_id.clone()));
        let dl_dir = save_to_downloads
            .then(|| crate::model::resolve_download_dir(&self.settings.download_folder));
        live.send(LiveCommand::DownloadMedia {
            account_id,
            chat_jid,
            wa_id,
            spec,
            save_to_downloads: dl_dir,
            auto_play_voice,
            silent: false,
            outgoing,
            sender_jid,
        });
    }

    pub fn play_or_toggle_voice_note(&mut self, msg_id: u64) {
        if self.playing_voice_id == Some(msg_id) {
            self.audio_player.stop();
            self.playing_voice_id = None;
            self.voice_progress = 0.0;
            return;
        }
        self.audio_player.stop();
        let account_id = self.active_account_id;
        let found = self
            .active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .and_then(|c| {
                let jid = c.wa_jid.clone().unwrap_or_default();
                c.messages.iter().find(|m| m.id == msg_id).map(|m| {
                    (
                        jid,
                        m.wa_id.clone(),
                        m.media_path.clone(),
                        m.media_spec.clone(),
                        m.outgoing,
                        m.sender_jid.clone(),
                    )
                })
            });
        let Some((chat_jid, wa_id, media_path, media_spec, outgoing, sender_jid)) = found else {
            return;
        };
        if let Some(path_str) = media_path {
            let path = PathBuf::from(&path_str);
            if path.is_file() {
                if self.audio_player.play(&path, 0.0, self.voice_speed) {
                    self.playing_voice_id = Some(msg_id);
                    self.voice_progress = 0.0;
                } else {
                    self.push_toast(
                        "Audio Playback Unavailable",
                        "Could not start audio playback on this device.",
                        "Audio",
                    );
                }
                return;
            }
        }
        if let (Some(wid), Some(spec)) = (wa_id, media_spec) {
            self.push_toast(
                "Loading Voice Note",
                "Downloading audio from WhatsApp…",
                "Audio",
            );
            self.request_media_download(
                account_id, chat_jid, wid, spec, false, true, outgoing, sender_jid,
            );
        } else {
            self.playing_voice_id = Some(msg_id);
            self.voice_progress = 0.0;
        }
    }

    pub fn seek_voice_note(&mut self, msg_id: u64, fraction: f32) {
        let frac = fraction.clamp(0.0, 0.98);
        self.audio_player.stop();
        let account_id = self.active_account_id;
        let found = self
            .active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .and_then(|c| {
                let jid = c.wa_jid.clone().unwrap_or_default();
                c.messages.iter().find(|m| m.id == msg_id).map(|m| {
                    (
                        jid,
                        m.wa_id.clone(),
                        m.media_path.clone(),
                        m.media_spec.clone(),
                        m.voice_note.as_ref().map(|v| v.duration_secs).unwrap_or(12),
                        m.outgoing,
                        m.sender_jid.clone(),
                    )
                })
            });
        let Some((chat_jid, wa_id, media_path, media_spec, dur_secs, outgoing, sender_jid)) = found
        else {
            return;
        };
        if let Some(path_str) = media_path {
            let path = PathBuf::from(&path_str);
            if path.is_file() {
                let start = (dur_secs.max(1) as f32) * frac;
                if self.audio_player.play(&path, start, self.voice_speed) {
                    self.playing_voice_id = Some(msg_id);
                    self.voice_progress = frac;
                } else {
                    self.push_toast(
                        "Audio Playback Unavailable",
                        "Could not start audio playback on this device.",
                        "Audio",
                    );
                }
                return;
            }
        }
        if let (Some(wid), Some(spec)) = (wa_id, media_spec) {
            self.push_toast(
                "Loading Voice Note",
                "Downloading audio from WhatsApp…",
                "Audio",
            );
            self.request_media_download(
                account_id, chat_jid, wid, spec, false, true, outgoing, sender_jid,
            );
        } else {
            self.playing_voice_id = Some(msg_id);
            self.voice_progress = frac;
        }
    }

    pub fn cycle_voice_speed(&mut self) {
        self.voice_speed = if self.voice_speed < 1.25 {
            1.5
        } else if self.voice_speed < 1.75 {
            2.0
        } else {
            1.0
        };
        if self.playing_voice_id == Some(u64::MAX) {
            if let Some((path, dur, _)) = self.recorded_voice_preview.clone() {
                let start = (dur.max(1) as f32) * self.voice_progress.clamp(0.0, 0.98);
                let _ = self.audio_player.play(&path, start, self.voice_speed);
            }
        } else if let Some(mid) = self.playing_voice_id {
            self.seek_voice_note(mid, self.voice_progress);
        }
    }

    pub fn advance_next_voice_note(&mut self, finished_msg_id: u64) {
        if finished_msg_id == u64::MAX {
            return;
        }
        let next_id = self
            .active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .and_then(|c| {
                let pos = c.messages.iter().position(|m| m.id == finished_msg_id)?;
                c.messages
                    .get(pos + 1)
                    .filter(|m| m.voice_note.is_some())
                    .map(|m| m.id)
            });
        if let Some(nid) = next_id {
            self.play_or_toggle_voice_note(nid);
        }
    }

    pub fn jump_to_account_chat(&mut self, account_id: u64, chat_id: Option<u64>) {
        self.select_account(account_id);
        self.set_view(MainView::Chats);
        self.mobile_tab = MobileTab::Inbox;
        if let Some(cid) = chat_id {
            self.select_chat(cid);
        }
        self.quick_switcher_open = false;
        self.quick_switcher_query.clear();
    }

    pub fn jump_to_account_chat_msg(&mut self, account_id: u64, chat_id: u64, msg_id: u64) {
        self.jump_to_account_chat(account_id, Some(chat_id));
        self.scroll_to_msg_id = Some(msg_id);
        self.highlight_msg = Some((msg_id, Instant::now()));
    }

    pub fn lock_now(&mut self) {
        self.locked = true;
        self.lock_pin_input.clear();
        self.lock_error = None;
        self.biometric_auto_prompted = false;
        self.quick_switcher_open = false;
        self.teams.hide_all();
    }

    pub fn start_voice_recording(&mut self) {
        self.audio_player.stop();
        self.playing_voice_id = None;
        if let Some((old_path, _, _)) = self.recorded_voice_preview.take() {
            let _ = std::fs::remove_file(old_path);
        }
        match self.voice_recorder.start() {
            Ok(()) => {
                self.emoji_picker_open = false;
                self.attach_menu_open = false;
                self.quick_replies_open = false;
            }
            Err(err) => {
                self.push_toast("Voice Recording Unavailable", err, "Audio");
            }
        }
    }

    pub fn stop_voice_recording(&mut self) {
        if let Some(rec) = self.voice_recorder.stop() {
            self.recorded_voice_preview = Some(rec);
        } else {
            self.push_toast(
                "Recording Too Short",
                "No audio was captured. Please try again.".to_owned(),
                "Audio",
            );
        }
    }

    pub fn cancel_voice_recording(&mut self) {
        self.voice_recorder.cancel();
        self.audio_player.stop();
        self.playing_voice_id = None;
        if let Some((old_path, _, _)) = self.recorded_voice_preview.take() {
            let _ = std::fs::remove_file(old_path);
        }
    }

    pub fn toggle_preview_voice_recording(&mut self) {
        if self.playing_voice_id == Some(u64::MAX) {
            self.audio_player.stop();
            self.playing_voice_id = None;
            return;
        }
        if let Some((path, _, _)) = &self.recorded_voice_preview {
            if self.audio_player.play(path, 0.0, self.voice_speed) {
                self.playing_voice_id = Some(u64::MAX);
                self.voice_progress = 0.0;
            }
        }
    }

    pub fn send_voice_recording(&mut self) {
        let rec = if self.voice_recorder.is_recording() {
            self.voice_recorder.stop()
        } else {
            self.recorded_voice_preview.take()
        };
        self.audio_player.stop();
        self.playing_voice_id = None;
        let Some((path, duration_secs, bars)) = rec else {
            self.push_toast(
                "Recording Empty",
                "Could not capture voice audio to send.".to_owned(),
                "Audio",
            );
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let target_info = self.active_account().and_then(|a| {
            let cid = a.active_chat_id?;
            let c = a.chats.iter().find(|c| c.id == cid)?;
            Some((cid, c.wa_jid.clone()))
        });
        let Some((chat_id, target_jid)) = target_info else {
            let _ = std::fs::remove_file(&path);
            return;
        };

        let msg_id = self.alloc_id();
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        let saved_path = path.to_string_lossy().to_string();
        let send_status = if is_live && target_jid.is_some() && self.live.is_some() {
            DeliveryStatus::Pending
        } else {
            DeliveryStatus::Sent
        };
        if let Some(acc) = self.active_account_mut() {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.messages.push(Message {
                    id: msg_id,
                    wa_id: None,
                    sender: "You".to_owned(),
                    sender_jid: None,
                    outgoing: true,
                    timestamp_secs: now_secs,
                    timestamp: time.clone(),
                    date_header: None,
                    body: String::new(),
                    status: send_status,
                    edited: false,
                    starred: false,
                    reply_to: None,
                    attachment: None,
                    voice_note: Some(crate::model::VoiceNote {
                        duration_secs: duration_secs.max(1),
                        bars: bars.clone(),
                    }),
                    media_caption: None,
                    media_path: Some(saved_path),
                    media_spec: None,
                    location: None,
                    contact_card: None,
                    poll: None,
                    voice_transcript: None,
                    translated_body: None,
                    delivered_by: Vec::new(),
                    read_by: Vec::new(),
                    played_by: Vec::new(),
                    delivered_at: HashMap::new(),
                    read_at: HashMap::new(),
                    played_at: HashMap::new(),
                    direct_delivered_at: None,
                    direct_read_at: None,
                    direct_played_at: None,
                    reactions: vec![],
                });
                chat.last_timestamp_secs = now_secs;
                chat.last_time = time;
                update_trailing_date_header(&mut chat.messages);
            }
            acc.chats.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.last_timestamp_secs.cmp(&a.last_timestamp_secs))
            });
        }
        if is_live {
            if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                live.send(LiveCommand::SendVoiceNote {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    bytes,
                    duration_secs: duration_secs.max(1),
                    waveform: bars,
                });
            }
        }
        self.play_outgoing_send_sound();
        self.dirty = true;
    }

    pub fn search_gifs(&mut self) {
        self.gif_loading = true;
        self.gif_search_rx = Some(search_gifs_async(self.gif_search_query.clone()));
    }

    pub fn send_gif_item(&mut self, item: GifSearchItem) {
        if self.gif_sending {
            return;
        }
        let target_account_id = self.active_account_id;
        let Some(target_chat_id) = self.active_account().and_then(|a| a.active_chat_id) else {
            return;
        };
        let target_reply = self.replying_to.take();
        self.gif_sending = true;
        let thumb_path = self.gif_thumb_paths.get(&item.preview_url).cloned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.gif_send_rx = Some(rx);
        let title = if item.title.is_empty() {
            "GIF".to_owned()
        } else {
            item.title.clone()
        };
        let is_mp4 = item.is_mp4;
        let send_url = item.send_url;
        let _ = std::thread::Builder::new()
            .name("obsidian-gif-send".to_owned())
            .spawn(move || {
                let res = fetch_tenor_media_bytes(&send_url, 8 * 1024 * 1024).map(|bytes| {
                    let thumb_bytes = thumb_path.and_then(|p| std::fs::read(p).ok());
                    (
                        target_account_id,
                        target_chat_id,
                        target_reply,
                        title,
                        bytes,
                        is_mp4,
                        thumb_bytes,
                    )
                });
                let _ = tx.send(res);
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_send_gif(
        &mut self,
        account_id: u64,
        chat_id: u64,
        reply: Option<QuotedReply>,
        title: String,
        bytes: Vec<u8>,
        is_mp4: bool,
        thumb_bytes: Option<Vec<u8>>,
    ) {
        let msg_id = self.alloc_id();
        let time = now_hhmm();
        let is_live_connected = self.link_status(account_id).is_connected();

        // Persist a WebP/GIF preview thumbnail in media cache so the sent GIF renders inline immediately
        let thumb_ext = if thumb_bytes.is_some() {
            "webp"
        } else if is_mp4 {
            "mp4"
        } else {
            "gif"
        };
        let preview_file = media_cache_path(account_id, &format!("gif_{msg_id}"), thumb_ext, false);
        if let Some(parent) = preview_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let preview_path = if let Some(tb) = &thumb_bytes {
            let _ = std::fs::write(&preview_file, tb);
            Some(preview_file.to_string_lossy().into_owned())
        } else if !is_mp4 {
            let _ = std::fs::write(&preview_file, &bytes);
            Some(preview_file.to_string_lossy().into_owned())
        } else {
            None
        };

        let mut live_target: Option<String> = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                    if is_live_connected {
                        live_target = chat.wa_jid.clone();
                    }
                    let send_status = if live_target.is_some() {
                        DeliveryStatus::Pending
                    } else {
                        DeliveryStatus::Sent
                    };
                    let now_secs = chrono::Utc::now().timestamp();
                    chat.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: String::new(),
                        status: send_status,
                        edited: false,
                        starred: false,
                        reply_to: reply.clone(),
                        attachment: None,
                        voice_note: None,
                        media_caption: Some(format!("GIF · {title}")),
                        media_path: preview_path,
                        media_spec: None,
                        location: None,
                        contact_card: None,
                        poll: None,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                    chat.last_timestamp_secs = now_secs;
                    chat.last_time = time;
                    update_trailing_date_header(&mut chat.messages);
                }
                acc.chats
                    .sort_by_key(|a| std::cmp::Reverse(a.last_timestamp_secs));
                acc.chats.sort_by_key(|a| !a.pinned);
        }

        if let Some(jid) = live_target {
            if let Some(live) = &self.live {
                let (filename, mimetype, is_image) = if is_mp4 {
                    ("animated.mp4".to_owned(), "video/mp4".to_owned(), false)
                } else {
                    ("animated.gif".to_owned(), "image/gif".to_owned(), true)
                };
                live.send(LiveCommand::SendMedia {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    bytes,
                    filename,
                    mimetype,
                    caption: None,
                    is_image,
                    gif_playback: is_mp4,
                    thumb_bytes,
                    reply_to: reply,
                });
            }
        }
        self.play_outgoing_send_sound();
        self.gif_picker_open = false;
        self.dirty = true;
    }

    pub fn poll_background_services(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.startup_load_rx {
            match rx.try_recv() {
                Ok(payload) => {
                    self.startup_load_rx = None;
                    self.finish_async_startup(payload, ctx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.startup_load_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    return;
                }
            }
        }
        self.window_focused =
            ctx.input(|i| i.focused) || crate::android_bridge::is_native_composer_window_focused();
        self.pump_full_history_sync();

        // 0. Drain decoded avatar & media images from background worker (paced GPU uploads)
        let max_uploads = if cfg!(target_os = "android") { 4 } else { 8 };
        let mut decoded_batch = Vec::with_capacity(max_uploads);
        if let Some(rx) = &self.img_res_rx {
            while decoded_batch.len() < max_uploads {
                match rx.try_recv() {
                    Ok(item) => decoded_batch.push(item),
                    Err(_) => break,
                }
            }
        }
        if !decoded_batch.is_empty() {
            let max_avatars = if cfg!(target_os = "android") {
                160
            } else {
                280
            };
            let max_media = if cfg!(target_os = "android") { 56 } else { 120 };
            for item in decoded_batch {
                self.img_inflight
                    .remove(&(item.is_avatar, item.cache_key.clone()));
                self.cache_tick = self.cache_tick.wrapping_add(1);
                if item.is_avatar {
                    let handle = item.image.map(|img| {
                        ctx.load_texture(
                            format!("avatar:{}", item.cache_key),
                            img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    self.avatar_lru
                        .insert(item.cache_key.clone(), self.cache_tick);
                    self.avatar_textures.insert(item.cache_key, handle);
                    evict_lru_entries(
                        &mut self.avatar_textures,
                        &mut self.avatar_lru,
                        max_avatars,
                        48,
                    );
                } else {
                    let handle = item.image.map(|img| {
                        ctx.load_texture(
                            format!("media:{}", item.cache_key),
                            img,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    self.media_lru
                        .insert(item.cache_key.clone(), self.cache_tick);
                    self.media_textures.insert(item.cache_key, handle);
                    evict_lru_entries(&mut self.media_textures, &mut self.media_lru, max_media, 24);
                }
            }
            ctx.request_repaint();
        }

        // 0b. Drain fetched link previews & backup restore file-picker result
        if let Some(rx) = &self.link_preview_rx {
            let mut got = false;
            while let Ok((url, prev)) = rx.try_recv() {
                self.link_preview_inflight.remove(&url);
                self.cache_tick = self.cache_tick.wrapping_add(1);
                self.link_preview_lru.insert(url.clone(), self.cache_tick);
                self.link_previews.insert(url, prev);
                evict_lru_entries(&mut self.link_previews, &mut self.link_preview_lru, 256, 64);
                got = true;
            }
            if got {
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.backup_restore_rx {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    self.backup_restore_rx = None;
                    self.apply_backup_file(&path);
                    ctx.request_repaint();
                }
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.backup_restore_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.wallpaper_picker_rx {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    self.wallpaper_picker_rx = None;
                    self.apply_wallpaper_file(&path);
                    self.wallpaper_picker_target = None;
                    ctx.request_repaint();
                }
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.wallpaper_picker_rx = None;
                    self.wallpaper_picker_target = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.gif_search_rx {
            match rx.try_recv() {
                Ok(Ok(items)) => {
                    self.gif_search_rx = None;
                    self.gif_loading = false;
                    let missing: Vec<String> = items
                        .iter()
                        .map(|i| i.preview_url.clone())
                        .filter(|u| !self.gif_thumb_paths.contains_key(u))
                        .collect();
                    self.gif_results = items;
                    if !missing.is_empty() {
                        let (tx, trx) = std::sync::mpsc::channel();
                        self.gif_thumb_rx = Some(trx);
                        let _ = std::thread::Builder::new()
                            .name("obsidian-gif-thumbs".to_owned())
                            .spawn(move || {
                                let dir = crate::model::app_data_dir()
                                    .join("media_cache")
                                    .join("gifs");
                                let _ = std::fs::create_dir_all(&dir);
                                for url in missing {
                                    let mut hash: u64 = 14695981039346656037;
                                    for b in url.as_bytes() {
                                        hash ^= *b as u64;
                                        hash = hash.wrapping_mul(1099511628211);
                                    }
                                    let ext = if url.ends_with(".gif") { "gif" } else { "webp" };
                                    let path = dir.join(format!("{hash:016x}.{ext}"));
                                    if !path.is_file() {
                                        if let Ok(bytes) =
                                            fetch_tenor_media_bytes(&url, 2 * 1024 * 1024)
                                        {
                                            let _ = std::fs::write(&path, &bytes);
                                        }
                                    }
                                    if path.is_file() {
                                        let _ = tx.send((url, path.to_string_lossy().into_owned()));
                                    }
                                }
                            });
                    }
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.gif_search_rx = None;
                    self.gif_loading = false;
                    self.push_toast("GIF Search Failed", err, "GIFs");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.gif_search_rx = None;
                    self.gif_loading = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.gif_thumb_rx {
            let mut got = false;
            let mut disconnected = false;
            loop {
                match rx.try_recv() {
                    Ok((url, path)) => {
                        if self.gif_thumb_paths.len() >= 200 {
                            self.gif_thumb_paths.clear();
                        }
                        self.gif_thumb_paths.insert(url, path);
                        got = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                }
            }
            if disconnected {
                self.gif_thumb_rx = None;
            }
            if got {
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.gif_send_rx {
            match rx.try_recv() {
                Ok(Ok((aid, cid, reply, title, bytes, is_mp4, thumb_bytes))) => {
                    self.gif_send_rx = None;
                    self.gif_sending = false;
                    self.finish_send_gif(aid, cid, reply, title, bytes, is_mp4, thumb_bytes);
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.gif_send_rx = None;
                    self.gif_sending = false;
                    self.push_toast("Could Not Send GIF", err, "GIFs");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.gif_send_rx = None;
                    self.gif_sending = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 1. Poll async native file picker
        if let Some(rx) = &self.file_picker_rx {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    self.file_picker_rx = None;
                    self.attach_file_from_path(path);
                    ctx.request_repaint();
                }
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.file_picker_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 1b. Poll async message translation
        if let Some((acc_id, cid, mid, ref rx)) = self.translate_rx {
            match rx.try_recv() {
                Ok(Ok(translated)) => {
                    self.translate_rx = None;
                    if let Some(m) = self
                        .accounts
                        .iter_mut()
                        .find(|a| a.id == acc_id)
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                        .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
                    {
                        m.translated_body = Some(translated);
                        self.dirty = true;
                    }
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.translate_rx = None;
                    self.push_toast("Translation Failed", err, "Translate");
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.translate_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 1c. Poll async voice transcription
        if let Some((acc_id, cid, mid, ref rx)) = self.transcribe_rx {
            match rx.try_recv() {
                Ok(Ok(transcript)) => {
                    self.transcribe_rx = None;
                    if let Some(m) = self
                        .accounts
                        .iter_mut()
                        .find(|a| a.id == acc_id)
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                        .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
                    {
                        m.voice_transcript = Some(transcript);
                        self.dirty = true;
                    }
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.transcribe_rx = None;
                    self.push_toast("Transcription Unavailable", err, "Voice");
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.transcribe_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 2. Poll GitHub Releases update checker
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(state) => {
                    self.update_rx = None;
                    match &state {
                        UpdateCheckState::UpdateAvailable { latest_tag, .. } => {
                            self.log("INFO", format!("New release available: {latest_tag}"));
                            self.push_toast(
                                "Update Available",
                                format!("OnyxHub {latest_tag} is ready on GitHub."),
                                "System",
                            );
                        }
                        UpdateCheckState::UpToDate { latest_tag } => {
                            if self.update_notify_up_to_date {
                                self.push_toast(
                                    "Up to Date",
                                    format!(
                                        "OnyxHub v{} is up to date ({latest_tag}).",
                                        env!("CARGO_PKG_VERSION")
                                    ),
                                    "System",
                                );
                            }
                        }
                        UpdateCheckState::Error(err) if self.update_notify_up_to_date => {
                            self.push_toast("Update Check Failed", err.clone(), "System");
                        }
                        _ => {}
                    }
                    self.update_state = state;
                    self.update_notify_up_to_date = false;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.update_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 2b. Poll in-app update download
        if let Some(rx) = &self.update_download_rx {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    self.update_download_rx = None;
                    let fname = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("update")
                        .to_owned();
                    self.update_download_state = UpdateDownloadState::Ready(path.clone());
                    #[cfg(target_os = "android")]
                    {
                        let launched =
                            crate::android_bridge::android_install_apk(&path.to_string_lossy());
                        self.push_toast(
                            "Update Ready",
                            if launched {
                                format!("Opening installer for {fname}…")
                            } else {
                                format!("Downloaded {fname}. Tap Install to finish.")
                            },
                            "System",
                        );
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        open_local_file(path.parent().unwrap_or(&path));
                        self.push_toast(
                            "Update Downloaded",
                            format!("Saved {fname} and opened your downloads folder."),
                            "System",
                        );
                    }
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.update_download_rx = None;
                    self.update_download_state = UpdateDownloadState::Error(err.clone());
                    self.push_toast("Update Download Failed", err, "System");
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.update_download_rx = None;
                    self.update_download_state =
                        UpdateDownloadState::Error("Update download interrupted.".to_owned());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 2c. Drain Android notification inline replies / mark-read actions, biometric unlocks & Share Sheet payloads
        for action in crate::android_bridge::drain_android_notif_actions() {
            match action {
                crate::android_bridge::AndroidNotifAction::Reply {
                    account_id,
                    chat_id,
                    chat_jid,
                    text,
                    already_sent_headless,
                } => {
                    let resolved_cid =
                        self.accounts
                            .iter()
                            .find(|a| a.id == account_id)
                            .and_then(|a| {
                                a.chats
                                    .iter()
                                    .find(|c| {
                                        (chat_id > 0 && c.id == chat_id)
                                            || (!chat_jid.is_empty()
                                                && chat_matches_jid(
                                                    c,
                                                    &chat_jid,
                                                    None,
                                                    &a.lid_pn_map,
                                                ))
                                    })
                                    .map(|c| c.id)
                            });
                    if let Some(cid) = resolved_cid {
                        self.send_quick_reply_internal(
                            account_id,
                            cid,
                            &text,
                            true,
                            !already_sent_headless,
                        );
                    }
                }
                crate::android_bridge::AndroidNotifAction::MarkRead {
                    account_id,
                    chat_id,
                    chat_jid,
                    already_sent_headless,
                } => {
                    let can_live = !already_sent_headless && self.link_status(account_id).is_connected();
                    let global_read = self.settings.send_read_receipts;
                    let mut mark_batches: Vec<(String, Vec<String>, Option<String>)> = Vec::new();
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(c) = acc.chats.iter_mut().find(|c| {
                            (chat_id > 0 && c.id == chat_id)
                                || (!chat_jid.is_empty()
                                    && chat_matches_jid(c, &chat_jid, None, &acc.lid_pn_map))
                        }) {
                            if can_live && c.read_receipt_mode.should_send(global_read) {
                                if let Some(jid) = c.wa_jid.clone() {
                                    let mut by_sender: HashMap<Option<String>, Vec<String>> =
                                        HashMap::new();
                                    let limit = c.unread_count.max(5);
                                    for m in
                                        c.messages.iter().rev().filter(|m| !m.outgoing).take(limit)
                                    {
                                        if let Some(wid) = &m.wa_id {
                                            if !wid.is_empty() {
                                                let s = if c.is_group {
                                                    m.sender_jid.clone()
                                                } else {
                                                    None
                                                };
                                                by_sender.entry(s).or_default().push(wid.clone());
                                            }
                                        }
                                    }
                                    for (s, ids) in by_sender {
                                        if !ids.is_empty() {
                                            mark_batches.push((jid.clone(), ids, s));
                                        }
                                    }
                                }
                            }
                            c.unread_count = 0;
                            self.dirty = true;
                        }
                    }
                    if let Some(live) = &self.live {
                        for (jid, wa_ids, sender_jid) in mark_batches {
                            live.send(LiveCommand::MarkRead {
                                account_id,
                                jid,
                                wa_ids,
                                sender_jid,
                            });
                        }
                    }
                }
            }
        }
        if crate::android_bridge::take_android_biometric_unlocked() {
            self.locked = false;
            self.lock_pin_input.clear();
            self.lock_error = None;
            self.biometric_auto_prompted = false;
            self.last_activity_at = Instant::now();
            ctx.request_repaint();
        }
        if self.screenshot_path.is_none()
            && !self.locked
            && self.frames_drawn >= 5
            && self.startup_load_rx.is_none()
        {
            if let Some(share) = crate::android_bridge::poll_android_incoming_share() {
                self.pending_incoming_share = Some(share);
                self.share_picker_query.clear();
                ctx.request_repaint();
            }
        }

        // 3. Keep system tray & interactive desktop notification hub alive
        if self.screenshot_path.is_none() {
            if self.notif_hub.is_none() {
                let wake_ctx = ctx.clone();
                self.notif_hub = Some(DesktopNotificationHub::spawn(Some(Arc::new(move || {
                    wake_ctx.request_repaint();
                }))));
            }
            if self.settings.show_tray_icon && self.tray.is_none() {
                self.tray = Some(TrayManager::start());
            } else if !self.settings.show_tray_icon && self.tray.is_some() {
                self.tray = None;
            }
        }

        let notif_events = self
            .notif_hub
            .as_ref()
            .map(DesktopNotificationHub::poll_events)
            .unwrap_or_default();
        for ev in notif_events {
            match ev {
                NotificationReplyEvent::InlineReply {
                    account_id,
                    chat_id,
                    text,
                } => {
                    if !self.locked {
                        self.send_quick_reply(account_id, chat_id, &text);
                        ctx.request_repaint();
                    }
                }
                NotificationReplyEvent::OpenChat {
                    account_id,
                    chat_id,
                } => {
                    self.jump_to_account_chat(account_id, Some(chat_id));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            }
        }

        // 3b. Fire due scheduled messages and due message reminders
        if self.screenshot_path.is_none() {
            let now_ts = chrono::Utc::now().timestamp();
            if !self.scheduled_messages.is_empty() {
                let mut due = Vec::new();
                let statuses = self.link_statuses.clone();
                let has_live = self.live.is_some();
                self.scheduled_messages.retain(|sm| {
                    if sm.send_at_secs <= now_ts {
                        let connected = !has_live
                            || statuses
                                .get(&sm.account_id)
                                .is_some_and(|s| s.is_connected());
                        if connected {
                            due.push(sm.clone());
                            false
                        } else {
                            // Keep queued until WhatsApp reconnects instead of silently dropping!
                            true
                        }
                    } else {
                        true
                    }
                });
                for sm in due {
                    self.send_quick_reply(sm.account_id, sm.chat_id, &sm.body);
                    self.push_toast(
                        "Scheduled Message Sent",
                        format!("Sent to {}", sm.chat_name),
                        "Schedule",
                    );
                    self.dirty = true;
                    ctx.request_repaint();
                }
            }
            if !self.reminders.is_empty() {
                let mut due_rem = Vec::new();
                self.reminders.retain(|rm| {
                    if rm.remind_at_secs <= now_ts {
                        due_rem.push(rm.clone());
                        false
                    } else {
                        true
                    }
                });
                for rm in due_rem {
                    let hide_locked = self.locked && self.settings.notify_hide_when_locked;
                    let title = if hide_locked {
                        "OnyxHub Reminder".to_owned()
                    } else {
                        format!("Reminder · {}", rm.chat_name)
                    };
                    let body = if hide_locked {
                        "You have a message reminder".to_owned()
                    } else {
                        format!("{}: {}", rm.sender, rm.preview)
                    };
                    if !hide_locked {
                        self.push_message_toast(
                            title.clone(),
                            body.clone(),
                            "Reminder",
                            rm.account_id,
                            rm.chat_id,
                        );
                    }
                    if self.settings.notifications_enabled && !self.settings.global_mute {
                        if let Some(hub) = &self.notif_hub {
                            hub.notify(
                                title,
                                body,
                                (!hide_locked).then_some((rm.account_id, rm.chat_id)),
                                format!("Reply to {}…", rm.chat_name),
                            );
                        } else {
                            send_os_notification(title, body);
                        }
                        if self.settings.notification_sound {
                            let tone = self
                                .accounts
                                .iter()
                                .find(|a| a.id == rm.account_id)
                                .map(|a| a.notify_sound)
                                .unwrap_or_default();
                            play_notification_tone(tone);
                        }
                    }
                    self.dirty = true;
                    ctx.request_repaint();
                }
            }
            if !self.scheduled_messages.is_empty() || !self.reminders.is_empty() {
                ctx.request_repaint_after(Duration::from_secs(10));
            }
            // Auto-unmute chats whose timed mute duration has expired (swept at most every 5s)
            if self.last_mute_sweep_at.elapsed() >= Duration::from_secs(5) {
                self.last_mute_sweep_at = std::time::Instant::now();
                let mut any_timed_mute = false;
                for acc in &mut self.accounts {
                    for c in &mut acc.chats {
                        if let Some(until) = c.muted_until_secs {
                            if until <= now_ts {
                                c.muted = false;
                                c.muted_until_secs = None;
                                self.dirty = true;
                            } else if c.muted {
                                any_timed_mute = true;
                            } else {
                                c.muted_until_secs = None;
                            }
                        }
                    }
                }
                if any_timed_mute {
                    ctx.request_repaint_after(Duration::from_secs(30));
                }
            }
        }

        // 4. Sync window title & system tray unread badge (desktop only)
        #[cfg(not(target_os = "android"))]
        {
            let total_unread: usize = self
                .accounts
                .iter()
                .map(|a| a.unread_total())
                .sum::<usize>()
                + self.teams.total_unread();
            let want_title = format_window_title(total_unread);
            if want_title != self.last_window_title {
                self.last_window_title = want_title.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(want_title));
            }

            let dnd = self.settings.global_mute;
            let tray_actions = if let Some(tray) = &mut self.tray {
                tray.update(total_unread, dnd);
                tray.poll()
            } else {
                Vec::new()
            };
            for action in tray_actions {
                match action {
                    TrayAction::ShowWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx.request_repaint();
                    }
                    TrayAction::ToggleDnd => {
                        self.settings.global_mute = !self.settings.global_mute;
                        self.dirty = true;
                        ctx.request_repaint();
                    }
                    TrayAction::Quit => {
                        self.flush_save_sync();
                        self.force_quit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }

        // 5. Handle window close button (X): close cleanly by default, or hide/minimize to tray
        //    only if the user explicitly enabled `close_to_tray`.
        if self.screenshot_path.is_none() && ctx.input(|i| i.viewport().close_requested()) {
            let should_hide_to_tray = !self.force_quit
                && self.settings.close_to_tray
                && self.settings.show_tray_icon
                && self.tray.is_some();
            if should_hide_to_tray {
                self.teams.hide_all();
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                // Wayland compositors ignore `Visible(false)` on xdg_toplevel windows;
                // minimize instead on Wayland so X actually hides the window.
                let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
                if is_wayland {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            } else {
                self.teams.close_all();
                self.audio_player.stop();
                self.tray = None;
                self.flush_save_sync();
            }
        }

        // 6. Check if real voice note playback finished
        if self.playing_voice_id.is_some()
            && self.audio_player.is_finished()
            && self.voice_progress > 0.05
        {
            let finished = self.playing_voice_id.take();
            self.voice_progress = 0.0;
            if let Some(fid) = finished {
                self.advance_next_voice_note(fid);
            }
        }
    }

    pub fn fetch_active_contact_details(&self) {
        let Some(live) = &self.live else {
            return;
        };
        let account_id = self.active_account_id;
        if !self.link_status(account_id).is_connected() {
            return;
        }
        if let Some(chat) = self.active_account().and_then(|a| {
            a.active_chat_id
                .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
        }) {
            if let Some(jid) = chat.wa_jid.clone() {
                live.send(LiveCommand::FetchContactDetails {
                    account_id,
                    jid,
                    alt_jid: chat.alt_jid.clone(),
                    is_group: chat.is_group,
                });
            }
        }
    }

    pub fn account_own_digits(&self, account_id: u64) -> String {
        let jid_opt = match self.link_status(account_id) {
            LiveLinkStatus::Connected { jid } | LiveLinkStatus::Paired { jid } => jid,
            _ => None,
        };
        if let Some(d) = jid_opt
            .as_deref()
            .map(jid_user_digits)
            .filter(|d| !d.is_empty())
        {
            return d;
        }
        self.accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.phone.chars().filter(|c| c.is_ascii_digit()).collect())
            .unwrap_or_default()
    }

    pub fn resolve_message_info(&self, chat_id: u64, msg_id: u64) -> Option<MessageReceiptInfo> {
        let acc = self.active_account()?;
        let chat = acc.chats.iter().find(|c| c.id == chat_id)?;
        let msg = chat.messages.iter().find(|m| m.id == msg_id)?;
        let my_digits = self.account_own_digits(acc.id);
        let expected_others = group_expected_others(chat);
        let is_voice = msg.voice_note.is_some();

        let lookup_ts = |map: &HashMap<String, i64>, canon: &str, raw: &str| -> Option<String> {
            map.get(canon)
                .or_else(|| map.get(raw))
                .and_then(|&ts| (ts > 0).then(|| format_receipt_time(ts)))
        };

        let resolve_rows = |jids: &[String], ts_map: &HashMap<String, i64>| {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for j in jids {
                let canon = canonical_actor_key(j, None, &acc.lid_pn_map);
                if !seen.insert(canon.clone()) {
                    continue;
                }
                let (name, sub, is_you) =
                    resolve_member_display(acc, &my_digits, &canon, None, None, None);
                if !is_you {
                    let t = lookup_ts(ts_map, &canon, j);
                    out.push((name, sub, t));
                }
            }
            out.sort_by_key(|a| a.0.to_lowercase());
            out
        };

        let (played_rows, read_rows, delivered_rows) = if chat.is_group {
            let played_set: HashSet<String> = msg
                .played_by
                .iter()
                .map(|j| canonical_actor_key(j, None, &acc.lid_pn_map))
                .collect();
            let played_r = if is_voice {
                resolve_rows(&msg.played_by, &msg.played_at)
            } else {
                Vec::new()
            };
            let read_only: Vec<String> = if is_voice {
                msg.read_by
                    .iter()
                    .filter(|j| !played_set.contains(&canonical_actor_key(j, None, &acc.lid_pn_map)))
                    .cloned()
                    .collect()
            } else {
                msg.read_by.clone()
            };
            let read_r = resolve_rows(&read_only, &msg.read_at);
            let read_set: HashSet<String> = msg
                .read_by
                .iter()
                .map(|j| canonical_actor_key(j, None, &acc.lid_pn_map))
                .collect();
            let delivered_only: Vec<String> = msg
                .delivered_by
                .iter()
                .filter(|j| {
                    let c = canonical_actor_key(j, None, &acc.lid_pn_map);
                    !read_set.contains(&c) && !played_set.contains(&c)
                })
                .cloned()
                .collect();
            let deliv_r = resolve_rows(&delivered_only, &msg.delivered_at);
            (played_r, read_r, deliv_r)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

        let preview = if !msg.body.trim().is_empty() {
            msg.body.clone()
        } else if let Some(cap) = &msg.media_caption {
            cap.clone()
        } else if let Some(att) = &msg.attachment {
            format!("File: {}", att.filename)
        } else if is_voice {
            "Voice message".to_owned()
        } else {
            "Message".to_owned()
        };
        Some(MessageReceiptInfo {
            status: msg.status,
            is_group: chat.is_group,
            is_voice,
            expected_others,
            played_rows,
            read_rows,
            delivered_rows,
            direct_delivered_time: msg.direct_delivered_at.map(format_receipt_time),
            direct_read_time: msg.direct_read_at.map(format_receipt_time),
            direct_played_time: msg.direct_played_at.map(format_receipt_time),
            preview,
            timestamp: msg.timestamp.clone(),
        })
    }

    pub fn set_chat_read_receipt_mode(
        &mut self,
        account_id: u64,
        chat_id: u64,
        mode: crate::model::ReadReceiptMode,
    ) {
        let mut updated_name = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if let Some(c) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                if c.read_receipt_mode != mode {
                    c.read_receipt_mode = mode;
                    self.dirty = true;
                }
                updated_name = Some(c.display_name().to_owned());
            }
        }
        if let Some(name) = updated_name {
            let desc = match mode {
                crate::model::ReadReceiptMode::AlwaysSend => {
                    format!("Blue ticks always sent to {name}.")
                }
                crate::model::ReadReceiptMode::NeverSend => {
                    format!("Gray ticks only (no blue ticks sent to {name}).")
                }
                crate::model::ReadReceiptMode::Default => {
                    format!("Using global read receipt setting for {name}.")
                }
            };
            self.push_toast("Read Ticks Updated", desc, "Privacy");
        }
        if mode == crate::model::ReadReceiptMode::NeverSend
            && self.settings.keep_receiving_read_receipts
            && self.server_read_receipts.get(&account_id) == Some(&false)
        {
            if let Some(live) = &self.live {
                live.send(LiveCommand::SyncServerReadReceipts {
                    account_id,
                    ensure_enabled: true,
                });
            }
        }
    }

    pub fn any_chat_hiding_read_receipts(&self) -> bool {
        !self.settings.send_read_receipts
            || self.accounts.iter().any(|a| {
                a.chats
                    .iter()
                    .any(|c| c.read_receipt_mode == crate::model::ReadReceiptMode::NeverSend)
            })
    }

    pub fn ensure_server_read_receipts_for_connected_accounts(&mut self) {
        let connected_ids: Vec<u64> = self
            .accounts
            .iter()
            .filter(|a| self.link_status(a.id).is_connected())
            .map(|a| a.id)
            .collect();
        if let Some(live) = &self.live {
            for account_id in connected_ids {
                live.send(LiveCommand::SyncServerReadReceipts {
                    account_id,
                    ensure_enabled: true,
                });
            }
        }
    }

    pub fn set_hide_my_online_status(&mut self, hide: bool) {
        self.settings.hide_my_online_status = hide;
        self.dirty = true;
        crate::live::set_hide_my_online_status(hide);
        let wa_ids: Vec<u64> = self
            .accounts
            .iter()
            .filter(|a| a.enabled && !a.provider.is_web_app())
            .map(|a| a.id)
            .collect();
        if let Some(live) = &self.live {
            for account_id in wa_ids {
                live.send(LiveCommand::SetPresenceMode {
                    account_id,
                    hide_online: hide,
                });
            }
        }
        if hide && self.settings.keep_seeing_others_last_seen {
            self.ensure_server_last_seen_for_connected_accounts();
        }
        let msg = if hide {
            "OnyxHub will stay offline without broadcasting your online presence while still showing others' last seen."
        } else {
            "Online status sharing restored when OnyxHub connects."
        };
        self.push_toast("Online Status Updated", msg, "Privacy");
    }

    pub fn ensure_server_last_seen_for_connected_accounts(&mut self) {
        let connected_ids: Vec<u64> = self
            .accounts
            .iter()
            .filter(|a| self.link_status(a.id).is_connected())
            .map(|a| a.id)
            .collect();
        if let Some(live) = &self.live {
            for account_id in connected_ids {
                self.server_last_seen_sync_sent.insert(account_id);
                live.send(LiveCommand::SyncServerLastSeen {
                    account_id,
                    ensure_enabled: true,
                });
            }
        }
    }

    pub fn set_all_chats_read_receipt_mode(&mut self, hide_all: bool) {
        self.settings.send_read_receipts = !hide_all;
        for acc in &mut self.accounts {
            for c in &mut acc.chats {
                c.read_receipt_mode = crate::model::ReadReceiptMode::Default;
            }
        }
        self.dirty = true;
        if hide_all && self.settings.keep_receiving_read_receipts {
            self.ensure_server_read_receipts_for_connected_accounts();
        }
        let msg = if hide_all {
            "Everyone now sees gray ticks when you read here; you still see double colored ticks when they read yours."
        } else {
            "Default blue read ticks restored for all chats."
        };
        self.push_toast("Read Ticks Updated", msg, "Privacy");
    }

    pub fn resolve_group_participants(&self, chat: &Chat) -> Vec<(String, Option<String>, bool)> {
        let Some(acc) = self.active_account() else {
            return chat
                .participants
                .iter()
                .map(|s| (s.clone(), None, false))
                .collect();
        };
        let my_jid = match self.link_status(acc.id) {
            LiveLinkStatus::Connected { jid } | LiveLinkStatus::Paired { jid } => jid,
            _ => None,
        };
        let my_digits: String = my_jid
            .as_deref()
            .map(jid_user_digits)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| acc.phone.chars().filter(|c| c.is_ascii_digit()).collect());

        let mut rows: Vec<(u8, String, Option<String>, bool)> = Vec::new();

        if !chat.participant_entries.is_empty() {
            for entry in &chat.participant_entries {
                let (name, sub, is_you) = resolve_member_display(
                    acc,
                    &my_digits,
                    &entry.jid,
                    entry.phone_jid.as_deref(),
                    entry.lid_jid.as_deref(),
                    entry.display_name.as_deref(),
                );
                let sort_group = if is_you {
                    0
                } else if entry.is_admin {
                    1
                } else if !looks_like_raw_number(&name) {
                    2
                } else {
                    3
                };
                rows.push((sort_group, name, sub, entry.is_admin));
            }
        } else {
            // Backwards-compatible live resolution for groups already cached in state.json
            // that only stored raw "+905..." / "+190344444563650" strings in `chat.participants`.
            for raw in &chat.participants {
                let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
                let (jid_guess, pn_guess, lid_guess) = if digits.len() >= 14 {
                    let lid = format!("{digits}@lid");
                    let mapped = acc.lid_pn_map.get(&lid).cloned();
                    (lid.clone(), mapped, Some(lid))
                } else if digits.len() >= 7 {
                    let pn = format!("{digits}@s.whatsapp.net");
                    let mapped = acc.lid_pn_map.get(&pn).cloned();
                    (pn.clone(), Some(pn), mapped)
                } else {
                    (raw.clone(), None, None)
                };
                let (name, sub, is_you) = resolve_member_display(
                    acc,
                    &my_digits,
                    &jid_guess,
                    pn_guess.as_deref(),
                    lid_guess.as_deref(),
                    (!looks_like_raw_number(raw)).then_some(raw.as_str()),
                );
                let sort_group = if is_you {
                    0
                } else if !looks_like_raw_number(&name) {
                    2
                } else {
                    3
                };
                rows.push((sort_group, name, sub, false));
            }
        }

        rows.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        rows.into_iter()
            .map(|(_, name, sub, admin)| (name, sub, admin))
            .collect()
    }

    /// Compares recent messages decrypted in `whatsapp-rust`'s SQLite store against our saved
    /// chats and automatically asks the user's primary phone via WhatsApp PDO to resend any
    /// missing messages (e.g. messages received while minimized or before state.json flushed).
    pub fn request_missed_message_recovery(
        &mut self,
        account_id: u64,
        chat_id: Option<u64>,
        force: bool,
    ) {
        if !self.link_status(account_id).is_connected() {
            return;
        }
        if !force && chat_id.is_none() && !self.missed_recovery_done.insert(account_id) {
            return;
        }
        let Some(acc) = self.accounts.iter().find(|a| a.id == account_id) else {
            return;
        };
        if acc.provider != AccountProvider::WhatsApp {
            return;
        }
        let mut known_wa_ids = HashSet::new();
        let mut filter_chat_jids: Option<HashSet<String>> = None;
        if let Some(cid) = chat_id {
            if let Some(chat) = acc.chats.iter().find(|c| c.id == cid) {
                let mut set = HashSet::new();
                if let Some(wj) = &chat.wa_jid {
                    set.insert(wj.clone());
                    if let Some(mapped) = acc.lid_pn_map.get(wj) {
                        set.insert(mapped.clone());
                    }
                }
                if let Some(aj) = &chat.alt_jid {
                    set.insert(aj.clone());
                    if let Some(mapped) = acc.lid_pn_map.get(aj) {
                        set.insert(mapped.clone());
                    }
                }
                for m in &chat.messages {
                    if let Some(wid) = m.wa_id.as_ref().filter(|s| !s.is_empty()) {
                        known_wa_ids.insert(wid.clone());
                    }
                }
                if !set.is_empty() {
                    filter_chat_jids = Some(set);
                }
            } else {
                return;
            }
        } else {
            for chat in &acc.chats {
                for m in &chat.messages {
                    if let Some(wid) = m.wa_id.as_ref().filter(|s| !s.is_empty()) {
                        known_wa_ids.insert(wid.clone());
                    }
                }
            }
        }
        if let Some(live) = &self.live {
            live.send(LiveCommand::RecoverMissedMessages {
                account_id,
                db_path: session_db_path(account_id),
                known_wa_ids,
                filter_chat_jids,
            });
        }
    }

    /// Requests on-demand history sync from the user's primary phone for a chat (automatic for
    /// groups with missing sender metadata, or manual for any 1-on-1 or group conversation).
    pub fn request_group_history_repair(&mut self, account_id: u64, chat_id: u64, force: bool) {
        if !self.link_status(account_id).is_connected() {
            return;
        }
        if force {
            self.request_missed_message_recovery(account_id, Some(chat_id), true);
        }
        let req = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .and_then(|acc| acc.chats.iter().find(|c| c.id == chat_id))
            .and_then(|chat| {
                if !force && !chat.is_group {
                    return None;
                }
                let chat_jid = chat.wa_jid.clone()?;
                let needs_repair = chat.is_group
                    && chat.messages.iter().any(|m| {
                        !m.outgoing
                            && (m.sender_jid.is_none()
                                || m.sender == chat.name
                                || looks_like_raw_number(&m.sender))
                    });
                if !force && !needs_repair {
                    return None;
                }
                // When repairing missing senders, anchor from the newest message (so we
                // re-fetch the visible history right below it). When manually loading older
                // messages after repair, anchor from the oldest message to page backwards!
                let anchor = if needs_repair {
                    chat.messages
                        .iter()
                        .rev()
                        .find(|m| m.wa_id.as_deref().is_some_and(|id| !id.is_empty()))
                } else {
                    chat.messages
                        .iter()
                        .find(|m| m.wa_id.as_deref().is_some_and(|id| !id.is_empty()))
                }?;
                let anchor_id = anchor.wa_id.clone()?;
                let ts_ms = anchor.timestamp_secs.max(1).saturating_mul(1000);
                Some((chat_jid, anchor_id, anchor.outgoing, ts_ms))
            });

        let Some((chat_jid, anchor_msg_id, anchor_from_me, anchor_timestamp_ms)) = req else {
            return;
        };
        if !force
            && !self
                .history_repaired_chats
                .insert((account_id, chat_jid.clone()))
        {
            return;
        }
        if let Some(live) = &self.live {
            self.history_repair_inflight
                .insert((account_id, chat_jid.clone()));
            live.send(LiveCommand::FetchHistory {
                account_id,
                chat_jid,
                anchor_msg_id,
                anchor_from_me,
                anchor_timestamp_ms,
                count: 80,
            });
        }
    }

    /// Resolves all incoming group message sender names LIVE against saved contacts, chats,
    /// and LID maps without cloning any `Message` structs, returning `(display_name, color)`
    /// keyed by message id so every speaker stands out clearly.
    pub fn resolve_group_senders_for_chat(
        &self,
        chat_id: u64,
    ) -> HashMap<u64, (String, egui::Color32)> {
        let mut out = HashMap::new();
        let Some(acc) = self.active_account() else {
            return out;
        };
        let Some(chat) = acc.chats.iter().find(|c| c.id == chat_id) else {
            return out;
        };
        if !chat.is_group {
            return out;
        }
        let chat_name = chat.name.as_str();
        let my_digits = self.account_own_digits(acc.id);
        let repair_inflight = chat.wa_jid.as_ref().is_some_and(|jid| {
            self.history_repair_inflight
                .contains(&(acc.id, jid.clone()))
        });

        for msg in &chat.messages {
            if msg.outgoing {
                continue;
            }
            let entry = if let Some(sj) = msg.sender_jid.as_deref() {
                let fallback = if msg.sender != chat_name && !looks_like_raw_number(&msg.sender) {
                    Some(msg.sender.as_str())
                } else {
                    None
                };
                let (resolved, _, _) =
                    resolve_member_display(acc, &my_digits, sj, None, None, fallback);
                let color = sender_color_for_key(&canonical_actor_key(sj, None, &acc.lid_pn_map));
                (resolved, color)
            } else if msg.sender == chat_name {
                let label = if repair_inflight {
                    "Syncing sender…"
                } else {
                    "Group member"
                };
                (label.to_owned(), egui::Color32::from_rgb(0x88, 0x98, 0xa3))
            } else if looks_like_raw_number(&msg.sender) {
                let digits: String = msg.sender.chars().filter(|c| c.is_ascii_digit()).collect();
                if digits.len() >= 7 {
                    let guess = if digits.len() >= 14 {
                        format!("{digits}@lid")
                    } else {
                        format!("{digits}@s.whatsapp.net")
                    };
                    let (resolved, _, _) =
                        resolve_member_display(acc, &my_digits, &guess, None, None, None);
                    (resolved, sender_color_for_key(&guess))
                } else {
                    (msg.sender.clone(), sender_color_for_key(&msg.sender))
                }
            } else {
                (msg.sender.clone(), sender_color_for_key(&msg.sender))
            };
            out.insert(msg.id, entry);
        }
        out
    }

    pub fn select_chat(&mut self, chat_id: u64) {
        self.audio_player.stop();
        self.playing_voice_id = None;
        self.voice_progress = 0.0;
        self.multi_select_mode = false;
        self.selected_msg_ids.clear();
        self.schedule_picker_open = false;
        self.composer_long_press = None;
        self.composer_action_bar_open = false;
        self.native_composer_height_px = 0;
        let mut mark_read_batches: Vec<(u64, String, Vec<String>, Option<String>)> = Vec::new();
        let mut details_req: Option<(u64, String, Option<String>, bool)> = None;
        let mut chat_changed = false;
        let mut had_unread = false;
        let mut slide_dir = 1.0_f32;
        let mut unread_divider: Option<(u64, u64, usize)> = None;
        let account_id = self.active_account_id;
        let is_connected = self.link_status(account_id).is_connected();
        let global_read = self.settings.send_read_receipts;

        if let Some(acc) = self.active_account_mut() {
            if acc.active_chat_id != Some(chat_id) {
                chat_changed = true;
                let old_pos = acc
                    .active_chat_id
                    .and_then(|oid| acc.chats.iter().position(|c| c.id == oid));
                let new_pos = acc.chats.iter().position(|c| c.id == chat_id);
                if let (Some(o), Some(n)) = (old_pos, new_pos) {
                    slide_dir = if n >= o { 1.0 } else { -1.0 };
                }
            }
            acc.active_chat_id = Some(chat_id);
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                if is_connected {
                    if let Some(jid) = chat.wa_jid.clone() {
                        details_req = Some((account_id, jid, chat.alt_jid.clone(), chat.is_group));
                    }
                }
                if chat.unread_count > 0 && is_connected && chat.read_receipt_mode.should_send(global_read) {
                    if let Some(jid) = chat.wa_jid.clone() {
                        let mut by_sender: HashMap<Option<String>, Vec<String>> = HashMap::new();
                        for m in chat
                            .messages
                            .iter()
                            .rev()
                            .filter(|m| !m.outgoing)
                            .take(chat.unread_count.max(5))
                        {
                            if let Some(wid) = &m.wa_id {
                                if !wid.is_empty() {
                                    let s = if chat.is_group {
                                        m.sender_jid.clone()
                                    } else {
                                        None
                                    };
                                    by_sender.entry(s).or_default().push(wid.clone());
                                }
                            }
                        }
                        for (s, ids) in by_sender {
                            if !ids.is_empty() {
                                mark_read_batches.push((account_id, jid.clone(), ids, s));
                            }
                        }
                    }
                }
                if chat.unread_count > 0 {
                    had_unread = true;
                    let unread = chat.unread_count;
                    let first_idx = chat.messages.len().saturating_sub(unread);
                    if let Some(first_msg) = chat.messages.get(first_idx) {
                        unread_divider = Some((chat_id, first_msg.id, unread));
                    }
                }
                chat.unread_count = 0;
            }
        }
        if unread_divider.is_some() || chat_changed {
            self.open_chat_unread_divider = unread_divider;
        }
        if chat_changed {
            self.chat_anim_start = self.last_time_sec;
            self.chat_slide_dir = slide_dir;
        }
        self.mobile_show_conversation = true;
        if let Some(live) = &self.live {
            for (acc_id, jid, wa_ids, sender_jid) in mark_read_batches {
                live.send(LiveCommand::MarkRead {
                    account_id: acc_id,
                    jid,
                    wa_ids,
                    sender_jid,
                });
            }
        }
        if let Some((acc_id, jid, alt_jid, is_group)) = details_req {
            if let Some(live) = &self.live {
                live.send(LiveCommand::FetchContactDetails {
                    account_id: acc_id,
                    jid,
                    alt_jid,
                    is_group,
                });
            }
            if is_group {
                self.request_group_history_repair(acc_id, chat_id, false);
            }
        }
        self.replying_to = None;
        self.editing_message_id = None;
        self.emoji_picker_open = false;
        self.emoji_react_target_msg = None;
        self.attach_menu_open = false;
        self.mobile_msg_sheet = None;
        self.mobile_chat_sheet = None;
        self.conv_search_match_idx = 0;
        self.conv_search_last_key.clear();
        if chat_changed || had_unread {
            self.dirty = true;
        }
        self.preload_chat_media(account_id, chat_id);
        let should_fetch_older = is_connected
            && self
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .is_some_and(|c| c.wa_jid.is_some() && !c.messages.is_empty() && c.messages.len() < 150);
        if should_fetch_older {
            let _ = self.request_chat_older_history(account_id, chat_id, false, false);
        }
    }

    pub fn request_contacts_sync(&mut self, account_id: u64, show_toast: bool) {
        if !self.link_status(account_id).is_connected() {
            if show_toast {
                self.push_toast(
                    "Not Connected",
                    "Connect your WhatsApp account first to sync contacts.",
                    "Contacts",
                );
            }
            return;
        }
        let Some(live) = &self.live else {
            return;
        };
        self.contacts_sync_inflight.insert(account_id);
        live.send(LiveCommand::SyncContactsAndGroups { account_id });
        if show_toast {
            self.push_toast(
                "Syncing Contacts",
                "Loading full contact list from your phone…",
                "Contacts",
            );
        }
    }

    pub fn open_or_start_chat_with_contact(
        &mut self,
        account_id: u64,
        jid: &str,
        display_name: &str,
    ) {
        self.active_account_id = account_id;
        self.set_view(MainView::Chats);
        self.mobile_tab = MobileTab::Inbox;
        let existing_id = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .and_then(|acc| {
                acc.chats
                    .iter()
                    .find(|c| chat_matches_jid(c, jid, None, &acc.lid_pn_map))
                    .map(|c| c.id)
            });
        if let Some(cid) = existing_id {
            self.select_chat(cid);
            return;
        }
        let new_chat_id = self.alloc_id();
        let phone = crate::live::friendly_jid_name(jid);
        let name = if display_name.trim().is_empty() {
            if phone.is_empty() {
                jid.to_owned()
            } else {
                phone.clone()
            }
        } else {
            display_name.trim().to_owned()
        };
        let initials = make_initials(&name);
        let seed = hash_seed(jid);
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            acc.chats.insert(
                0,
                Chat {
                    id: new_chat_id,
                    wa_jid: Some(jid.to_owned()),
                    alt_jid: None,
                    name,
                    nickname: None,
                    initials,
                    phone,
                    subtitle: "WhatsApp".to_owned(),
                    about: None,
                    presence_text: None,
                    participant_count: None,
                    participants: Vec::new(),
                    participant_entries: Vec::new(),
                    avatar_path: None,
                    is_business: false,
                    is_group: false,
                    pinned: false,
                    muted: false,
                    muted_until_secs: None,
                    archived: false,
                    favorite: false,
                    favorite_order: 0,
                    notes: String::new(),
                    folders: Vec::new(),
                    pinned_message_id: None,
                    custom_wallpaper_path: None,
                    disappearing_secs: 0,
                    notify_sound: None,
                    read_receipt_mode: crate::model::ReadReceiptMode::Default,
                    unread_count: 0,
                    typing_text: None,
                    avatar_seed: seed,
                    last_timestamp_secs: now_secs,
                    last_time: time,
                    messages: Vec::new(),
                    draft: String::new(),
                },
            );
            self.dirty = true;
        }
        self.select_chat(new_chat_id);
    }

    pub fn request_chat_older_history(
        &mut self,
        account_id: u64,
        chat_id: u64,
        auto_continue: bool,
        force: bool,
    ) -> bool {
        if !self.link_status(account_id).is_connected() {
            return false;
        }
        let Some(live) = &self.live else {
            return false;
        };
        let req = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .and_then(|acc| acc.chats.iter().find(|c| c.id == chat_id))
            .and_then(|chat| {
                let chat_jid = chat.wa_jid.clone()?;
                let anchor = chat
                    .messages
                    .iter()
                    .find(|m| m.wa_id.as_deref().is_some_and(|id| !id.is_empty()))?;
                let anchor_id = anchor.wa_id.clone()?;
                let ts_ms = anchor.timestamp_secs.max(1).saturating_mul(1000);
                Some((chat_jid, anchor_id, anchor.outgoing, ts_ms, chat.messages.len()))
            });
        let Some((chat_jid, anchor_msg_id, anchor_from_me, anchor_timestamp_ms, msg_count)) = req
        else {
            return false;
        };
        let now = Instant::now();
        {
            let entry = self
                .history_fetch_meta
                .entry((account_id, chat_jid.clone()))
                .or_default();
            if !can_start_history_fetch(entry, force, now) {
                return false;
            }
            entry.inflight_since = Some(now);
            entry.last_attempt_at = Some(now);
            entry.prev_msg_count = msg_count;
            entry.auto_continue = entry.auto_continue || auto_continue;
            if force {
                entry.exhausted = false;
            }
        }
        live.send(LiveCommand::FetchHistory {
            account_id,
            chat_jid,
            anchor_msg_id,
            anchor_from_me,
            anchor_timestamp_ms,
            count: 100,
        });
        true
    }

    pub fn queue_all_chats_history_sync(&mut self, account_id: u64) {
        if !self.link_status(account_id).is_connected() {
            return;
        }
        let chat_ids: Vec<u64> = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|acc| {
                let mut list: Vec<u64> = Vec::new();
                if let Some(active_cid) = acc.active_chat_id {
                    if acc.chats.iter().any(|c| {
                        c.id == active_cid
                            && c.wa_jid.is_some()
                            && c.messages
                                .iter()
                                .any(|m| m.wa_id.as_deref().is_some_and(|w| !w.is_empty()))
                    }) {
                        list.push(active_cid);
                    }
                }
                for c in &acc.chats {
                    if !list.contains(&c.id)
                        && c.wa_jid.is_some()
                        && c.messages
                            .iter()
                            .any(|m| m.wa_id.as_deref().is_some_and(|w| !w.is_empty()))
                    {
                        list.push(c.id);
                    }
                }
                list
            })
            .unwrap_or_default();
        for cid in chat_ids {
            if !self.full_history_queue.contains(&(account_id, cid)) {
                self.full_history_queue.push_back((account_id, cid));
            }
        }
        self.pump_full_history_sync();
    }

    pub fn start_full_phone_sync(&mut self, account_id: u64, show_toast: bool) {
        if !self.link_status(account_id).is_connected() {
            if show_toast {
                self.push_toast(
                    "Not Connected",
                    "Link and connect WhatsApp first to sync your phone contacts and history.",
                    "Sync",
                );
            }
            return;
        }
        self.request_contacts_sync(account_id, false);
        for ((aid, _), st) in &mut self.history_fetch_meta {
            if *aid == account_id {
                st.exhausted = false;
                st.last_attempt_at = None;
                st.pages_loaded = 0;
            }
        }
        self.queue_all_chats_history_sync(account_id);
        if show_toast {
            self.push_toast(
                "Syncing Phone Contacts & History",
                "Loading your full contact list and older message history from your phone…",
                "Sync",
            );
        }
    }

    pub fn pump_full_history_sync(&mut self) {
        let now = Instant::now();
        for st in self.history_fetch_meta.values_mut() {
            if let Some(started) = st.inflight_since {
                if now.duration_since(started) >= Duration::from_secs(18) {
                    st.inflight_since = None;
                    st.auto_continue = false;
                    st.exhausted = true;
                }
            }
        }
        let mut active_inflight = self
            .history_fetch_meta
            .values()
            .filter(|s| s.inflight_since.is_some())
            .count();
        let max_concurrent = if cfg!(target_os = "android") { 1 } else { 2 };
        while active_inflight < max_concurrent {
            let Some((acc_id, cid)) = self.full_history_queue.pop_front() else {
                break;
            };
            if self.request_chat_older_history(acc_id, cid, true, false) {
                active_inflight += 1;
            }
        }
    }

    /// Toggles distraction-free Focus Mode (hides Rail + Chat List and restores them cleanly).
    pub fn toggle_focus_mode(&mut self) {
        if !self.focus_mode {
            self.focus_saved_layout = Some((
                self.settings.show_account_rail,
                self.settings.show_chat_sidebar,
            ));
            self.settings.show_account_rail = false;
            self.settings.show_chat_sidebar = false;
            self.focus_mode = true;
        } else {
            let (rail, sidebar) = self.focus_saved_layout.take().unwrap_or((true, true));
            self.settings.show_account_rail = rail;
            self.settings.show_chat_sidebar = sidebar;
            self.focus_mode = false;
        }
        self.dirty = true;
    }

    /// Switches between Beeper-style all-in-one Unified Chat and per-account sidebar mode.
    pub fn set_unified_chat(&mut self, enabled: bool) {
        self.settings.unified_chat = enabled;
        self.mobile_inbox_account = if enabled {
            None
        } else {
            Some(self.active_account_id)
        };
        self.dirty = true;
    }

    /// Switches `active_account_id` and `active_chat_id` to an active WhatsApp chat
    /// when the current selection is missing, disabled, a web app, logged out, or has no active chats.
    pub fn focus_unified_chat_if_needed(&mut self) -> bool {
        focus_unified_chat_in_accounts(
            &mut self.accounts,
            &mut self.active_account_id,
            &self.link_statuses,
        )
    }

    /// Activates the all-in-one Unified Inbox and focuses an active WhatsApp conversation
    /// when the currently selected profile is a web app or has no active chats.
    pub fn open_unified_inbox(&mut self) {
        self.set_unified_chat(true);
        self.view = MainView::Chats;
        self.settings.show_chat_sidebar = true;
        let _ = self.focus_unified_chat_if_needed();
        self.dirty = true;
    }

    /// Opens or creates a pinned Saved Messages (Note to Self) conversation on WhatsApp.
    pub fn open_or_create_saved_messages(&mut self) {
        let target_acc_id = self
            .active_account()
            .filter(|a| !a.provider.is_web_app())
            .map(|a| a.id)
            .or_else(|| {
                self.accounts
                    .iter()
                    .find(|a| a.enabled && !a.provider.is_web_app())
                    .map(|a| a.id)
            })
            .or_else(|| {
                self.accounts
                    .iter()
                    .find(|a| !a.provider.is_web_app())
                    .map(|a| a.id)
            });
        let Some(account_id) = target_acc_id else {
            self.push_toast(
                "No WhatsApp Account",
                "Add a WhatsApp account first to use Saved Messages.",
                "Notes",
            );
            return;
        };
        let own_digits = self.account_own_digits(account_id);
        let own_jid = (!own_digits.is_empty()).then(|| format!("{own_digits}@s.whatsapp.net"));
        let new_chat_id = self.alloc_id();
        let chosen_chat_id =
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                if let Some(existing) = acc.chats.iter().find(|c| {
                    c.name.eq_ignore_ascii_case("Saved Messages")
                        || own_jid
                            .as_deref()
                            .is_some_and(|j| c.wa_jid.as_deref() == Some(j))
                }) {
                    existing.id
                } else {
                    let now_secs = chrono::Utc::now().timestamp();
                    acc.chats.insert(
                        0,
                        Chat {
                            id: new_chat_id,
                            wa_jid: own_jid,
                            alt_jid: None,
                            name: "Saved Messages".to_owned(),
                            nickname: None,
                            initials: "SM".to_owned(),
                            phone: if own_digits.is_empty() {
                                "Note to Self".to_owned()
                            } else {
                                format!("+{own_digits}")
                            },
                            subtitle: "Private notes, links & snippets".to_owned(),
                            about: Some("Personal scratchpad & saved notes".to_owned()),
                            presence_text: None,
                            participant_count: None,
                            participants: Vec::new(),
                            participant_entries: Vec::new(),
                            avatar_path: None,
                            is_business: false,
                            is_group: false,
                            pinned: true,
                            muted: true,
                            muted_until_secs: None,
                            archived: false,
                            favorite: true,
                            favorite_order: 1,
                            notes: String::new(),
                            folders: Vec::new(),
                            pinned_message_id: None,
                            custom_wallpaper_path: None,
                            disappearing_secs: 0,
                            notify_sound: Some(NotificationTone::Silent),
                            read_receipt_mode: crate::model::ReadReceiptMode::Default,
                            unread_count: 0,
                            typing_text: None,
                            avatar_seed: (new_chat_id % 7) as u32,
                            last_timestamp_secs: now_secs,
                            last_time: now_hhmm(),
                            messages: Vec::new(),
                            draft: String::new(),
                        },
                    );
                    new_chat_id
                }
            } else {
                return;
            };
        self.active_account_id = account_id;
        self.view = MainView::Chats;
        self.mobile_tab = MobileTab::Inbox;
        self.select_chat(chosen_chat_id);
        self.dirty = true;
    }

    /// Marks every unread chat on the active account as read.
    pub fn mark_all_chats_read_active_account(&mut self) {
        let mut count = 0usize;
        if let Some(acc) = self.active_account_mut() {
            for c in &mut acc.chats {
                if c.unread_count > 0 {
                    c.unread_count = 0;
                    count += 1;
                }
            }
        }
        if count > 0 {
            self.dirty = true;
            self.push_toast(
                "All Caught Up",
                format!("Marked {count} chat(s) as read."),
                "Inbox",
            );
        }
    }

    /// Marks every unread chat across all enabled accounts as read.
    pub fn mark_all_chats_read_all_accounts(&mut self) {
        let mut count = 0usize;
        for acc in &mut self.accounts {
            if !acc.enabled {
                continue;
            }
            for c in &mut acc.chats {
                if c.unread_count > 0 {
                    c.unread_count = 0;
                    count += 1;
                }
            }
        }
        if count > 0 {
            self.dirty = true;
            self.push_toast(
                "All Caught Up",
                format!("Marked {count} chat(s) across all accounts as read."),
                "Inbox",
            );
        }
    }

    /// Loads the latest outgoing plain-text message in `chat_id` into the composer for quick editing.
    pub fn start_edit_last_sent_message(&mut self, chat_id: u64) -> bool {
        let found = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
            .and_then(|c| {
                let m = c.messages.iter().rev().find(|m| {
                    m.outgoing
                        && !m.body.trim().is_empty()
                        && m.attachment.is_none()
                        && m.voice_note.is_none()
                        && m.poll.is_none()
                        && m.media_path.is_none()
                })?;
                c.draft = m.body.clone();
                Some((m.id, c.draft.clone()))
            });
        if let Some((msg_id, draft)) = found {
            self.editing_message_id = Some(msg_id);
            self.replying_to = None;
            self.native_composer_focus_gen = self.native_composer_focus_gen.wrapping_add(1);
            crate::android_bridge::sync_ime_text(&draft, draft.encode_utf16().count());
            true
        } else {
            false
        }
    }

    /// Sets or clears a local custom nickname for `chat_id`.
    pub fn set_chat_nickname(&mut self, chat_id: u64, nick: Option<String>) {
        if let Some(c) = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            let cleaned = nick.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            c.nickname = cleaned;
            self.dirty = true;
        }
    }

    pub fn record_recent_emoji(&mut self, emoji: &str) {
        if emoji.is_empty() {
            return;
        }
        self.settings.recent_emojis.retain(|e| e != emoji);
        self.settings.recent_emojis.insert(0, emoji.to_owned());
        self.settings.recent_emojis.truncate(24);
        self.dirty = true;
    }

    pub fn open_mobile_chat(&mut self, account_id: u64, chat_id: u64) {
        self.active_account_id = account_id;
        self.view = MainView::Chats;
        self.mobile_tab = MobileTab::Inbox;
        self.contact_info_open = false;
        self.select_chat(chat_id);
        self.mobile_show_conversation = true;
        self.chat_anim_start = self.last_time_sec;
    }

    pub fn start_one_tap_update(&mut self, url: String, asset_name: String) {
        if self.update_download_rx.is_some() {
            return;
        }
        let raw_leaf = asset_name.rsplit(['/', '\\']).next().unwrap_or("");
        let clean: String = raw_leaf
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .collect();
        let safe_name =
            if clean.is_empty() || clean == "." || clean == ".." || clean.starts_with('.') {
                "onyxhub-update".to_owned()
            } else {
                clean
            };
        let dest_dir = if let Some(android_dir) = crate::android_bridge::android_updates_dir() {
            android_dir
        } else if cfg!(target_os = "android") {
            self.update_download_state =
                UpdateDownloadState::Error("Update cache directory is unavailable.".to_owned());
            return;
        } else {
            let raw = self.settings.download_folder.trim();
            if raw.is_empty() {
                crate::model::app_data_dir().join("updates")
            } else if raw == "~" {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(PathBuf::from)
                    .unwrap_or_else(|| crate::model::app_data_dir().join("updates"))
            } else if let Some(rest) = raw.strip_prefix("~/") {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|h| PathBuf::from(h).join(rest))
                    .unwrap_or_else(|| PathBuf::from(raw))
            } else {
                PathBuf::from(raw)
            }
        };
        let dest = dest_dir.join(&safe_name);
        self.update_download_state = UpdateDownloadState::Downloading(safe_name);
        self.update_download_rx = Some(download_release_asset_async(url, dest));
    }

    pub fn clear_pending_incoming_share(&mut self) {
        if let Some(share) = self.pending_incoming_share.take() {
            if let Some(p) = share.file_path {
                let pb = PathBuf::from(&p);
                if pb.components().any(|c| c.as_os_str() == "shared_inbox") {
                    let _ = std::fs::remove_file(pb);
                }
            }
        }
        self.share_picker_query.clear();
    }

    pub fn apply_incoming_share_to_chat(&mut self, account_id: u64, chat_id: u64) {
        let Some(share) = self.pending_incoming_share.take() else {
            return;
        };
        self.share_picker_query.clear();
        self.open_mobile_chat(account_id, chat_id);
        if !share.text.trim().is_empty() {
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                if let Some(c) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                    if c.draft.trim().is_empty() {
                        c.draft = share.text.clone();
                    } else {
                        c.draft.push(' ');
                        c.draft.push_str(&share.text);
                    }
                    let cursor = c.draft.encode_utf16().count();
                    crate::android_bridge::sync_ime_text(&c.draft, cursor);
                    self.dirty = true;
                }
            }
        }
        if let Some(path) = share.file_path {
            self.attach_file_from_path(PathBuf::from(path));
        }
    }

    pub fn send_draft(&mut self) {
        let msg_id = self.alloc_id();
        let reply = self.replying_to.take();
        let editing_id = self.editing_message_id.take();
        let time = now_hhmm();
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let has_live_mgr = self.live.is_some();
        let my_digits = self.account_own_digits(account_id);
        let base_status = if is_live && has_live_mgr {
            DeliveryStatus::Pending
        } else {
            DeliveryStatus::Sent
        };

        let mut live_send_target: Option<(String, String, Option<QuotedReply>)> = None;
        let mut live_edit_target: Option<(String, String, String)> = None;
        let mut offline_live_warning = false;

        {
            let Some(acc) = self.active_account_mut() else {
                return;
            };
            let Some(chat_id) = acc.active_chat_id else {
                return;
            };
            let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) else {
                return;
            };

            let text = chat.draft.trim().to_owned();
            if text.is_empty() {
                return;
            }
            if has_live_mgr && chat.wa_jid.is_some() && !is_live {
                // Do not silently drop messages or fake a sent checkmark while WhatsApp is offline.
                offline_live_warning = true;
            } else {
                chat.draft.clear();
                crate::android_bridge::sync_ime_text("", 0);
            }
            if offline_live_warning {
                // Keep the user's draft intact so they can tap Send again once reconnected.
            } else if let Some(edit_id) = editing_id {
                if let Some(existing) = chat.messages.iter_mut().find(|m| m.id == edit_id) {
                    existing.body = text.clone();
                    existing.edited = true;
                    if is_live {
                        if let (Some(cjid), Some(wid)) =
                            (chat.wa_jid.clone(), existing.wa_id.clone())
                        {
                            live_edit_target = Some((cjid, wid, text));
                        }
                    }
                    self.dirty = true;
                }
            } else {
                let mut reply_for_live = reply.clone();
                if let Some(ref mut qr) = reply_for_live {
                    if qr.participant.as_deref().is_none_or(str::is_empty) {
                        if chat.is_group {
                            qr.participant = (!my_digits.is_empty())
                                .then(|| format!("{my_digits}@s.whatsapp.net"));
                        } else {
                            qr.participant = None;
                        }
                    }
                }
                if is_live {
                    if let Some(jid) = chat.wa_jid.clone() {
                        live_send_target = Some((jid, text.clone(), reply_for_live));
                    }
                }

                let now_secs = chrono::Utc::now().timestamp();
                let send_status = if chat.wa_jid.is_some() {
                    base_status
                } else {
                    DeliveryStatus::Sent
                };
                chat.messages.push(Message {
                    id: msg_id,
                    wa_id: None,
                    sender: "You".to_owned(),
                    sender_jid: None,
                    outgoing: true,
                    timestamp_secs: now_secs,
                    timestamp: time.clone(),
                    date_header: None,
                    body: text,
                    status: send_status,
                    edited: false,
                    starred: false,
                    reply_to: reply,
                    attachment: None,
                    voice_note: None,
                    media_caption: None,
                    media_path: None,
                    media_spec: None,
                    location: None,
                    contact_card: None,
                    poll: None,
                    voice_transcript: None,
                    translated_body: None,
                    delivered_by: Vec::new(),
                    read_by: Vec::new(),
                    played_by: Vec::new(),
                    delivered_at: HashMap::new(),
                    read_at: HashMap::new(),
                    played_at: HashMap::new(),
                    direct_delivered_at: None,
                    direct_read_at: None,
                    direct_played_at: None,
                    reactions: vec![],
                });
                chat.last_timestamp_secs = now_secs;
                chat.last_time = time;
                update_trailing_date_header(&mut chat.messages);

                // Bubble active chat to top after sending
                if let Some(pos) = acc.chats.iter().position(|c| c.id == chat_id) {
                    if pos > 0 {
                        let moved = acc.chats.remove(pos);
                        acc.chats.insert(0, moved);
                    }
                }
            }
        }
        if offline_live_warning {
            self.push_toast(
                "WhatsApp Reconnecting",
                "Wait for WhatsApp to reconnect before sending — your draft was kept.",
                "Offline",
            );
            return;
        }
        self.composer_long_press = None;
        self.composer_action_bar_open = false;
        self.native_composer_height_px = 0;

        if let Some((chat_jid, wa_id, new_text)) = live_edit_target {
            if let Some(live) = &self.live {
                live.send(LiveCommand::EditMessage {
                    account_id,
                    chat_jid,
                    wa_id,
                    new_text,
                });
            }
            return;
        }

        if let Some((jid, text, reply_to)) = live_send_target {
            if let Some(live) = &self.live {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text,
                    reply_to,
                });
            }
        }
        if editing_id.is_none() {
            self.play_outgoing_send_sound();
        }
        self.open_chat_unread_divider = None;
        self.dirty = true;
    }

    pub fn apply_incoming_reaction(
        &mut self,
        account_id: u64,
        chat_jid: &str,
        alt_jid: Option<&str>,
        target_wa_id: &str,
        emoji: &str,
    ) {
        // Deduplicate echoes of reactions we just sent from this Obsidian Chat window
        // so clicking 👍 never double-counts to "👍 2" when WhatsApp echoes it back.
        let trimmed = emoji.trim();
        let now = Instant::now();
        self.recent_self_reactions
            .retain(|(_, _, ts)| now.duration_since(*ts) < Duration::from_secs(15));
        if let Some(pos) = self
            .recent_self_reactions
            .iter()
            .position(|(wid, em, _)| wid == target_wa_id && em == trimmed)
        {
            self.recent_self_reactions.remove(pos);
            return;
        }

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            let preferred_idx = acc
                .chats
                .iter()
                .position(|c| chat_matches_jid(c, chat_jid, alt_jid, &acc.lid_pn_map));
            let found_pos = preferred_idx
                .and_then(|ci| {
                    acc.chats[ci]
                        .messages
                        .iter()
                        .position(|m| m.wa_id.as_deref() == Some(target_wa_id))
                        .map(|mi| (ci, mi))
                })
                .or_else(|| {
                    acc.chats.iter().enumerate().find_map(|(ci, c)| {
                        c.messages
                            .iter()
                            .position(|m| m.wa_id.as_deref() == Some(target_wa_id))
                            .map(|mi| (ci, mi))
                    })
                });
            if let Some((ci, mi)) = found_pos {
                let m = &mut acc.chats[ci].messages[mi];
                if trimmed.is_empty() {
                    m.reactions.pop();
                } else if let Some(existing) = m
                    .reactions
                    .iter_mut()
                    .find(|r| r.split_whitespace().next() == Some(trimmed))
                {
                    let count: u32 = existing
                        .split_whitespace()
                        .nth(1)
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(1);
                    *existing = format!("{trimmed} {}", count + 1);
                } else {
                    m.reactions.push(trimmed.to_owned());
                }
                self.dirty = true;
            }
        }
    }

    fn write_chat_export_file(&mut self, chat_name: &str, ext: &str, content: String) {
        let safe_name: String = chat_name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(40)
            .collect();
        let safe_name = safe_name.trim_matches('_');
        let fname = format!(
            "{}_export.{ext}",
            if safe_name.is_empty() {
                "chat"
            } else {
                safe_name
            }
        );
        let dir = crate::model::resolve_download_dir(&self.settings.download_folder);
        let _ = std::fs::create_dir_all(&dir);
        let dest = dir.join(&fname);
        match std::fs::write(&dest, content.as_bytes()) {
            Ok(()) => {
                self.record_download_at(&fname, content.len() as u64, &dest.to_string_lossy());
                self.push_toast(
                    "Chat Exported",
                    format!("Saved {fname} to Downloads"),
                    "Export",
                );
            }
            Err(err) => {
                self.push_toast(
                    "Export Failed",
                    format!("Could not write {fname}: {err}"),
                    "Export",
                );
            }
        }
    }

    /// Exports a clean timestamped plain-text transcript of the chat into Downloads.
    pub fn export_chat_transcript(&mut self, chat_id: u64) {
        let Some((chat_name, lines)) = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .map(|c| {
                let mut out = Vec::with_capacity(c.messages.len() + 4);
                out.push(format!("OnyxHub Export — {}", c.display_name()));
                out.push(format!("Messages exported: {}", c.messages.len()));
                out.push(String::new());
                for m in &c.messages {
                    let ts_label = if m.timestamp_secs > 0 {
                        chrono::Local
                            .timestamp_opt(m.timestamp_secs, 0)
                            .single()
                            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_else(|| m.timestamp.clone())
                    } else {
                        m.timestamp.clone()
                    };
                    let sender = if m.outgoing { "You" } else { m.sender.as_str() };
                    let content = if !m.body.trim().is_empty() {
                        m.body.clone()
                    } else if let Some(cap) = &m.media_caption {
                        format!("[{cap}]")
                    } else if let Some(att) = &m.attachment {
                        format!("[File: {}]", att.filename)
                    } else if let Some(vn) = &m.voice_note {
                        format!(
                            "[Voice message {}:{:02}]",
                            vn.duration_secs / 60,
                            vn.duration_secs % 60
                        )
                    } else {
                        "[Media]".to_owned()
                    };
                    out.push(format!("[{ts_label}] {sender}: {content}"));
                }
                (c.display_name().to_owned(), out)
            })
        else {
            return;
        };

        let content = format!("{}\n", lines.join("\n"));
        self.write_chat_export_file(&chat_name, "txt", content);
    }

    /// Exports the conversation as a formatted Markdown (`.md`) transcript into Downloads.
    pub fn export_chat_markdown(&mut self, chat_id: u64) {
        let Some((chat_name, content)) = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .map(|c| {
                (
                    c.display_name().to_owned(),
                    crate::search::format_chat_markdown(c),
                )
            })
        else {
            return;
        };
        self.write_chat_export_file(&chat_name, "md", content);
    }

    /// Exports the conversation as structured JSON (`.json`) into Downloads.
    pub fn export_chat_json(&mut self, chat_id: u64) {
        let Some(res) = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .map(|c| {
                (
                    c.display_name().to_owned(),
                    crate::search::format_chat_json(c),
                )
            })
        else {
            return;
        };
        match res.1 {
            Ok(json) => self.write_chat_export_file(&res.0, "json", json),
            Err(err) => self.push_toast(
                "Export Failed",
                format!("Could not serialize chat: {err}"),
                "Export",
            ),
        }
    }

    /// Forwards a message (text or local media file) from `self.forward_target` to `target_chat_id`.
    pub fn forward_message_to_chat(&mut self, target_chat_id: u64) {
        let Some((src_chat_id, src_msg_id)) = self.forward_target.take() else {
            return;
        };
        self.forward_query.clear();

        let src_data = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == src_chat_id))
            .and_then(|c| c.messages.iter().find(|m| m.id == src_msg_id))
            .map(|m| {
                (
                    m.body.clone(),
                    m.media_path.clone(),
                    m.media_caption.clone(),
                )
            });
        let Some((body, media_path, media_caption)) = src_data else {
            return;
        };

        // If the source message has a local full media file on disk, forward that file;
        // otherwise forward its text body.
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let target_info = self
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == target_chat_id))
            .map(|c| (c.name.clone(), c.wa_jid.clone()));
        let Some((target_name, target_jid)) = target_info else {
            return;
        };

        let send_status = if is_live && target_jid.is_some() && self.live.is_some() {
            DeliveryStatus::Pending
        } else {
            DeliveryStatus::Sent
        };

        if let Some(p) = media_path.as_deref().filter(|p| {
            !p.is_empty() && !p.contains("_thumb_") && std::path::Path::new(p).is_file()
        }) {
            if let Ok(bytes) = std::fs::read(p) {
                let path_obj = std::path::Path::new(p);
                let fname = path_obj
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("forwarded_media")
                    .to_owned();
                let (mimetype, is_image) = classify_file(path_obj);
                let msg_id = self.alloc_id();
                let now_secs = chrono::Utc::now().timestamp();
                let time = now_hhmm();
                let caption_opt = (!body.trim().is_empty()).then_some(body.clone());
                if let Some(acc) = self.active_account_mut() {
                    if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == target_chat_id) {
                        chat.messages.push(Message {
                            id: msg_id,
                            wa_id: None,
                            sender: "You".to_owned(),
                            sender_jid: None,
                            outgoing: true,
                            timestamp_secs: now_secs,
                            timestamp: time.clone(),
                            date_header: None,
                            body,
                            status: send_status,
                            edited: false,
                            starred: false,
                            reply_to: None,
                            attachment: (!is_image).then(|| DocAttachment {
                                filename: fname.clone(),
                                meta: format!("{} KB", (bytes.len() / 1024).max(1)),
                                size_bytes: bytes.len() as u64,
                            }),
                            voice_note: None,
                            media_caption: is_image
                                .then(|| media_caption.unwrap_or_else(|| "Photo".to_owned())),
                            media_path: Some(p.to_owned()),
                            media_spec: None,
                            location: None,
                            contact_card: None,
                            poll: None,
                            voice_transcript: None,
                            translated_body: None,
                            delivered_by: Vec::new(),
                            read_by: Vec::new(),
                            played_by: Vec::new(),
                            delivered_at: HashMap::new(),
                            read_at: HashMap::new(),
                            played_at: HashMap::new(),
                            direct_delivered_at: None,
                            direct_read_at: None,
                            direct_played_at: None,
                            reactions: vec![],
                        });
                        chat.last_timestamp_secs = now_secs;
                        chat.last_time = time;
                        update_trailing_date_header(&mut chat.messages);
                    }
                    acc.chats.sort_by(|a, b| {
                        b.pinned
                            .cmp(&a.pinned)
                            .then_with(|| b.last_timestamp_secs.cmp(&a.last_timestamp_secs))
                    });
                }
                if is_live {
                    if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                        live.send(LiveCommand::SendMedia {
                            account_id,
                            local_msg_id: msg_id,
                            jid,
                            bytes,
                            filename: fname,
                            mimetype,
                            caption: caption_opt,
                            is_image,
                            gif_playback: false,
                            thumb_bytes: None,
                            reply_to: None,
                        });
                    }
                }
                self.push_toast(
                    "Message Forwarded",
                    format!("Forwarded to {target_name}"),
                    "WhatsApp",
                );
                self.play_outgoing_send_sound();
                self.dirty = true;
                return;
            }
        }

        let forward_text = if !body.trim().is_empty() {
            body
        } else if let Some(cap) = media_caption {
            cap
        } else {
            return;
        };

        let msg_id = self.alloc_id();
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        if let Some(acc) = self.active_account_mut() {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == target_chat_id) {
                chat.messages.push(Message {
                    id: msg_id,
                    wa_id: None,
                    sender: "You".to_owned(),
                    sender_jid: None,
                    outgoing: true,
                    timestamp_secs: now_secs,
                    timestamp: time.clone(),
                    date_header: None,
                    body: forward_text.clone(),
                    status: send_status,
                    edited: false,
                    starred: false,
                    reply_to: None,
                    attachment: None,
                    voice_note: None,
                    media_caption: None,
                    media_path: None,
                    media_spec: None,
                    location: None,
                    contact_card: None,
                    poll: None,
                    voice_transcript: None,
                    translated_body: None,
                    delivered_by: Vec::new(),
                    read_by: Vec::new(),
                    played_by: Vec::new(),
                    delivered_at: HashMap::new(),
                    read_at: HashMap::new(),
                    played_at: HashMap::new(),
                    direct_delivered_at: None,
                    direct_read_at: None,
                    direct_played_at: None,
                    reactions: vec![],
                });
                chat.last_timestamp_secs = now_secs;
                chat.last_time = time;
                update_trailing_date_header(&mut chat.messages);
            }
            acc.chats.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.last_timestamp_secs.cmp(&a.last_timestamp_secs))
            });
        }
        if is_live {
            if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text: forward_text,
                    reply_to: None,
                });
            }
        }
        self.push_toast(
            "Message Forwarded",
            format!("Forwarded to {target_name}"),
            "WhatsApp",
        );
        self.play_outgoing_send_sound();
        self.dirty = true;
    }

    pub fn delete_message(&mut self, chat_id: u64, msg_id: u64, for_everyone: bool) {
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let mut live_req: Option<(String, String, bool, Option<String>, i64)> = None;

        if let Some(chat) = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            if let Some(pos) = chat.messages.iter().position(|m| m.id == msg_id) {
                let m = &chat.messages[pos];
                if is_live {
                    if let (Some(cjid), Some(wid)) = (chat.wa_jid.clone(), m.wa_id.clone()) {
                        live_req = Some((
                            cjid,
                            wid,
                            m.outgoing,
                            m.sender_jid.clone(),
                            m.timestamp_secs,
                        ));
                    }
                }
                if for_everyone && m.outgoing {
                    let m = &mut chat.messages[pos];
                    m.body = "You deleted this message".to_owned();
                    m.attachment = None;
                    m.voice_note = None;
                    m.media_caption = None;
                    m.media_path = None;
                    m.media_spec = None;
                    m.location = None;
                    m.contact_card = None;
                    m.poll = None;
                    m.voice_transcript = None;
                    m.translated_body = None;
                    m.reactions.clear();
                } else {
                    chat.messages.remove(pos);
                    rebuild_date_headers(&mut chat.messages);
                    if chat.pinned_message_id == Some(msg_id) {
                        chat.pinned_message_id = None;
                    }
                    if let Some(last_m) = chat.messages.last() {
                        chat.last_timestamp_secs = last_m.timestamp_secs;
                        chat.last_time = last_m.timestamp.clone();
                    } else {
                        chat.last_timestamp_secs = 0;
                        chat.last_time.clear();
                    }
                }
                if self.playing_voice_id == Some(msg_id) {
                    self.playing_voice_id = None;
                    self.audio_player.stop();
                    self.voice_progress = 0.0;
                }
                self.dirty = true;
            }
        }

        if let Some((chat_jid, wa_id, from_me, sender_jid, timestamp_secs)) = live_req {
            if let Some(live) = &self.live {
                live.send(LiveCommand::RevokeMessage {
                    account_id,
                    chat_jid,
                    wa_id,
                    from_me,
                    sender_jid,
                    for_everyone,
                    timestamp_secs,
                });
            }
        }
    }

    pub fn react_to_message(&mut self, chat_id: u64, msg_id: u64, emoji: &str) {
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let mut live_req: Option<(String, String, bool, Option<String>, String)> = None;

        if let Some(chat) = self
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
        {
            let chat_jid = chat.wa_jid.clone();
            if let Some(m) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                let emoji_key = emoji.split_whitespace().next().unwrap_or(emoji).trim();
                let removed = if let Some(pos) = m
                    .reactions
                    .iter()
                    .position(|r| r.split_whitespace().next() == Some(emoji_key))
                {
                    let count: u32 = m.reactions[pos]
                        .split_whitespace()
                        .nth(1)
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(1);
                    if count > 2 {
                        m.reactions[pos] = format!("{emoji_key} {}", count - 1);
                    } else if count == 2 {
                        m.reactions[pos] = emoji_key.to_owned();
                    } else {
                        m.reactions.remove(pos);
                    }
                    true
                } else {
                    m.reactions.push(emoji_key.to_owned());
                    false
                };
                if is_live {
                    if let (Some(cjid), Some(wid)) = (chat_jid, m.wa_id.clone()) {
                        let send_emoji = if removed {
                            String::new()
                        } else {
                            emoji_key.to_owned()
                        };
                        live_req = Some((cjid, wid, m.outgoing, m.sender_jid.clone(), send_emoji));
                    }
                }
                self.dirty = true;
            }
        }

        if let Some((chat_jid, wa_id, from_me, sender_jid, send_emoji)) = live_req {
            self.recent_self_reactions
                .push((wa_id.clone(), send_emoji.clone(), Instant::now()));
            if let Some(live) = &self.live {
                live.send(LiveCommand::SendReaction {
                    account_id,
                    chat_jid,
                    wa_id,
                    from_me,
                    sender_jid,
                    emoji: send_emoji,
                });
            }
        }
    }

    pub fn record_download(&mut self, filename: &str, size_bytes: u64) {
        let saved_path = format!(
            "{}/{}",
            self.settings.download_folder.trim_end_matches('/'),
            filename
        );
        self.record_download_at(filename, size_bytes, &saved_path);
    }

    pub fn record_download_at(&mut self, filename: &str, size_bytes: u64, saved_path: &str) {
        let dl_id = self.alloc_id();
        let account_name = self
            .active_account()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Personal".to_owned());
        let size_label = if size_bytes >= 1_048_576 {
            format!("{:.1} MB", size_bytes as f64 / 1_048_576.0)
        } else {
            format!("{:.1} KB", size_bytes as f64 / 1024.0)
        };
        self.downloads.insert(
            0,
            DownloadItem {
                id: dl_id,
                filename: filename.to_owned(),
                size_label: size_label.clone(),
                account_name: account_name.clone(),
                saved_path: saved_path.to_owned(),
                timestamp: now_hhmm(),
                completed: true,
            },
        );
        self.log(
            "INFO",
            format!("Downloaded {filename} ({size_label}) to {saved_path}."),
        );
        self.push_toast(
            "Download Complete",
            format!("{filename} saved to {saved_path}"),
            account_name,
        );
        self.dirty = true;
    }

    pub fn open_chat_by_phone(&mut self, country: &str, raw_number: &str, initial_msg: &str) {
        let clean: String = raw_number
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == ' ')
            .collect::<String>()
            .trim()
            .to_owned();
        if clean.is_empty() {
            return;
        }
        let full_phone = format!("{} {}", country.trim(), clean).trim().to_owned();
        let digits_only: String = full_phone.chars().filter(|c| c.is_ascii_digit()).collect();
        let wa_jid = (!digits_only.is_empty()).then(|| format!("{digits_only}@s.whatsapp.net"));

        let chat_id = self.alloc_id();
        let msg_id = self.alloc_id();
        let time = now_hhmm();
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let account_name = self
            .active_account()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Personal".to_owned());

        let now_secs = chrono::Utc::now().timestamp();
        if let Some(acc) = self.active_account_mut() {
            if let Some(existing) = acc
                .chats
                .iter_mut()
                .find(|c| c.phone == full_phone || (wa_jid.is_some() && c.wa_jid == wa_jid))
            {
                if !initial_msg.trim().is_empty() {
                    existing.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: initial_msg.trim().to_owned(),
                        status: DeliveryStatus::Sent,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        media_caption: None,
                        media_path: None,
                        media_spec: None,
                        location: None,
                        contact_card: None,
                        poll: None,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                    existing.last_timestamp_secs = now_secs;
                    existing.last_time = time;
                }
                acc.active_chat_id = Some(existing.id);
            } else {
                let mut messages = Vec::new();
                if !initial_msg.trim().is_empty() {
                    messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: Some("Today".to_owned()),
                        body: initial_msg.trim().to_owned(),
                        status: DeliveryStatus::Sent,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        media_caption: None,
                        media_path: None,
                        media_spec: None,
                        location: None,
                        contact_card: None,
                        poll: None,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                }
                let digits_tail: String = clean
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .rev()
                    .take(2)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                let initials = if digits_tail.is_empty() {
                    "#".to_owned()
                } else {
                    digits_tail
                };
                acc.chats.insert(
                    0,
                    Chat {
                        id: chat_id,
                        wa_jid: wa_jid.clone(),
                        alt_jid: None,
                        name: full_phone.clone(),
                        nickname: None,
                        initials,
                        phone: full_phone.clone(),
                        subtitle: "Direct number chat".to_owned(),
                        about: None,
                        presence_text: None,
                        participant_count: None,
                        participants: Vec::new(),
                        participant_entries: Vec::new(),
                        avatar_path: None,
                        is_business: false,
                        is_group: false,
                        pinned: false,
                        muted: false,
                        muted_until_secs: None,
                        archived: false,
                        favorite: false,
                        favorite_order: 0,
                        notes: String::new(),
                        folders: Vec::new(),
                        pinned_message_id: None,
                        custom_wallpaper_path: None,
                        disappearing_secs: 0,
                        notify_sound: None,
                        read_receipt_mode: crate::model::ReadReceiptMode::Default,
                        unread_count: 0,
                        typing_text: None,
                        avatar_seed: (chat_id % 7) as u32,
                        last_timestamp_secs: now_secs,
                        last_time: time,
                        messages,
                        draft: String::new(),
                    },
                );
                acc.active_chat_id = Some(chat_id);
            }
        }

        if is_live && !initial_msg.trim().is_empty() {
            if let (Some(jid), Some(live)) = (wa_jid, &self.live) {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text: initial_msg.trim().to_owned(),
                    reply_to: None,
                });
            }
        }

        self.view = MainView::Chats;
        self.log(
            "INFO",
            format!("Opened direct conversation with {full_phone}."),
        );
        self.push_toast("Direct Chat Ready", full_phone, account_name);
        self.dirty = true;
    }

    pub fn open_new_account_modal(&mut self) {
        self.open_new_provider_modal(AccountProvider::WhatsApp);
    }

    pub fn open_new_teams_account_modal(&mut self) {
        self.open_new_provider_modal(AccountProvider::Teams);
    }

    pub fn open_new_provider_modal(&mut self, provider: AccountProvider) {
        self.account_form = AccountForm {
            open: true,
            editing_id: None,
            provider,
            name: String::new(),
            phone: String::new(),
            teams_url: if provider.is_web_app() {
                provider.default_url().to_owned()
            } else {
                default_teams_url()
            },
            color_idx: swatch_index_for_provider(provider),
            enabled: true,
            muted: false,
        };
    }

    pub fn open_edit_account_modal(&mut self, id: u64) {
        if let Some(acc) = self.accounts.iter().find(|a| a.id == id) {
            let color_idx = ACCOUNT_SWATCHES
                .iter()
                .position(|c| *c == acc.color_rgb)
                .unwrap_or_else(|| swatch_index_for_provider(acc.provider));
            self.account_form = AccountForm {
                open: true,
                editing_id: Some(id),
                provider: acc.provider,
                name: acc.name.clone(),
                phone: acc.phone.clone(),
                teams_url: if acc.teams_url.trim().is_empty() {
                    acc.provider.default_url().to_owned()
                } else {
                    acc.teams_url.clone()
                },
                color_idx,
                enabled: acc.enabled,
                muted: acc.muted,
            };
        }
    }

    pub fn commit_account_form(&mut self) {
        let provider = self.account_form.provider;
        let raw_name = self.account_form.name.trim().to_owned();
        let name = if raw_name.is_empty() {
            provider.short_label().to_owned()
        } else {
            raw_name
        };
        let initials = make_initials(&name);
        let color_rgb = ACCOUNT_SWATCHES[self.account_form.color_idx % ACCOUNT_SWATCHES.len()];
        let teams_url = if provider.is_web_app() {
            let candidate = self.account_form.teams_url.trim();
            if candidate.is_empty() || candidate == "https://" {
                provider.default_url().to_owned()
            } else {
                normalize_teams_url(candidate)
            }
        } else {
            default_teams_url()
        };
        let phone = if self.account_form.phone.trim().is_empty() {
            provider.default_host().to_owned()
        } else {
            self.account_form.phone.trim().to_owned()
        };

        if let Some(edit_id) = self.account_form.editing_id {
            let mut url_changed_to: Option<String> = None;
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == edit_id) {
                if acc.provider.is_web_app() && acc.teams_url != teams_url {
                    url_changed_to = Some(teams_url.clone());
                }
                acc.name = name.clone();
                acc.initials = initials;
                acc.phone = phone;
                acc.teams_url = teams_url;
                acc.color_rgb = color_rgb;
                acc.enabled = self.account_form.enabled;
                acc.muted = self.account_form.muted;
            }
            if let Some(new_url) = url_changed_to {
                self.webview_url_inputs.insert(edit_id, new_url.clone());
                self.teams.navigate(edit_id, &new_url);
            }
            self.log("INFO", format!("Updated profile '{name}'."));
        } else {
            let new_id = self.alloc_id();
            let acc = Account {
                id: new_id,
                provider,
                name: name.clone(),
                initials,
                phone,
                teams_url,
                teams_auto_launch: false,
                color_rgb,
                enabled: self.account_form.enabled,
                muted: self.account_form.muted,
                notify_sound: NotificationTone::Default,
                live_synced: false,
                contact_names: HashMap::new(),
                lid_pn_map: HashMap::new(),
                saved_stickers: Vec::new(),
                status_updates: Vec::new(),
                chats: Vec::new(),
                active_chat_id: None,
            };
            self.accounts.push(acc);
            if self.account_form.enabled {
                self.active_account_id = new_id;
                self.set_view(MainView::Chats);
                self.account_anim_start = self.last_time_sec;
                if provider == AccountProvider::WhatsApp {
                    self.start_live_connect(new_id, false);
                }
            }
            self.log(
                "INFO",
                format!(
                    "Created new isolated {} profile '{name}'.",
                    provider.label()
                ),
            );
            let msg = if provider == AccountProvider::WhatsApp {
                format!("'{name}' is ready to link.")
            } else {
                format!(
                    "'{name}' is ready — click Sign In to open {}.",
                    provider.label()
                )
            };
            self.push_toast("Profile Added", msg, name);
        }

        self.account_form.open = false;
        self.dirty = true;
    }

    pub fn step_active_chat(&mut self, delta: isize) {
        let Some(acc) = self
            .accounts
            .iter_mut()
            .find(|a| a.id == self.active_account_id)
        else {
            return;
        };
        let visible: Vec<u64> = acc
            .chats
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.id)
            .collect();
        if visible.is_empty() {
            return;
        }
        let next_id = if let Some(curr) = acc.active_chat_id {
            if let Some(pos) = visible.iter().position(|&id| id == curr) {
                let len = visible.len() as isize;
                let idx = ((pos as isize + delta).rem_euclid(len)) as usize;
                visible[idx]
            } else {
                visible[0]
            }
        } else {
            visible[0]
        };
        self.select_chat(next_id);
    }

    pub fn toggle_split_pane(&mut self) {
        if self.split_pane.is_some() {
            self.split_pane = None;
            return;
        }
        let acc_id = self.active_account_id;
        let candidate = self.active_account().and_then(|acc| {
            acc.chats
                .iter()
                .find(|c| !c.archived && Some(c.id) != acc.active_chat_id)
                .or_else(|| acc.chats.first())
                .map(|c| (acc.id, c.id))
        });
        if let Some((a, c)) = candidate {
            self.split_pane = Some((a, c));
            self.split_pane_draft.clear();
        } else if let Some(cid) = self.active_account().and_then(|a| a.active_chat_id) {
            self.split_pane = Some((acc_id, cid));
            self.split_pane_draft.clear();
        }
    }

    pub fn open_in_split_pane(&mut self, account_id: u64, chat_id: u64) {
        self.split_pane = Some((account_id, chat_id));
        self.split_pane_draft.clear();
        self.set_view(MainView::Chats);
    }

    pub fn send_split_pane_message(&mut self) {
        let Some((acc_id, chat_id)) = self.split_pane else {
            return;
        };
        let draft = std::mem::take(&mut self.split_pane_draft);
        if !draft.trim().is_empty() {
            self.send_quick_reply(acc_id, chat_id, &draft);
        }
    }

    pub fn submit_create_poll(&mut self) {
        let question = self.poll_question_input.trim().to_owned();
        let options: Vec<String> = self
            .poll_options_input
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(12)
            .map(str::to_owned)
            .collect();
        if question.is_empty() || options.len() < 2 {
            self.push_toast(
                "Invalid Poll",
                "Enter a question and at least 2 options (one per line).",
                "Polls",
            );
            return;
        }
        let multi = self.poll_multi_select;
        let acc_id = self.active_account_id;
        let Some(chat_jid) = self
            .active_account()
            .and_then(|a| {
                a.active_chat_id
                    .and_then(|cid| a.chats.iter().find(|c| c.id == cid))
            })
            .and_then(|c| c.wa_jid.clone())
        else {
            self.push_toast(
                "WhatsApp Chat Required",
                "Open a WhatsApp conversation to send a poll.",
                "Polls",
            );
            return;
        };
        if self.link_status(acc_id).is_connected() {
            if let Some(live) = &self.live {
                live.send(LiveCommand::CreatePoll {
                    account_id: acc_id,
                    jid: chat_jid,
                    question,
                    options,
                    multi_select: multi,
                });
            }
        } else {
            // Local offline preview fallback
            let msg_id = self.alloc_id();
            let now_secs = chrono::Utc::now().timestamp();
            let time = now_hhmm();
            let selectable = if multi { 0 } else { 1 };
            let poll = SharedPoll {
                question: question.clone(),
                options,
                selectable_count: selectable,
                secret: Vec::new(),
                creator_jid: None,
                votes: HashMap::new(),
                my_votes: Vec::new(),
            };
            if let Some(acc) = self.active_account_mut() {
                if let Some(chat) = acc
                    .chats
                    .iter_mut()
                    .find(|c| Some(c.id) == acc.active_chat_id)
                {
                    chat.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: question,
                        status: DeliveryStatus::Sent,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        media_caption: None,
                        media_path: None,
                        media_spec: None,
                        location: None,
                        contact_card: None,
                        poll: Some(poll),
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                    chat.last_timestamp_secs = now_secs;
                    chat.last_time = time;
                    update_trailing_date_header(&mut chat.messages);
                    self.dirty = true;
                }
            }
        }
        self.play_outgoing_send_sound();
        self.poll_modal_open = false;
        self.poll_question_input.clear();
        self.poll_options_input.clear();
        self.poll_multi_select = false;
    }

    pub fn vote_on_poll(
        &mut self,
        account_id: u64,
        chat_id: u64,
        msg_id: u64,
        option_name: String,
    ) {
        let mut live_args: Option<PollVoteArgs> = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                let chat_jid = chat.wa_jid.clone().unwrap_or_default();
                if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
                    let wa_id = msg.wa_id.clone().unwrap_or_default();
                    if let Some(poll) = msg.poll.as_mut() {
                        if let Some(pos) = poll.my_votes.iter().position(|v| v == &option_name) {
                            poll.my_votes.remove(pos);
                        } else if poll.selectable_count == 1 {
                            poll.my_votes = vec![option_name];
                        } else {
                            poll.my_votes.push(option_name);
                        }
                        poll.votes.insert("me".to_owned(), poll.my_votes.clone());
                        if !wa_id.is_empty() && !poll.secret.is_empty() && !chat_jid.is_empty() {
                            live_args = Some((
                                chat_jid,
                                wa_id,
                                poll.creator_jid.clone().unwrap_or_default(),
                                poll.secret.clone(),
                                poll.my_votes.clone(),
                            ));
                        }
                        self.dirty = true;
                    }
                }
            }
        }
        if let (Some((chat_jid, poll_msg_id, creator_jid, secret, selected_options)), Some(live)) =
            (live_args, &self.live)
        {
            if self.link_status(account_id).is_connected() {
                live.send(LiveCommand::VotePoll {
                    account_id,
                    chat_jid,
                    poll_msg_id,
                    creator_jid,
                    secret,
                    selected_options,
                });
            }
        }
    }

    pub fn submit_share_location(&mut self) {
        if !self.location_maps_url_input.trim().is_empty()
            && (self.location_lat_input.trim().is_empty()
                || self.location_lon_input.trim().is_empty())
        {
            if let Some((lat, lon)) = parse_maps_coords(&self.location_maps_url_input) {
                self.location_lat_input = format!("{lat:.6}");
                self.location_lon_input = format!("{lon:.6}");
            }
        }
        let Ok(lat) = self.location_lat_input.trim().parse::<f64>() else {
            self.push_toast(
                "Invalid Location",
                "Enter valid coordinates or paste a Google Maps link.",
                "Location",
            );
            return;
        };
        let Ok(lon) = self.location_lon_input.trim().parse::<f64>() else {
            self.push_toast(
                "Invalid Location",
                "Enter a valid longitude value.",
                "Location",
            );
            return;
        };
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            self.push_toast(
                "Coordinates Out of Range",
                "Latitude must be -90..90 and longitude -180..180.",
                "Location",
            );
            return;
        }
        let name = (!self.location_name_input.trim().is_empty())
            .then(|| self.location_name_input.trim().to_owned());
        let address = (!self.location_address_input.trim().is_empty())
            .then(|| self.location_address_input.trim().to_owned());

        let msg_id = self.alloc_id();
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        let acc_id = self.active_account_id;
        let is_live = self.link_status(acc_id).is_connected();
        let has_live_mgr = self.live.is_some();
        let mut target_jid: Option<String> = None;

        if let Some(acc) = self.active_account_mut() {
            if let Some(cid) = acc.active_chat_id {
                if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == cid) {
                    target_jid = chat.wa_jid.clone();
                    let loc_status = if is_live && has_live_mgr && target_jid.is_some() {
                        DeliveryStatus::Pending
                    } else {
                        DeliveryStatus::Sent
                    };
                    chat.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: String::new(),
                        status: loc_status,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        media_caption: None,
                        media_path: None,
                        media_spec: None,
                        location: Some(SharedLocation {
                            lat,
                            lon,
                            name: name.clone(),
                            address: address.clone(),
                        }),
                        contact_card: None,
                        poll: None,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                    chat.last_timestamp_secs = now_secs;
                    chat.last_time = time;
                    update_trailing_date_header(&mut chat.messages);
                    self.dirty = true;
                }
            }
        }
        if is_live {
            if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                live.send(LiveCommand::SendLocation {
                    account_id: acc_id,
                    local_msg_id: msg_id,
                    jid,
                    lat,
                    lon,
                    name,
                    address,
                });
            }
        }
        self.play_outgoing_send_sound();
        self.location_modal_open = false;
        self.location_lat_input.clear();
        self.location_lon_input.clear();
        self.location_name_input.clear();
        self.location_address_input.clear();
        self.location_maps_url_input.clear();
    }

    pub fn send_sticker_file(&mut self, path_str: String) {
        let path = PathBuf::from(&path_str);
        if !path.is_file() {
            self.push_toast(
                "Sticker Missing",
                "Saved sticker file is no longer in cache.",
                "Stickers",
            );
            return;
        }
        let msg_id = self.alloc_id();
        let now_secs = chrono::Utc::now().timestamp();
        let time = now_hhmm();
        let acc_id = self.active_account_id;
        let is_live = self.link_status(acc_id).is_connected();
        let has_live_mgr = self.live.is_some();
        let mut target_jid: Option<String> = None;
        if let Some(acc) = self.active_account_mut() {
            if let Some(cid) = acc.active_chat_id {
                if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == cid) {
                    target_jid = chat.wa_jid.clone();
                    let stk_status = if is_live && has_live_mgr && target_jid.is_some() {
                        DeliveryStatus::Pending
                    } else {
                        DeliveryStatus::Sent
                    };
                    chat.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        sender_jid: None,
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: String::new(),
                        status: stk_status,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        media_caption: Some("Sticker".to_owned()),
                        media_path: Some(path_str),
                        media_spec: None,
                        location: None,
                        contact_card: None,
                        poll: None,
                        voice_transcript: None,
                        translated_body: None,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        direct_delivered_at: None,
                        direct_read_at: None,
                        direct_played_at: None,
                        reactions: vec![],
                    });
                    chat.last_timestamp_secs = now_secs;
                    chat.last_time = time;
                    update_trailing_date_header(&mut chat.messages);
                    self.dirty = true;
                }
            }
        }
        if is_live {
            if let (Some(jid), Some(live)) = (target_jid, &self.live) {
                live.send(LiveCommand::SendSticker {
                    account_id: acc_id,
                    local_msg_id: msg_id,
                    jid,
                    file_path: path,
                });
            }
        }
        self.play_outgoing_send_sound();
        self.emoji_picker_open = false;
    }

    pub fn submit_create_group(&mut self) {
        let subject = self.new_group_name_input.trim().to_owned();
        if subject.is_empty() {
            self.push_toast("Group Name Required", "Enter a group name.", "Groups");
            return;
        }
        let participants: Vec<String> = self
            .new_group_members_input
            .split([',', '\n', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let acc_id = self.active_account_id;
        if let Some(live) = &self.live {
            if self.link_status(acc_id).is_connected() {
                live.send(LiveCommand::CreateGroup {
                    account_id: acc_id,
                    subject,
                    participants,
                });
                self.new_group_modal_open = false;
                self.new_group_name_input.clear();
                self.new_group_members_input.clear();
                return;
            }
        }
        self.push_toast(
            "Link Account First",
            "Connect this WhatsApp account before creating a group.",
            "Groups",
        );
    }

    pub fn run_group_admin(&mut self, account_id: u64, group_jid: String, op: GroupAdminOp) {
        if !self.link_status(account_id).is_connected() {
            self.push_toast(
                "Offline",
                "Connect this WhatsApp account to manage group settings.",
                "Groups",
            );
            return;
        }
        if let Some(live) = &self.live {
            live.send(LiveCommand::GroupAdminAction {
                account_id,
                group_jid,
                op,
            });
        }
    }

    pub fn set_chat_disappearing(&mut self, chat_id: u64, secs: u32) {
        let acc_id = self.active_account_id;
        let mut target_jid: Option<String> = None;
        if let Some(acc) = self.active_account_mut() {
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.disappearing_secs = secs;
                target_jid = chat.wa_jid.clone();
                self.dirty = true;
            }
        }
        if let (Some(jid), Some(live)) = (target_jid, &self.live) {
            if self.link_status(acc_id).is_connected() {
                live.send(LiveCommand::GroupAdminAction {
                    account_id: acc_id,
                    group_jid: jid,
                    op: GroupAdminOp::SetDisappearing(secs),
                });
            }
        }
    }

    pub fn submit_post_status(&mut self) {
        let text = self.status_compose_input.trim().to_owned();
        if text.is_empty() {
            return;
        }
        const STATUS_BG_COLORS: [u32; 5] =
            [0xFF1F6E4A, 0xFF254E80, 0xFF6B2D5C, 0xFF8C4A1F, 0xFF20242A];
        let bg_argb = STATUS_BG_COLORS[self.status_bg_index % STATUS_BG_COLORS.len()];
        let acc_id = self.active_account_id;
        let recipient_jids: Vec<String> = self
            .active_account()
            .map(|a| {
                a.chats
                    .iter()
                    .filter(|c| !c.is_group)
                    .filter_map(|c| c.wa_jid.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(acc) = self.active_account_mut() {
            acc.status_updates.insert(
                0,
                StatusUpdate {
                    id: format!("local_{}", chrono::Utc::now().timestamp_millis()),
                    sender_jid: "me".to_owned(),
                    sender_name: "My Status".to_owned(),
                    timestamp_secs: chrono::Utc::now().timestamp(),
                    timestamp: now_hhmm(),
                    text: text.clone(),
                    bg_argb: Some(bg_argb),
                    media_path: None,
                },
            );
            self.dirty = true;
        }
        if self.link_status(acc_id).is_connected() {
            if let Some(live) = &self.live {
                live.send(LiveCommand::PostTextStatus {
                    account_id: acc_id,
                    text,
                    bg_argb,
                    recipient_jids,
                });
            }
        }
        self.status_compose_input.clear();
        self.push_toast("Status Posted", "Published text status update.", "Status");
    }

    pub fn request_message_translation(
        &mut self,
        account_id: u64,
        chat_id: u64,
        msg_id: u64,
        text: String,
    ) {
        let lang = self.settings.translate_target_lang.clone();
        self.translate_rx = Some((
            account_id,
            chat_id,
            msg_id,
            translate_text_async(text, lang),
        ));
    }

    pub fn request_voice_transcription(
        &mut self,
        account_id: u64,
        chat_id: u64,
        msg_id: u64,
        audio_path: PathBuf,
    ) {
        let url = self.settings.whisper_api_url.clone();
        let key = self.settings.whisper_api_key.clone();
        self.transcribe_rx = Some((
            account_id,
            chat_id,
            msg_id,
            transcribe_voice_async(audio_path, url, key),
        ));
    }
}

pub fn swatch_index_for_provider(provider: AccountProvider) -> usize {
    let target = provider.brand_rgb();
    ACCOUNT_SWATCHES
        .iter()
        .position(|c| *c == target)
        .unwrap_or(match provider {
            AccountProvider::WhatsApp
            | AccountProvider::AppleMessages
            | AccountProvider::GoogleChat
            | AccountProvider::Element => 0,
            AccountProvider::Teams => 1,
            AccountProvider::Telegram => 2,
            AccountProvider::Discord => 3,
            AccountProvider::Slack => 4,
            AccountProvider::Messenger | AccountProvider::GoogleMessages => 5,
            AccountProvider::Instagram => 6,
            AccountProvider::CustomWeb => 7,
        })
}

pub fn collect_synced_contacts(acc: &Account) -> Vec<SyncedContactEntry> {
    let mut by_jid: HashMap<String, (String, Option<u64>)> = HashMap::new();
    let canonical_dm_jid = |raw: &str| -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed == "me"
            || trimmed == "status@broadcast"
            || trimmed.ends_with("@g.us")
            || trimmed.ends_with("@newsletter")
            || trimmed.ends_with("@broadcast")
        {
            return None;
        }
        let norm = normalize_jid_key(trimmed);
        if norm.ends_with("@lid") {
            if let Some(mapped) = acc.lid_pn_map.get(&norm) {
                if mapped.ends_with("@s.whatsapp.net") {
                    return Some(normalize_jid_key(mapped));
                }
            }
        }
        Some(norm)
    };
    let upsert_name = |by_jid: &mut HashMap<String, (String, Option<u64>)>,
                       jid: String,
                       candidate: String,
                       chat_id: Option<u64>| {
        let cand_clean = candidate.trim().to_owned();
        by_jid
            .entry(jid)
            .and_modify(|(existing_name, existing_cid)| {
                if existing_cid.is_none() {
                    *existing_cid = chat_id;
                }
                let cur_raw = existing_name.is_empty() || looks_like_raw_number(existing_name);
                let new_good = !cand_clean.is_empty() && !looks_like_raw_number(&cand_clean);
                if (cur_raw && !cand_clean.is_empty()) || new_good {
                    *existing_name = cand_clean.clone();
                }
            })
            .or_insert((cand_clean, chat_id));
    };

    for (raw_jid, cname) in &acc.contact_names {
        if let Some(c_jid) = canonical_dm_jid(raw_jid) {
            upsert_name(&mut by_jid, c_jid, cname.clone(), None);
        }
    }
    for c in &acc.chats {
        if c.is_group {
            continue;
        }
        let Some(wj) = c.wa_jid.as_deref() else {
            continue;
        };
        let Some(c_jid) = canonical_dm_jid(wj) else {
            continue;
        };
        upsert_name(&mut by_jid, c_jid, c.display_name().to_owned(), Some(c.id));
    }

    let mut out: Vec<SyncedContactEntry> = by_jid
        .into_iter()
        .map(|(jid, (raw_name, mut existing_chat_id))| {
            if existing_chat_id.is_none() {
                existing_chat_id = acc
                    .chats
                    .iter()
                    .find(|c| !c.is_group && chat_matches_jid(c, &jid, None, &acc.lid_pn_map))
                    .map(|c| c.id);
            }
            let phone = crate::live::friendly_jid_name(&jid);
            let name = if raw_name.trim().is_empty() {
                if phone.is_empty() {
                    jid.clone()
                } else {
                    phone.clone()
                }
            } else {
                raw_name
            };
            SyncedContactEntry {
                account_id: acc.id,
                avatar_seed: hash_seed(&jid),
                jid,
                name,
                phone,
                existing_chat_id,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.phone.cmp(&b.phone))
    });
    out
}

pub fn search_synced_contacts(
    accounts: &[Account],
    account_filter: Option<u64>,
    query_lower: &str,
    excluded_chats: &HashSet<(u64, u64)>,
    limit: usize,
) -> Vec<SyncedContactEntry> {
    if query_lower.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut results = Vec::new();
    for acc in accounts {
        if !acc.enabled || acc.provider != AccountProvider::WhatsApp {
            continue;
        }
        if let Some(fid) = account_filter {
            if acc.id != fid {
                continue;
            }
        }
        for c in collect_synced_contacts(acc) {
            if c.existing_chat_id
                .is_some_and(|cid| excluded_chats.contains(&(c.account_id, cid)))
            {
                continue;
            }
            if c.name.to_lowercase().contains(query_lower)
                || c.phone.to_lowercase().contains(query_lower)
                || c.jid.to_lowercase().contains(query_lower)
            {
                results.push(c);
                if results.len() >= limit {
                    return results;
                }
            }
        }
    }
    results
}

fn can_start_history_fetch(entry: &HistoryFetchState, force: bool, now: Instant) -> bool {
    if entry
        .inflight_since
        .is_some_and(|t| now.duration_since(t) < Duration::from_secs(18))
    {
        return false;
    }
    if !force
        && (entry.exhausted
            || entry
                .last_attempt_at
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(20)))
    {
        return false;
    }
    true
}

fn resolve_history_fetch_outcomes(
    history_fetch_meta: &mut HashMap<(u64, String), HistoryFetchState>,
    account_id: u64,
    batch_outcomes: Vec<(String, Option<String>, Option<String>, u64, usize)>,
) -> Vec<(u64, u64)> {
    let mut chats_to_continue: Vec<(u64, u64)> = Vec::new();
    for (item_jid, item_alt, chat_wa_jid, chat_id, added_cnt) in batch_outcomes {
        let meta_key = [Some(item_jid), item_alt, chat_wa_jid]
            .into_iter()
            .flatten()
            .map(|j| (account_id, j))
            .find(|k| history_fetch_meta.contains_key(k));
        if let Some(k) = meta_key {
            if let Some(st) = history_fetch_meta.get_mut(&k) {
                if st.inflight_since.is_some() {
                    st.inflight_since = None;
                    if added_cnt == 0 {
                        st.exhausted = true;
                        st.auto_continue = false;
                    } else {
                        st.pages_loaded = st.pages_loaded.saturating_add(1);
                        st.exhausted = false;
                        let max_pages = if cfg!(target_os = "android") { 20 } else { 80 };
                        if st.auto_continue && st.pages_loaded < max_pages {
                            st.last_attempt_at = None;
                            chats_to_continue.push((account_id, chat_id));
                        }
                    }
                }
            }
        }
    }
    chats_to_continue
}

pub fn make_initials(name: &str) -> String {
    let initials = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if initials.is_empty() {
        "W".to_owned()
    } else {
        initials
    }
}

fn hash_seed(s: &str) -> u32 {
    s.bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32))
}

fn rebuild_date_headers(messages: &mut [Message]) {
    let mut prev_label: Option<String> = None;
    for m in messages.iter_mut() {
        if m.timestamp_secs > 0 {
            let (_, date_label) = crate::live::format_unix_ts(m.timestamp_secs);
            if prev_label.as_deref() != Some(date_label.as_str()) {
                m.date_header = Some(date_label.clone());
                prev_label = Some(date_label);
            } else {
                m.date_header = None;
            }
        }
    }
}

/// O(1) incremental date header update after appending a single message at the end.
fn update_trailing_date_header(messages: &mut [Message]) {
    let Some(last) = messages.last() else {
        return;
    };
    if last.timestamp_secs <= 0 {
        return;
    }
    let (_, last_label) = crate::live::format_unix_ts(last.timestamp_secs);
    let prev_label = messages[..messages.len().saturating_sub(1)]
        .iter()
        .rev()
        .find(|m| m.timestamp_secs > 0)
        .map(|m| crate::live::format_unix_ts(m.timestamp_secs).1);
    if let Some(last_mut) = messages.last_mut() {
        if prev_label.as_deref() != Some(last_label.as_str()) {
            last_mut.date_header = Some(last_label);
        } else {
            last_mut.date_header = None;
        }
    }
}

/// Evicts the `evict_count` least-recently-used entries whenever `map.len() > max_len`.
fn evict_lru_entries<V>(
    map: &mut HashMap<String, V>,
    lru: &mut HashMap<String, u64>,
    max_len: usize,
    evict_count: usize,
) {
    if map.len() <= max_len {
        return;
    }
    let mut ranked: Vec<(u64, String)> = map
        .keys()
        .map(|k| (lru.get(k).copied().unwrap_or(0), k.clone()))
        .collect();
    ranked.sort_unstable_by_key(|(ts, _)| *ts);
    let drop_n = evict_count.min(ranked.len());
    for (_, k) in ranked.into_iter().take(drop_n) {
        map.remove(&k);
        lru.remove(&k);
    }
}

/// Merges duplicate chats that refer to the same contact under both `@lid` and `@s.whatsapp.net`.
fn merge_duplicate_chats(acc: &mut Account) {
    sanitize_account_lid_pn_state(acc);
    let mut i = 0;
    while i < acc.chats.len() {
        let (jid_i, alt_i) = (acc.chats[i].wa_jid.clone(), acc.chats[i].alt_jid.clone());
        let Some(jid_s) = jid_i else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < acc.chats.len() {
            if chat_matches_jid(&acc.chats[j], &jid_s, alt_i.as_deref(), &acc.lid_pn_map) {
                let dup = acc.chats.remove(j);
                let primary = &mut acc.chats[i];
                if acc.active_chat_id == Some(dup.id) {
                    acc.active_chat_id = Some(primary.id);
                }
                if !assign_chat_alt_jid(primary, dup.wa_jid.as_deref(), &acc.lid_pn_map) {
                    assign_chat_alt_jid(primary, dup.alt_jid.as_deref(), &acc.lid_pn_map);
                }
                for m in dup.messages {
                    let already = m
                        .wa_id
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .is_some_and(|wid| {
                            primary
                                .messages
                                .iter()
                                .any(|pm| pm.wa_id.as_deref() == Some(wid))
                        });
                    if !already {
                        primary.messages.push(m);
                    }
                }
                primary.messages.sort_by_key(|m| m.timestamp_secs);
                rebuild_date_headers(&mut primary.messages);
                if dup.last_timestamp_secs > primary.last_timestamp_secs {
                    primary.last_timestamp_secs = dup.last_timestamp_secs;
                    if !dup.last_time.is_empty() {
                        primary.last_time = dup.last_time;
                    }
                }
                primary.unread_count = primary.unread_count.max(dup.unread_count);
                primary.pinned |= dup.pinned;
                primary.muted |= dup.muted;
                if primary.muted_until_secs.is_none() {
                    primary.muted_until_secs = dup.muted_until_secs;
                }
                primary.favorite |= dup.favorite;
                if primary.favorite_order == 0 && dup.favorite_order > 0 {
                    primary.favorite_order = dup.favorite_order;
                }
                if primary.read_receipt_mode == crate::model::ReadReceiptMode::Default {
                    primary.read_receipt_mode = dup.read_receipt_mode;
                }
                if primary.notify_sound.is_none() {
                    primary.notify_sound = dup.notify_sound;
                }
                if primary.notes.trim().is_empty() && !dup.notes.trim().is_empty() {
                    primary.notes = dup.notes;
                }
                for f in dup.folders {
                    if !primary.folders.contains(&f) {
                        primary.folders.push(f);
                    }
                }
                if looks_like_raw_number(&primary.name) && !looks_like_raw_number(&dup.name) {
                    primary.name = dup.name;
                    primary.initials = make_initials(&primary.name);
                }
                if primary.avatar_path.is_none() {
                    primary.avatar_path = dup.avatar_path;
                }
                if primary.about.is_none() {
                    primary.about = dup.about;
                }
                if primary.nickname.is_none() {
                    primary.nickname = dup.nickname;
                }
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

fn chat_matches_jid(
    chat: &Chat,
    jid: &str,
    alt_jid: Option<&str>,
    lid_pn_map: &HashMap<String, String>,
) -> bool {
    let norm_jid = normalize_jid_key(jid);
    let jid_is_group = norm_jid.ends_with("@g.us");
    if chat.is_group != jid_is_group {
        return false;
    }
    if chat.is_group {
        return chat
            .wa_jid
            .as_deref()
            .is_some_and(|w| normalize_jid_key(w) == norm_jid);
    }

    let mut chat_pn: Option<String> = None;
    let mut chat_lid: Option<String> = None;
    for cand in [chat.wa_jid.as_deref(), chat.alt_jid.as_deref()]
        .into_iter()
        .flatten()
    {
        let nk = normalize_jid_key(cand);
        if is_pn_jid(&nk) && chat_pn.is_none() {
            chat_pn = Some(nk);
        } else if is_lid_jid(&nk) && chat_lid.is_none() {
            chat_lid = Some(nk);
        }
    }

    let valid_alt = alt_jid.filter(|a| is_valid_lid_pn_pair(&norm_jid, a));
    let mut in_pn: Option<String> = None;
    let mut in_lid: Option<String> = None;
    for cand in [Some(norm_jid.as_str()), valid_alt]
        .into_iter()
        .flatten()
    {
        let nk = normalize_jid_key(cand);
        if is_pn_jid(&nk) && in_pn.is_none() {
            in_pn = Some(nk);
        } else if is_lid_jid(&nk) && in_lid.is_none() {
            in_lid = Some(nk);
        }
    }

    if let (Some(cp), Some(ip)) = (&chat_pn, &in_pn) {
        if cp != ip {
            return false;
        }
    }
    if let (Some(cl), Some(il)) = (&chat_lid, &in_lid) {
        if cl != il {
            return false;
        }
    }

    if let (Some(cp), Some(ip)) = (&chat_pn, &in_pn) {
        if cp == ip {
            return true;
        }
    }
    if let (Some(cl), Some(il)) = (&chat_lid, &in_lid) {
        if cl == il {
            return true;
        }
    }

    let lookup = |key: &str| -> Option<String> {
        lid_pn_map
            .get(key)
            .or_else(|| {
                let nk = normalize_jid_key(key);
                lid_pn_map
                    .iter()
                    .find_map(|(k, v)| (normalize_jid_key(k) == nk).then_some(v))
            })
            .map(|v| normalize_jid_key(v))
    };

    if let (Some(cp), Some(il)) = (&chat_pn, &in_lid) {
        let via_pn = lookup(cp);
        let via_lid = lookup(il);
        if via_pn.as_deref().is_some_and(|ml| ml != il.as_str()) {
            return false;
        }
        if via_lid.as_deref().is_some_and(|mp| mp != cp.as_str()) {
            return false;
        }
        return via_pn.as_deref() == Some(il.as_str())
            || via_lid.as_deref() == Some(cp.as_str());
    }
    if let (Some(cl), Some(ip)) = (&chat_lid, &in_pn) {
        let via_lid = lookup(cl);
        let via_pn = lookup(ip);
        if via_lid.as_deref().is_some_and(|mp| mp != ip.as_str()) {
            return false;
        }
        if via_pn.as_deref().is_some_and(|ml| ml != cl.as_str()) {
            return false;
        }
        return via_lid.as_deref() == Some(ip.as_str())
            || via_pn.as_deref() == Some(cl.as_str());
    }

    chat.wa_jid
        .as_deref()
        .is_some_and(|w| normalize_jid_key(w) == norm_jid)
}

fn sender_color_for_key(key: &str) -> egui::Color32 {
    const PALETTE: &[egui::Color32] = &[
        egui::Color32::from_rgb(0x34, 0xd3, 0x99), // Emerald
        egui::Color32::from_rgb(0x60, 0xa5, 0xfa), // Sky Blue
        egui::Color32::from_rgb(0xfb, 0xbf, 0x24), // Warm Amber
        egui::Color32::from_rgb(0xf4, 0x72, 0xb6), // Rose Pink
        egui::Color32::from_rgb(0xa7, 0x8b, 0xfa), // Soft Violet
        egui::Color32::from_rgb(0x2d, 0xd4, 0xbf), // Teal Mint
        egui::Color32::from_rgb(0xfb, 0x92, 0x3c), // Coral Orange
        egui::Color32::from_rgb(0x38, 0xbd, 0xf8), // Cyan
    ];
    let mut hash: u32 = 2166136261;
    for b in key.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    PALETTE[(hash as usize) % PALETTE.len()]
}

fn group_expected_others(chat: &Chat) -> Option<usize> {
    if !chat.is_group {
        return None;
    }
    let total = chat
        .participant_count
        .map(|n| n as usize)
        .filter(|&n| n >= 2)
        .or_else(|| {
            let n = chat.participant_entries.len().max(chat.participants.len());
            (n >= 2).then_some(n)
        })?;
    Some(total.saturating_sub(1).max(1))
}

fn canonical_actor_key(
    actor_jid: &str,
    actor_alt_jid: Option<&str>,
    lid_pn_map: &HashMap<String, String>,
) -> String {
    let norm = normalize_jid_key(actor_jid);
    if norm.ends_with("@s.whatsapp.net") {
        return norm;
    }
    if let Some(alt) = actor_alt_jid {
        let na = normalize_jid_key(alt);
        if na.ends_with("@s.whatsapp.net") {
            return na;
        }
    }
    if let Some(mapped) = lid_pn_map.get(&norm) {
        let nm = normalize_jid_key(mapped);
        if nm.ends_with("@s.whatsapp.net") {
            return nm;
        }
    }
    norm
}

fn push_unique_actor(
    list: &mut Vec<String>,
    canon: &str,
    lid_pn_map: &HashMap<String, String>,
) -> bool {
    if list
        .iter()
        .any(|existing| canonical_actor_key(existing, None, lid_pn_map) == canon)
    {
        return false;
    }
    list.push(canon.to_owned());
    true
}

fn format_receipt_time(ts_secs: i64) -> String {
    if ts_secs <= 0 {
        return String::new();
    }
    let (t, d) = crate::live::format_unix_ts(ts_secs);
    match d.as_str() {
        "Today" | "Yesterday" => format!("{d}, {t}"),
        _ => {
            if let Some(dt) = chrono::TimeZone::timestamp_opt(&chrono::Local, ts_secs, 0).single() {
                dt.format("%b %-d, %H:%M").to_string()
            } else {
                format!("{d} {t}")
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_receipt_to_message(
    msg: &mut Message,
    is_group: bool,
    expected_others: Option<usize>,
    my_digits: &str,
    actor_jid: Option<&str>,
    actor_alt_jid: Option<&str>,
    lid_pn_map: &HashMap<String, String>,
    status: DeliveryStatus,
    timestamp_secs: i64,
) -> bool {
    if !msg.outgoing {
        return false;
    }
    if !is_group {
        let eff_status = if status == DeliveryStatus::Played && msg.voice_note.is_none() {
            DeliveryStatus::Read
        } else {
            status
        };
        let mut changed = false;
        let next = msg.status.advance(eff_status);
        if next != msg.status {
            msg.status = next;
            changed = true;
        }
        if timestamp_secs > 0 {
            match eff_status {
                DeliveryStatus::Played => {
                    if msg.direct_played_at.is_none() {
                        msg.direct_played_at = Some(timestamp_secs);
                        changed = true;
                    }
                    if msg.direct_read_at.is_none() {
                        msg.direct_read_at = Some(timestamp_secs);
                        changed = true;
                    }
                    if msg.direct_delivered_at.is_none() {
                        msg.direct_delivered_at = Some(timestamp_secs);
                        changed = true;
                    }
                }
                DeliveryStatus::Read => {
                    if msg.direct_read_at.is_none() {
                        msg.direct_read_at = Some(timestamp_secs);
                        changed = true;
                    }
                    if msg.direct_delivered_at.is_none() {
                        msg.direct_delivered_at = Some(timestamp_secs);
                        changed = true;
                    }
                }
                DeliveryStatus::Delivered => {
                    if msg.direct_delivered_at.is_none() {
                        msg.direct_delivered_at = Some(timestamp_secs);
                        changed = true;
                    }
                }
                DeliveryStatus::Pending | DeliveryStatus::Sent => {}
            }
        }
        return changed;
    }

    // Group chat: track per-participant Delivered, Read & Played actors (+ timestamps)
    // and only advance the aggregate tick once ALL other members have reached that state!
    let mut changed = false;
    if let Some(actor) = actor_jid.filter(|s| !s.is_empty() && !s.ends_with("@g.us")) {
        let canon = canonical_actor_key(actor, actor_alt_jid, lid_pn_map);
        let digits = jid_user_digits(&canon);
        let is_self = !my_digits.is_empty() && !digits.is_empty() && digits == my_digits;
        if !is_self {
            let eff_group_status = if status == DeliveryStatus::Played && msg.voice_note.is_none() {
                DeliveryStatus::Read
            } else {
                status
            };
            match eff_group_status {
                DeliveryStatus::Played => {
                    if push_unique_actor(&mut msg.played_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if push_unique_actor(&mut msg.read_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if push_unique_actor(&mut msg.delivered_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if timestamp_secs > 0 {
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.played_at.entry(canon.clone())
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.read_at.entry(canon.clone())
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.delivered_at.entry(canon)
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                    }
                }
                DeliveryStatus::Read => {
                    if push_unique_actor(&mut msg.read_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if push_unique_actor(&mut msg.delivered_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if timestamp_secs > 0 {
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.read_at.entry(canon.clone())
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.delivered_at.entry(canon)
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                    }
                }
                DeliveryStatus::Delivered => {
                    if push_unique_actor(&mut msg.delivered_by, &canon, lid_pn_map) {
                        changed = true;
                    }
                    if timestamp_secs > 0 {
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            msg.delivered_at.entry(canon)
                        {
                            e.insert(timestamp_secs);
                            changed = true;
                        }
                    }
                }
                DeliveryStatus::Pending | DeliveryStatus::Sent => {}
            }
        }
    }

    if let Some(others) = expected_others {
        let computed = if msg.voice_note.is_some() && msg.played_by.len() >= others {
            DeliveryStatus::Played
        } else if msg.read_by.len() >= others {
            DeliveryStatus::Read
        } else if msg.delivered_by.len() >= others {
            DeliveryStatus::Delivered
        } else {
            DeliveryStatus::Sent
        };
        if computed != msg.status {
            if !msg.delivered_by.is_empty() || !msg.read_by.is_empty() || !msg.played_by.is_empty()
            {
                let next = msg.status.advance(computed);
                if next != msg.status {
                    msg.status = next;
                    changed = true;
                }
            }
        }
    }
    changed
}

fn rekey_receipt_timestamps(
    map: &mut HashMap<String, i64>,
    lid_pn_map: &HashMap<String, String>,
) {
    if map.is_empty() {
        return;
    }
    let mut rekeyed: HashMap<String, i64> = HashMap::with_capacity(map.len());
    for (k, ts) in std::mem::take(map) {
        let canon = canonical_actor_key(&k, None, lid_pn_map);
        rekeyed
            .entry(canon)
            .and_modify(|cur| {
                if ts > 0 && (*cur <= 0 || ts < *cur) {
                    *cur = ts;
                }
            })
            .or_insert(ts);
    }
    *map = rekeyed;
}

fn recompute_group_chat_statuses(chat: &mut Chat, lid_pn_map: &HashMap<String, String>) {
    let Some(others) = group_expected_others(chat) else {
        return;
    };
    for m in &mut chat.messages {
        if !m.outgoing
            || (m.delivered_by.is_empty() && m.read_by.is_empty() && m.played_by.is_empty())
        {
            continue;
        }
        // Deduplicate any LID/PN pairs and re-key stored timestamps now that lid_pn_map has updated
        rekey_receipt_timestamps(&mut m.played_at, lid_pn_map);
        rekey_receipt_timestamps(&mut m.read_at, lid_pn_map);
        rekey_receipt_timestamps(&mut m.delivered_at, lid_pn_map);
        let mut dedup_played: Vec<String> = Vec::new();
        for j in &m.played_by {
            let c = canonical_actor_key(j, None, lid_pn_map);
            push_unique_actor(&mut dedup_played, &c, lid_pn_map);
        }
        let mut dedup_read: Vec<String> = Vec::new();
        for j in &m.read_by {
            let c = canonical_actor_key(j, None, lid_pn_map);
            push_unique_actor(&mut dedup_read, &c, lid_pn_map);
        }
        for j in &dedup_played {
            push_unique_actor(&mut dedup_read, j, lid_pn_map);
        }
        let mut dedup_deliv: Vec<String> = Vec::new();
        for j in &m.delivered_by {
            let c = canonical_actor_key(j, None, lid_pn_map);
            push_unique_actor(&mut dedup_deliv, &c, lid_pn_map);
        }
        for j in &dedup_read {
            push_unique_actor(&mut dedup_deliv, j, lid_pn_map);
        }
        m.played_by = dedup_played;
        m.read_by = dedup_read;
        m.delivered_by = dedup_deliv;

        let computed = if m.voice_note.is_some() && m.played_by.len() >= others {
            DeliveryStatus::Played
        } else if m.read_by.len() >= others {
            DeliveryStatus::Read
        } else if m.delivered_by.len() >= others {
            DeliveryStatus::Delivered
        } else {
            DeliveryStatus::Sent
        };
        m.status = m.status.advance(computed);
    }
}

fn sweep_old_shared_inbox_files() {
    let dir = crate::model::app_data_dir().join("shared_inbox");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let cutoff = std::time::Duration::from_secs(24 * 3600);
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if let Ok(mod_time) = meta.modified() {
            if mod_time.elapsed().unwrap_or_default() > cutoff {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn refresh_group_message_senders(acc: &mut Account) {
    let names = &acc.contact_names;
    let lid_pn = &acc.lid_pn_map;
    for chat in &mut acc.chats {
        if !chat.is_group {
            continue;
        }
        let gname = chat.name.clone();
        for m in &mut chat.messages {
            if m.outgoing {
                continue;
            }
            if let Some(sj) = m.sender_jid.as_deref() {
                if let Some(resolved) = resolve_saved_name(names, lid_pn, Some(sj), None) {
                    if !looks_like_raw_number(&resolved) {
                        m.sender = resolved;
                        continue;
                    }
                }
            }
            if looks_like_raw_number(&m.sender) || m.sender == gname {
                let digits: String = m.sender.chars().filter(|c| c.is_ascii_digit()).collect();
                if digits.len() >= 7 {
                    let cand = if digits.len() >= 14 {
                        format!("{digits}@lid")
                    } else {
                        format!("{digits}@s.whatsapp.net")
                    };
                    if let Some(resolved) = resolve_saved_name(names, lid_pn, Some(&cand), None) {
                        if !looks_like_raw_number(&resolved) {
                            m.sender = resolved;
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn focus_unified_chat_in_accounts(
    accounts: &mut [Account],
    active_account_id: &mut u64,
    link_statuses: &HashMap<u64, LiveLinkStatus>,
) -> bool {
    let active_needs_wa_focus = accounts
        .iter()
        .find(|a| a.id == *active_account_id)
        .is_none_or(|a| {
            !a.enabled
                || a.provider.is_web_app()
                || a.chats.iter().all(|c| c.archived)
                || matches!(link_statuses.get(&a.id), Some(LiveLinkStatus::LoggedOut))
        });
    if active_needs_wa_focus {
        if let Some((target_acc_id, top_chat_id)) =
            pick_unified_focus_account(accounts, link_statuses)
        {
            let mut changed = *active_account_id != target_acc_id;
            *active_account_id = target_acc_id;
            if let Some(acc) = accounts.iter_mut().find(|a| a.id == target_acc_id) {
                let valid_active = acc
                    .active_chat_id
                    .is_some_and(|cid| acc.chats.iter().any(|c| c.id == cid && !c.archived));
                if !valid_active && acc.active_chat_id != top_chat_id {
                    acc.active_chat_id = top_chat_id;
                    changed = true;
                }
            }
            return changed;
        }
    }
    false
}

pub(crate) fn pick_unified_focus_account(
    accounts: &[Account],
    link_statuses: &HashMap<u64, LiveLinkStatus>,
) -> Option<(u64, Option<u64>)> {
    accounts
        .iter()
        .filter(|a| {
            a.enabled
                && !a.provider.is_web_app()
                && !matches!(link_statuses.get(&a.id), Some(LiveLinkStatus::LoggedOut))
        })
        .filter_map(|a| {
            let mut active_chats: Vec<&Chat> = a.chats.iter().filter(|c| !c.archived).collect();
            if active_chats.is_empty() {
                return None;
            }
            active_chats.sort_by_key(|c| (std::cmp::Reverse(c.pinned), std::cmp::Reverse(c.last_timestamp_secs)));
            let top_chat = active_chats.first().map(|c| c.id);
            let max_ts = active_chats
                .iter()
                .map(|c| c.last_timestamp_secs)
                .max()
                .unwrap_or(0);
            let has_unread = active_chats.iter().any(|c| c.unread_count > 0);
            Some(((has_unread, max_ts), a.id, top_chat))
        })
        .max_by_key(|item| item.0)
        .map(|(_, acc_id, chat_id)| (acc_id, chat_id))
}

pub(crate) fn favorite_sort_key(chat: &Chat) -> (bool, i64, std::cmp::Reverse<i64>) {
    (
        chat.favorite_order <= 0,
        chat.favorite_order,
        std::cmp::Reverse(chat.last_timestamp_secs),
    )
}

pub(crate) fn toggle_favorite_in_accounts(
    accounts: &mut [Account],
    account_id: u64,
    chat_id: u64,
) -> bool {
    let next_order = accounts
        .iter()
        .flat_map(|a| a.chats.iter())
        .map(|c| c.favorite_order)
        .max()
        .unwrap_or(0)
        .max(0)
        + 1;
    if let Some(chat) = accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
    {
        chat.favorite = !chat.favorite;
        chat.favorite_order = if chat.favorite { next_order } else { 0 };
        return true;
    }
    false
}

pub(crate) fn move_favorite_in_accounts(
    accounts: &mut [Account],
    account_id: u64,
    chat_id: u64,
    delta: isize,
    scoped_account_id: Option<u64>,
) -> bool {
    let mut items: Vec<(u64, u64, (bool, i64, std::cmp::Reverse<i64>))> = Vec::new();
    for acc in accounts.iter() {
        if !acc.enabled
            || acc.provider.is_web_app()
            || scoped_account_id.is_some_and(|sid| acc.id != sid)
        {
            continue;
        }
        for c in &acc.chats {
            if !c.archived && c.favorite {
                items.push((acc.id, c.id, favorite_sort_key(c)));
            }
        }
    }
    items.sort_by_key(|item| item.2);
    let Some(pos) = items
        .iter()
        .position(|&(aid, cid, _)| aid == account_id && cid == chat_id)
    else {
        return false;
    };
    if items.len() <= 1 {
        return false;
    }
    let new_pos = (pos as isize + delta).clamp(0, items.len() as isize - 1) as usize;
    reorder_favorite_in_accounts(accounts, account_id, chat_id, new_pos, scoped_account_id)
}

pub(crate) fn reorder_favorite_in_accounts(
    accounts: &mut [Account],
    account_id: u64,
    chat_id: u64,
    target_idx: usize,
    scoped_account_id: Option<u64>,
) -> bool {
    let mut items: Vec<(u64, u64, (bool, i64, std::cmp::Reverse<i64>))> = Vec::new();
    for acc in accounts.iter() {
        if !acc.enabled
            || acc.provider.is_web_app()
            || scoped_account_id.is_some_and(|sid| acc.id != sid)
        {
            continue;
        }
        for c in &acc.chats {
            if !c.archived && c.favorite {
                items.push((acc.id, c.id, favorite_sort_key(c)));
            }
        }
    }
    items.sort_by_key(|item| item.2);
    let Some(pos) = items
        .iter()
        .position(|&(aid, cid, _)| aid == account_id && cid == chat_id)
    else {
        return false;
    };
    if items.len() <= 1 {
        return false;
    }
    let clamped_target = target_idx.min(items.len() - 1);
    if clamped_target == pos {
        return false;
    }
    let moved = items.remove(pos);
    items.insert(clamped_target, moved);
    for (idx, (aid, cid, _)) in items.into_iter().enumerate() {
        if let Some(c) = accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
        {
            c.favorite_order = (idx + 1) as i64;
        }
    }
    true
}

fn normalize_jid_key(jid: &str) -> String {
    if let Some((user, domain)) = jid.split_once('@') {
        let base_user = user.split(':').next().unwrap_or(user);
        format!("{base_user}@{domain}")
    } else {
        jid.to_owned()
    }
}

fn is_pn_jid(jid: &str) -> bool {
    let k = normalize_jid_key(jid);
    k.strip_suffix("@s.whatsapp.net")
        .is_some_and(|u| !u.is_empty())
}

fn is_lid_jid(jid: &str) -> bool {
    let k = normalize_jid_key(jid);
    k.strip_suffix("@lid").is_some_and(|u| !u.is_empty())
}

fn is_valid_lid_pn_pair(a: &str, b: &str) -> bool {
    (is_pn_jid(a) && is_lid_jid(b)) || (is_lid_jid(a) && is_pn_jid(b))
}

fn record_lid_pn_pair(
    lid_pn_map: &mut HashMap<String, String>,
    a: &str,
    b: &str,
    overwrite: bool,
) -> bool {
    if !is_valid_lid_pn_pair(a, b) {
        return false;
    }
    let na = normalize_jid_key(a);
    let nb = normalize_jid_key(b);
    let prev_b = lid_pn_map.get(&na).map(|s| normalize_jid_key(s));
    let prev_a = lid_pn_map.get(&nb).map(|s| normalize_jid_key(s));
    if prev_b.as_deref() == Some(nb.as_str()) && prev_a.as_deref() == Some(na.as_str()) {
        return false;
    }
    if !overwrite
        && (prev_b.as_deref().is_some_and(|p| p != nb)
            || prev_a.as_deref().is_some_and(|p| p != na))
    {
        return false;
    }
    if let Some(old_b) = prev_b {
        if old_b != nb {
            lid_pn_map.remove(&old_b);
        }
    }
    if let Some(old_a) = prev_a {
        if old_a != na {
            lid_pn_map.remove(&old_a);
        }
    }
    lid_pn_map.insert(na.clone(), nb.clone());
    lid_pn_map.insert(nb, na);
    true
}

fn assign_chat_alt_jid(
    chat: &mut Chat,
    candidate: Option<&str>,
    lid_pn_map: &HashMap<String, String>,
) -> bool {
    if chat.is_group {
        if chat.alt_jid.is_some() {
            chat.alt_jid = None;
            return true;
        }
        return false;
    }
    let Some(cand_raw) = candidate else {
        return false;
    };
    let Some(wj_raw) = chat.wa_jid.as_deref() else {
        return false;
    };
    let cand = normalize_jid_key(cand_raw);
    let wj = normalize_jid_key(wj_raw);
    if !is_valid_lid_pn_pair(&wj, &cand) {
        return false;
    }
    if let Some(existing_alt) = chat.alt_jid.as_deref() {
        let norm_existing = normalize_jid_key(existing_alt);
        if norm_existing == cand {
            return false;
        }
        if is_valid_lid_pn_pair(&wj, &norm_existing) {
            return false;
        }
    }
    if let Some(mapped_owner) = lid_pn_map.get(&cand).map(|s| normalize_jid_key(s)) {
        if mapped_owner != wj {
            return false;
        }
    }
    if let Some(mapped_alt) = lid_pn_map.get(&wj).map(|s| normalize_jid_key(s)) {
        if mapped_alt != cand {
            return false;
        }
    }
    chat.alt_jid = Some(cand);
    true
}

/// Repairs poisoned `@lid <-> @s.whatsapp.net` mappings and DM `alt_jid`s from earlier builds
/// where outgoing `sender_alt` fallback could stamp the user's own LID onto other contacts.
fn sanitize_account_lid_pn_state(acc: &mut Account) -> bool {
    let mut pn_partners: HashMap<String, HashSet<String>> = HashMap::new();
    let mut lid_partners: HashMap<String, HashSet<String>> = HashMap::new();

    for (k, v) in &acc.lid_pn_map {
        if is_valid_lid_pn_pair(k, v) {
            let (pn, lid) = if is_pn_jid(k) {
                (normalize_jid_key(k), normalize_jid_key(v))
            } else {
                (normalize_jid_key(v), normalize_jid_key(k))
            };
            pn_partners.entry(pn.clone()).or_default().insert(lid.clone());
            lid_partners.entry(lid).or_default().insert(pn);
        }
    }

    for chat in &acc.chats {
        if chat.is_group {
            continue;
        }
        if let (Some(w), Some(a)) = (chat.wa_jid.as_deref(), chat.alt_jid.as_deref()) {
            if is_valid_lid_pn_pair(w, a) {
                let (pn, lid) = if is_pn_jid(w) {
                    (normalize_jid_key(w), normalize_jid_key(a))
                } else {
                    (normalize_jid_key(a), normalize_jid_key(w))
                };
                pn_partners.entry(pn.clone()).or_default().insert(lid.clone());
                lid_partners.entry(lid).or_default().insert(pn);
            }
        }
    }

    let ambiguous_pns: HashSet<String> = pn_partners
        .iter()
        .filter(|(_, lids)| lids.len() > 1)
        .map(|(pn, _)| pn.clone())
        .collect();
    let ambiguous_lids: HashSet<String> = lid_partners
        .iter()
        .filter(|(_, pns)| pns.len() > 1)
        .map(|(lid, _)| lid.clone())
        .collect();

    let mut clean_map = HashMap::new();
    for (pn, lids) in &pn_partners {
        if ambiguous_pns.contains(pn) || lids.len() != 1 {
            continue;
        }
        if let Some(lid) = lids.iter().next() {
            if ambiguous_lids.contains(lid)
                || lid_partners.get(lid).is_some_and(|pns| pns.len() != 1)
            {
                continue;
            }
            clean_map.insert(pn.clone(), lid.clone());
            clean_map.insert(lid.clone(), pn.clone());
        }
    }

    let mut changed = clean_map != acc.lid_pn_map;
    acc.lid_pn_map = clean_map;

    for chat in &mut acc.chats {
        if chat.is_group {
            if chat.alt_jid.take().is_some() {
                changed = true;
            }
            continue;
        }
        if let Some(alt) = chat.alt_jid.as_deref() {
            let norm_alt = normalize_jid_key(alt);
            let valid = chat
                .wa_jid
                .as_deref()
                .is_some_and(|w| is_valid_lid_pn_pair(w, &norm_alt));
            let poisoned = !valid
                || ambiguous_lids.contains(&norm_alt)
                || ambiguous_pns.contains(&norm_alt)
                || chat.wa_jid.as_deref().is_some_and(|w| {
                    let nw = normalize_jid_key(w);
                    ambiguous_pns.contains(&nw) || ambiguous_lids.contains(&nw)
                });
            if poisoned {
                chat.alt_jid = None;
                chat.phone = best_phone_from_jids(chat.wa_jid.as_deref(), None)
                    .unwrap_or_else(|| {
                        chat.wa_jid
                            .as_deref()
                            .map(crate::live::friendly_jid_name)
                            .unwrap_or_default()
                    });
                changed = true;
            } else if norm_alt != alt {
                chat.alt_jid = Some(norm_alt);
                changed = true;
            }
        }
    }

    changed
}

fn jid_user_digits(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    let user = user.split(':').next().unwrap_or(user);
    user.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn looks_like_raw_number(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return true;
    }
    t.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')'))
}

fn resolve_member_display(
    acc: &Account,
    my_digits: &str,
    jid: &str,
    phone_jid: Option<&str>,
    lid_jid: Option<&str>,
    fallback_name: Option<&str>,
) -> (String, Option<String>, bool) {
    let norm_jid = normalize_jid_key(jid);
    let norm_pn = phone_jid.map(normalize_jid_key).or_else(|| {
        if norm_jid.ends_with("@s.whatsapp.net") {
            Some(norm_jid.clone())
        } else {
            acc.lid_pn_map
                .get(&norm_jid)
                .filter(|s| s.ends_with("@s.whatsapp.net"))
                .cloned()
        }
    });
    let norm_lid = lid_jid.map(normalize_jid_key).or_else(|| {
        if norm_jid.ends_with("@lid") {
            Some(norm_jid.clone())
        } else {
            acc.lid_pn_map
                .get(&norm_jid)
                .filter(|s| s.ends_with("@lid"))
                .cloned()
        }
    });

    let pn_digits = norm_pn.as_deref().map(jid_user_digits).unwrap_or_default();
    let jid_digits = jid_user_digits(&norm_jid);
    let is_you = !my_digits.is_empty()
        && ((!pn_digits.is_empty() && pn_digits == my_digits)
            || (!jid_digits.is_empty() && jid_digits == my_digits));
    let phone_display = norm_pn
        .as_deref()
        .map(crate::live::friendly_jid_name)
        .or_else(|| {
            if norm_jid.ends_with("@s.whatsapp.net") {
                Some(crate::live::friendly_jid_name(&norm_jid))
            } else {
                None
            }
        });

    if is_you {
        return ("You".to_owned(), phone_display, true);
    }

    // 1. Saved phonebook / pushname table (checks jid, phone_jid, lid_jid, and lid_pn_map)
    for cand in [
        Some(norm_jid.as_str()),
        norm_pn.as_deref(),
        norm_lid.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(n) = resolve_saved_name(&acc.contact_names, &acc.lid_pn_map, Some(cand), None) {
            if !looks_like_raw_number(&n) {
                return (n, phone_display, false);
            }
        }
    }

    // 2. Existing 1-on-1 chat with this person (matches JID, alt_jid, lid_pn_map, or phone digits)
    for c in &acc.chats {
        if c.is_group || looks_like_raw_number(&c.name) {
            continue;
        }
        let jid_hit = chat_matches_jid(c, &norm_jid, norm_pn.as_deref(), &acc.lid_pn_map)
            || norm_lid
                .as_deref()
                .is_some_and(|l| chat_matches_jid(c, l, norm_pn.as_deref(), &acc.lid_pn_map));
        let phone_hit = !pn_digits.is_empty()
            && c.phone
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .collect::<String>()
                == pn_digits;
        if jid_hit || phone_hit {
            return (c.name.clone(), phone_display, false);
        }
    }

    // 3. Verified business name / WhatsApp username
    if let Some(fb) = fallback_name.filter(|s| !s.trim().is_empty() && !looks_like_raw_number(s)) {
        return (fb.to_owned(), phone_display, false);
    }

    // 4. Clean phone number if known (avoids showing raw 15-digit LID numbers when PN is mapped)
    if let Some(pd) = phone_display {
        return (pd, None, false);
    }

    (crate::live::friendly_jid_name(&norm_jid), None, false)
}

fn resolve_saved_name(
    names: &HashMap<String, String>,
    lid_pn_map: &HashMap<String, String>,
    jid: Option<&str>,
    alt: Option<&str>,
) -> Option<String> {
    for raw in [jid, alt].into_iter().flatten() {
        if let Some(n) = names.get(raw) {
            return Some(n.clone());
        }
        let norm = normalize_jid_key(raw);
        if let Some(n) = names.get(&norm) {
            return Some(n.clone());
        }
        if let Some(m) = lid_pn_map.get(raw).or_else(|| lid_pn_map.get(&norm)) {
            if let Some(n) = names.get(m) {
                return Some(n.clone());
            }
            let m_norm = normalize_jid_key(m);
            if let Some(n) = names.get(&m_norm) {
                return Some(n.clone());
            }
        }
    }
    None
}

fn best_phone_from_jids(jid: Option<&str>, alt: Option<&str>) -> Option<String> {
    for candidate in [jid, alt].into_iter().flatten() {
        if candidate.ends_with("@s.whatsapp.net") {
            return Some(crate::live::friendly_jid_name(candidate));
        }
    }
    None
}

impl Drop for ObsidianApp {
    fn drop(&mut self) {
        self.flush_save_sync();
    }
}

static STATE_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_state_atomic(path: &PathBuf, state: &PersistedState) -> bool {
    let _guard = STATE_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(json) = serde_json::to_string(state) {
        let tmp = path.with_extension("json.tmp");
        if crate::model::write_private_file(&tmp, json.as_bytes()).is_ok()
            && std::fs::rename(&tmp, path).is_ok()
        {
            return true;
        }
    }
    false
}

fn decode_circular_avatar_image(path: &str) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let side = if cfg!(target_os = "android") {
        72u32
    } else {
        96u32
    };
    let resized = dyn_img
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut pixels = Vec::with_capacity((side * side) as usize);
    let center = (side as f32) * 0.5;
    let radius = center - 0.5;
    for y in 0..side {
        for x in 0..side {
            let p = resized.get_pixel(x, y);
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let alpha_mul = ((radius - dist + 0.75) / 1.25).clamp(0.0, 1.0);
            let a = (p[3] as f32 * alpha_mul).round() as u8;
            pixels.push(egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], a));
        }
    }
    Some(egui::ColorImage {
        size: [side as usize, side as usize],
        source_size: egui::vec2(side as f32, side as f32),
        pixels,
    })
}

fn should_queue_auto_download(
    is_connected: bool,
    account_id: u64,
    wa_id: &str,
    spec: &MediaDownloadSpec,
    inflight: &HashSet<(u64, String)>,
    failed_at: &HashMap<(u64, String), (Instant, u8)>,
    now: Instant,
) -> bool {
    if !is_connected || wa_id.is_empty() || !matches!(spec.kind, MediaKind::Image | MediaKind::Sticker)
    {
        return false;
    }
    if inflight.len() >= 10 {
        return false;
    }
    if inflight.contains(&(account_id, wa_id.to_owned())) {
        return false;
    }
    if let Some(&(ts, attempts)) = failed_at.get(&(account_id, wa_id.to_owned())) {
        if attempts >= 2 {
            return false;
        }
        if now.duration_since(ts) < std::time::Duration::from_secs(20) {
            return false;
        }
    }
    true
}

fn backfill_message_media(
    target: &mut Message,
    spec: Option<&MediaDownloadSpec>,
    path: Option<&String>,
    stale_path_out: &mut Option<String>,
) -> bool {
    let mut changed = false;
    if target.media_spec.is_none() {
        if let Some(s) = spec {
            target.media_spec = Some(s.clone());
            changed = true;
        }
    }
    let needs_path = target
        .media_path
        .as_deref()
        .is_none_or(|p| p.is_empty() || !std::path::Path::new(p).is_file());
    if needs_path {
        if let Some(new_p) = path {
            if target.media_path.as_deref() != Some(new_p.as_str()) {
                *stale_path_out = target.media_path.clone();
            }
            target.media_path = Some(new_p.clone());
            changed = true;
        }
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn backfill_and_invalidate_media(
    target: &mut Message,
    spec: Option<&MediaDownloadSpec>,
    path: Option<&String>,
    media_textures: &mut HashMap<String, Option<egui::TextureHandle>>,
    media_lru: &mut HashMap<String, u64>,
    img_inflight: &mut HashSet<(bool, String)>,
    conv_row_heights: &mut HashMap<u64, f32>,
) -> bool {
    let mut stale_path: Option<String> = None;
    let changed = backfill_message_media(target, spec, path, &mut stale_path);
    if let Some(old_p) = stale_path {
        media_textures.remove(&old_p);
        media_lru.remove(&old_p);
        img_inflight.remove(&(false, old_p));
        conv_row_heights.remove(&target.id);
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn apply_outgoing_echo_metadata(
    local_dup: &mut Message,
    wa_id: &str,
    timestamp_secs: i64,
    buffered_receipts: Option<Vec<PendingReceipt>>,
    is_group_chat: bool,
    expected_others: Option<usize>,
    my_digits: &str,
    lid_pn_map: &HashMap<String, String>,
    media_spec: Option<&MediaDownloadSpec>,
    media_path: Option<&String>,
    media_textures: &mut HashMap<String, Option<egui::TextureHandle>>,
    media_lru: &mut HashMap<String, u64>,
    img_inflight: &mut HashSet<(bool, String)>,
    conv_row_heights: &mut HashMap<u64, f32>,
) {
    local_dup.wa_id = Some(wa_id.to_owned());
    local_dup.status = local_dup.status.advance(DeliveryStatus::Sent);
    if let Some(list) = buffered_receipts {
        for (aj, aa, st, ts) in list {
            apply_receipt_to_message(
                local_dup,
                is_group_chat,
                expected_others,
                my_digits,
                aj.as_deref(),
                aa.as_deref(),
                lid_pn_map,
                st,
                ts,
            );
        }
    }
    if timestamp_secs > 0 {
        local_dup.timestamp_secs = timestamp_secs;
    }
    backfill_and_invalidate_media(
        local_dup,
        media_spec,
        media_path,
        media_textures,
        media_lru,
        img_inflight,
        conv_row_heights,
    );
}

fn decode_media_image(path: &str) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let max_dim = if cfg!(target_os = "android") {
        720u32
    } else {
        1024u32
    };
    let fitted = if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
        dyn_img.thumbnail(max_dim, max_dim)
    } else {
        dyn_img
    };
    let rgba = fitted.to_rgba8();
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    let pixels = rgba
        .pixels()
        .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    Some(egui::ColorImage {
        size: [w, h],
        source_size: egui::vec2(w as f32, h as f32),
        pixels,
    })
}

fn default_state_path() -> Option<PathBuf> {
    Some(crate::model::app_data_dir().join("state.json"))
}

#[allow(clippy::too_many_arguments)]
pub fn should_send_away_reply(
    enabled: bool,
    only_quiet_hours: bool,
    in_quiet_hours: bool,
    is_group: bool,
    is_outgoing: bool,
    is_recent: bool,
    cooldown_elapsed: bool,
    has_payload: bool,
) -> bool {
    enabled
        && has_payload
        && !is_group
        && !is_outgoing
        && is_recent
        && cooldown_elapsed
        && (!only_quiet_hours || in_quiet_hours)
}

fn is_chat_screen_visible(
    window_focused: bool,
    locked: bool,
    is_android: bool,
    view: MainView,
    mobile_tab: MobileTab,
    mobile_show_conversation: bool,
) -> bool {
    if !window_focused || locked {
        return false;
    }
    if is_android {
        mobile_tab == MobileTab::Inbox && mobile_show_conversation
    } else {
        view == MainView::Chats
    }
}

#[cfg(test)]
mod perf_tests {
    use super::*;

    fn mk_msg(id: u64, ts: i64) -> Message {
        Message {
            id,
            wa_id: None,
            sender: "Alice".to_owned(),
            sender_jid: None,
            outgoing: false,
            timestamp_secs: ts,
            timestamp: "12:00".to_owned(),
            date_header: None,
            body: format!("m{id}"),
            status: DeliveryStatus::Read,
            edited: false,
            starred: false,
            reply_to: None,
            attachment: None,
            voice_note: None,
            media_caption: None,
            media_path: None,
            media_spec: None,
            location: None,
            contact_card: None,
            poll: None,
            voice_transcript: None,
            translated_body: None,
            delivered_by: Vec::new(),
            read_by: Vec::new(),
            played_by: Vec::new(),
            delivered_at: HashMap::new(),
            read_at: HashMap::new(),
            played_at: HashMap::new(),
            direct_delivered_at: None,
            direct_read_at: None,
            direct_played_at: None,
            reactions: Vec::new(),
        }
    }

    #[test]
    fn lru_eviction_drops_only_oldest_entries() {
        let mut map = HashMap::new();
        let mut lru = HashMap::new();
        for (i, k) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
            map.insert(k.to_owned(), i);
            lru.insert(k.to_owned(), (i as u64) + 1);
        }
        // Simulate touching "a" and "b" recently before evicting 2 entries from max_len = 3.
        lru.insert("a".to_owned(), 10);
        lru.insert("b".to_owned(), 11);
        evict_lru_entries(&mut map, &mut lru, 3, 2);
        assert_eq!(map.len(), 3);
        assert!(map.contains_key("a"));
        assert!(map.contains_key("b"));
        assert!(map.contains_key("e"));
        assert!(!map.contains_key("c"));
        assert!(!map.contains_key("d"));
    }

    #[test]
    fn trailing_date_header_matches_full_rebuild() {
        let base = 1_700_000_000_i64;
        let timestamps = [
            base,
            base + 60,
            base + 86_400,
            base + 86_460,
            base + 172_800,
        ];
        let mut inc = Vec::new();
        for (idx, &ts) in timestamps.iter().enumerate() {
            inc.push(mk_msg((idx + 1) as u64, ts));
            update_trailing_date_header(&mut inc);
        }
        let mut full = inc.clone();
        for m in &mut full {
            m.date_header = None;
        }
        rebuild_date_headers(&mut full);
        let inc_headers: Vec<_> = inc.iter().map(|m| m.date_header.clone()).collect();
        let full_headers: Vec<_> = full.iter().map(|m| m.date_header.clone()).collect();
        assert_eq!(inc_headers, full_headers);
    }

    #[test]
    fn away_reply_guard_enforces_quiet_hours_group_and_cooldown() {
        assert!(should_send_away_reply(
            true, true, true, false, false, true, true, true
        ));
        // Suppressed outside quiet hours when only_quiet_hours=true
        assert!(!should_send_away_reply(
            true, true, false, false, false, true, true, true
        ));
        // Allowed outside quiet hours when only_quiet_hours=false
        assert!(should_send_away_reply(
            true, false, false, false, false, true, true, true
        ));
        // Never reply to groups, outgoing messages, stale history, or active cooldown
        assert!(!should_send_away_reply(
            true, false, true, true, false, true, true, true
        ));
        assert!(!should_send_away_reply(
            true, false, true, false, true, true, true, true
        ));
        assert!(!should_send_away_reply(
            true, false, true, false, false, false, true, true
        ));
        assert!(!should_send_away_reply(
            true, false, true, false, false, true, false, true
        ));
    }

    #[test]
    fn open_chat_visibility_respects_lock_settings_and_mobile_inbox() {
        assert!(is_chat_screen_visible(
            true,
            false,
            false,
            MainView::Chats,
            MobileTab::Inbox,
            false
        ));
        assert!(!is_chat_screen_visible(
            true,
            true,
            false,
            MainView::Chats,
            MobileTab::Inbox,
            false
        ));
        assert!(!is_chat_screen_visible(
            true,
            false,
            false,
            MainView::Settings,
            MobileTab::Inbox,
            false
        ));
        assert!(!is_chat_screen_visible(
            true,
            false,
            true,
            MainView::Chats,
            MobileTab::Inbox,
            false
        ));
        assert!(!is_chat_screen_visible(
            true,
            false,
            true,
            MainView::Chats,
            MobileTab::Settings,
            true
        ));
        assert!(is_chat_screen_visible(
            true,
            false,
            true,
            MainView::Chats,
            MobileTab::Inbox,
            true
        ));
        assert!(!is_chat_screen_visible(
            false,
            false,
            true,
            MainView::Chats,
            MobileTab::Inbox,
            true
        ));
    }

    #[test]
    fn pending_to_sent_and_played_voice_receipt_progression() {
        let mut dm_voice = mk_msg(10, 1_700_000_000);
        dm_voice.outgoing = true;
        dm_voice.status = DeliveryStatus::Pending;
        dm_voice.voice_note = Some(crate::model::VoiceNote {
            duration_secs: 5,
            bars: vec![40, 70, 50],
        });
        let map = HashMap::new();
        dm_voice.status = dm_voice.status.advance(DeliveryStatus::Sent);
        assert_eq!(dm_voice.status, DeliveryStatus::Sent);
        apply_receipt_to_message(
            &mut dm_voice,
            false,
            None,
            "15550000000",
            None,
            None,
            &map,
            DeliveryStatus::Delivered,
            1_700_000_010,
        );
        assert_eq!(dm_voice.status, DeliveryStatus::Delivered);
        assert_eq!(dm_voice.direct_delivered_at, Some(1_700_000_010));

        apply_receipt_to_message(
            &mut dm_voice,
            false,
            None,
            "15550000000",
            None,
            None,
            &map,
            DeliveryStatus::Played,
            1_700_000_025,
        );
        assert_eq!(dm_voice.status, DeliveryStatus::Played);
        assert_eq!(dm_voice.direct_played_at, Some(1_700_000_025));

        // Group voice note requires ALL members to play before status reaches Played.
        let mut grp_voice = mk_msg(11, 1_700_000_000);
        grp_voice.outgoing = true;
        grp_voice.status = DeliveryStatus::Sent;
        grp_voice.voice_note = dm_voice.voice_note.clone();
        apply_receipt_to_message(
            &mut grp_voice,
            true,
            Some(2),
            "15550000000",
            Some("111@s.whatsapp.net"),
            None,
            &map,
            DeliveryStatus::Played,
            1_700_000_030,
        );
        assert_eq!(grp_voice.status, DeliveryStatus::Sent);
        assert_eq!(grp_voice.played_by.len(), 1);
        apply_receipt_to_message(
            &mut grp_voice,
            true,
            Some(2),
            "15550000000",
            Some("222@s.whatsapp.net"),
            None,
            &map,
            DeliveryStatus::Read,
            1_700_000_040,
        );
        assert_eq!(grp_voice.status, DeliveryStatus::Read);
        apply_receipt_to_message(
            &mut grp_voice,
            true,
            Some(2),
            "15550000000",
            Some("222@s.whatsapp.net"),
            None,
            &map,
            DeliveryStatus::Played,
            1_700_000_050,
        );
        assert_eq!(grp_voice.status, DeliveryStatus::Played);
        assert_eq!(grp_voice.played_at.get("222@s.whatsapp.net"), Some(&1_700_000_050));
    }

    #[test]
    fn per_chat_read_receipt_mode_overrides_global_setting() {
        use crate::model::ReadReceiptMode;
        assert!(ReadReceiptMode::Default.should_send(true));
        assert!(!ReadReceiptMode::Default.should_send(false));
        assert!(ReadReceiptMode::AlwaysSend.should_send(false));
        assert!(ReadReceiptMode::AlwaysSend.should_send(true));
        assert!(!ReadReceiptMode::NeverSend.should_send(true));
        assert!(!ReadReceiptMode::NeverSend.should_send(false));
    }

    #[test]
    fn stealth_read_hides_outgoing_ticks_while_showing_incoming_colored_ticks() {
        use crate::model::ReadReceiptMode;
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings deserialize");
        assert!(legacy.keep_receiving_read_receipts);

        // Even when global receipts are off ("hide from all") or chat is set to NeverSend ("hide from one person"):
        assert!(!ReadReceiptMode::Default.should_send(false));
        assert!(!ReadReceiptMode::NeverSend.should_send(true));

        // Incoming Read / Played receipts on our outgoing messages still advance and record timestamps
        // so we see double colored ticks on our side.
        let mut msg = mk_msg(1, 100);
        msg.wa_id = Some("wa-out-1".to_owned());
        msg.outgoing = true;
        msg.status = DeliveryStatus::Delivered;
        let lid_pn = HashMap::new();
        assert!(apply_receipt_to_message(
            &mut msg,
            false,
            None,
            "905550000000",
            Some("905551112233@s.whatsapp.net"),
            None,
            &lid_pn,
            DeliveryStatus::Read,
            1_700_000_250,
        ));
        assert_eq!(msg.status, DeliveryStatus::Read);
        assert_eq!(msg.direct_read_at, Some(1_700_000_250));

        let mut voice = mk_msg(2, 105);
        voice.wa_id = Some("wa-voice-1".to_owned());
        voice.outgoing = true;
        voice.status = DeliveryStatus::Read;
        voice.voice_note = Some(crate::model::VoiceNote {
            duration_secs: 5,
            bars: vec![40, 70, 50],
        });
        assert!(apply_receipt_to_message(
            &mut voice,
            false,
            None,
            "905550000000",
            Some("905551112233@s.whatsapp.net"),
            None,
            &lid_pn,
            DeliveryStatus::Played,
            1_700_000_360,
        ));
        assert_eq!(voice.status, DeliveryStatus::Played);
        assert_eq!(voice.direct_played_at, Some(1_700_000_360));
    }

    #[test]
    fn merge_duplicate_chats_preserves_receipt_mode_and_metadata() {
        let primary = Chat {
            id: 1,
            wa_jid: Some("10000001@lid".to_owned()),
            alt_jid: None,
            name: "+10000001".to_owned(),
            nickname: None,
            initials: "+1".to_owned(),
            phone: "+10000001".to_owned(),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: vec!["Work".to_owned()],
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 1,
            typing_text: None,
            avatar_seed: 1,
            last_timestamp_secs: 100,
            last_time: "10:00".to_owned(),
            messages: vec![mk_msg(1, 100)],
            draft: String::new(),
        };
        let mut dup = primary.clone();
        dup.id = 2;
        dup.wa_jid = Some("905551112233@s.whatsapp.net".to_owned());
        dup.name = "Alice".to_owned();
        dup.pinned = true;
        dup.muted = true;
        dup.muted_until_secs = Some(2_000_000_000);
        dup.favorite = true;
        dup.folders = vec!["VIP".to_owned(), "Work".to_owned()];
        dup.notes = "Important".to_owned();
        dup.read_receipt_mode = crate::model::ReadReceiptMode::NeverSend;

        let mut acc = Account {
            id: 1,
            provider: AccountProvider::WhatsApp,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            phone: String::new(),
            teams_url: String::new(),
            teams_auto_launch: false,
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::from([(
                "10000001@lid".to_owned(),
                "905551112233@s.whatsapp.net".to_owned(),
            )]),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![primary, dup],
            active_chat_id: Some(2),
        };
        merge_duplicate_chats(&mut acc);
        assert_eq!(acc.chats.len(), 1);
        let merged = &acc.chats[0];
        assert_eq!(merged.name, "Alice");
        assert!(merged.pinned);
        assert!(merged.muted);
        assert_eq!(merged.muted_until_secs, Some(2_000_000_000));
        assert!(merged.favorite);
        assert_eq!(
            merged.read_receipt_mode,
            crate::model::ReadReceiptMode::NeverSend
        );
        assert_eq!(merged.notes, "Important");
        assert_eq!(merged.folders, vec!["Work".to_owned(), "VIP".to_owned()]);
        assert_eq!(acc.active_chat_id, Some(merged.id));
    }

    #[test]
    fn recompute_group_chat_statuses_rekeys_timestamps_on_lid_pn_resolution() {
        let mut msg = mk_msg(10, 1_700_000_000);
        msg.outgoing = true;
        msg.status = DeliveryStatus::Delivered;
        msg.delivered_by = vec!["10000002@lid".to_owned()];
        msg.read_by = vec!["10000002@lid".to_owned()];
        msg.delivered_at
            .insert("10000002@lid".to_owned(), 1_700_000_010);
        msg.read_at
            .insert("10000002@lid".to_owned(), 1_700_000_020);

        let mut chat = Chat {
            id: 99,
            wa_jid: Some("1203630000001@g.us".to_owned()),
            alt_jid: None,
            name: "Group".to_owned(),
            nickname: None,
            initials: "GR".to_owned(),
            phone: String::new(),
            subtitle: "2 members".to_owned(),
            about: None,
            presence_text: None,
            participant_count: Some(2),
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: true,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: 1,
            last_timestamp_secs: 0,
            last_time: String::new(),
            messages: vec![msg],
            draft: String::new(),
        };
        let lid_pn_map = HashMap::from([(
            "10000002@lid".to_owned(),
            "905552223344@s.whatsapp.net".to_owned(),
        )]);
        recompute_group_chat_statuses(&mut chat, &lid_pn_map);
        let m = &chat.messages[0];
        assert_eq!(m.status, DeliveryStatus::Read);
        assert_eq!(m.read_by, vec!["905552223344@s.whatsapp.net".to_owned()]);
        assert_eq!(
            m.read_at.get("905552223344@s.whatsapp.net").copied(),
            Some(1_700_000_020)
        );
        assert_eq!(
            m.delivered_at.get("905552223344@s.whatsapp.net").copied(),
            Some(1_700_000_010)
        );
        assert!(!m.read_at.contains_key("10000002@lid"));
    }

    #[test]
    fn chat_matches_jid_rejects_domain_conflicts_even_when_alt_jid_collides() {
        let chat = Chat {
            id: 1,
            wa_jid: Some("905551112233@s.whatsapp.net".to_owned()),
            alt_jid: Some("999000111@lid".to_owned()),
            name: "Alice".to_owned(),
            nickname: None,
            initials: "AL".to_owned(),
            phone: "+905551112233".to_owned(),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: 1,
            last_timestamp_secs: 0,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mut map = HashMap::new();
        map.insert(
            "999000111@lid".to_owned(),
            "905554445566@s.whatsapp.net".to_owned(),
        );
        // Different phone number must NEVER match Alice even if both mention the same alt_jid.
        assert!(!chat_matches_jid(
            &chat,
            "905554445566@s.whatsapp.net",
            Some("999000111@lid"),
            &map
        ));
        // Same phone number still matches.
        assert!(chat_matches_jid(
            &chat,
            "905551112233:2@s.whatsapp.net",
            Some("999000111@lid"),
            &map
        ));
    }

    #[test]
    fn sanitize_account_lid_pn_state_heals_poisoned_shared_alt_jid_and_map() {
        let mk_dm = |id: u64, wj: &str, alt: Option<&str>| Chat {
            id,
            wa_jid: Some(wj.to_owned()),
            alt_jid: alt.map(str::to_owned),
            name: format!("Contact {id}"),
            nickname: None,
            initials: "CT".to_owned(),
            phone: String::new(),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: id as u32,
            last_timestamp_secs: 0,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mut acc = Account {
            id: 1,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: "+905550000000".to_owned(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::from([
                ("999000111@lid".to_owned(), "905554445566@s.whatsapp.net".to_owned()),
                ("905551112233@s.whatsapp.net".to_owned(), "999000111@lid".to_owned()),
                ("10000002@lid".to_owned(), "905557778899@s.whatsapp.net".to_owned()),
            ]),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![
                mk_dm(1, "905551112233@s.whatsapp.net", Some("999000111@lid")),
                mk_dm(2, "905554445566@s.whatsapp.net", Some("999000111@lid")),
                mk_dm(3, "905557778899@s.whatsapp.net", Some("10000002@lid")),
            ],
            active_chat_id: Some(1),
        };
        assert!(sanitize_account_lid_pn_state(&mut acc));
        // Colliding LID 999000111@lid is stripped from both poisoned chats and from lid_pn_map,
        // while clean 1-to-1 pair (chat 3 / 10000002@lid) stays intact.
        assert_eq!(acc.chats[0].alt_jid, None);
        assert_eq!(acc.chats[1].alt_jid, None);
        assert_eq!(acc.chats[2].alt_jid.as_deref(), Some("10000002@lid"));
        assert!(!acc.lid_pn_map.contains_key("999000111@lid"));
        assert_eq!(
            acc.lid_pn_map.get("10000002@lid").map(String::as_str),
            Some("905557778899@s.whatsapp.net")
        );
    }

    #[test]
    fn toggle_chat_favorite_and_reorder_preserves_beeper_order() {
        let mk_chat = |id: u64, ts: i64| Chat {
            id,
            wa_jid: Some(format!("9055500000{id}@s.whatsapp.net")),
            alt_jid: None,
            name: format!("Friend {id}"),
            nickname: None,
            initials: format!("F{id}"),
            phone: format!("+9055500000{id}"),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: id as u32,
            last_timestamp_secs: ts,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mut accounts = vec![Account {
            id: 1,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: String::new(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![mk_chat(1, 100), mk_chat(2, 200), mk_chat(3, 300)],
            active_chat_id: Some(1),
        }];

        assert!(toggle_favorite_in_accounts(&mut accounts, 1, 1));
        assert!(toggle_favorite_in_accounts(&mut accounts, 1, 2));
        assert!(toggle_favorite_in_accounts(&mut accounts, 1, 3));
        assert_eq!(accounts[0].chats[0].favorite_order, 1);
        assert_eq!(accounts[0].chats[1].favorite_order, 2);
        assert_eq!(accounts[0].chats[2].favorite_order, 3);

        // Move chat 3 left -> order becomes [1, 3, 2].
        assert!(move_favorite_in_accounts(&mut accounts, 1, 3, -1, Some(1)));
        let mut ordered: Vec<(u64, i64)> = accounts[0]
            .chats
            .iter()
            .filter(|c| c.favorite)
            .map(|c| (c.id, c.favorite_order))
            .collect();
        ordered.sort_by_key(|x| x.1);
        assert_eq!(
            ordered.into_iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![1, 3, 2]
        );

        // Moving past the left edge is a no-op.
        assert!(!move_favorite_in_accounts(&mut accounts, 1, 1, -1, Some(1)));

        // Unfavoriting clears both favorite flag and favorite_order.
        assert!(toggle_favorite_in_accounts(&mut accounts, 1, 3));
        assert!(!accounts[0].chats[2].favorite);
        assert_eq!(accounts[0].chats[2].favorite_order, 0);
    }

    #[test]
    fn open_unified_inbox_unifies_accounts_and_focuses_active_wa_chat() {
        let mk_chat = |id: u64, ts: i64, unread: usize, archived: bool| Chat {
            id,
            wa_jid: Some(format!("9055500001{id}@s.whatsapp.net")),
            alt_jid: None,
            name: format!("Contact {id}"),
            nickname: None,
            initials: format!("C{id}"),
            phone: format!("+9055500001{id}"),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: unread,
            typing_text: None,
            avatar_seed: id as u32,
            last_timestamp_secs: ts,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let teams = Account {
            id: 3,
            name: "Teams".to_owned(),
            initials: "TE".to_owned(),
            provider: crate::model::AccountProvider::Teams,
            teams_url: "https://teams.cloud.microsoft/".to_owned(),
            teams_auto_launch: false,
            phone: String::new(),
            color_rgb: [98, 100, 167],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: Vec::new(),
            active_chat_id: None,
        };
        let wa1 = Account {
            id: 1,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: "+905551110001".to_owned(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![mk_chat(10, 100, 0, true), mk_chat(11, 200, 0, false)],
            active_chat_id: None,
        };
        let wa2 = Account {
            id: 2,
            name: "Work".to_owned(),
            initials: "WO".to_owned(),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: "+905551110002".to_owned(),
            color_rgb: [88, 69, 216],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![mk_chat(20, 150, 2, false)],
            active_chat_id: None,
        };
        let mut statuses = HashMap::new();
        statuses.insert(2, LiveLinkStatus::LoggedOut);

        // Logged-out account 2 is skipped; account 1's active (non-archived) chat 11 is focused.
        assert_eq!(
            pick_unified_focus_account(&[teams, wa1, wa2], &statuses),
            Some((1, Some(11)))
        );
    }

    #[test]
    fn reorder_favorite_in_accounts_reorders_across_unified_accounts_and_scoped() {
        let mk_fav_chat = |id: u64, order: i64| Chat {
            id,
            wa_jid: Some(format!("9055500002{id}@s.whatsapp.net")),
            alt_jid: None,
            name: format!("Fav {id}"),
            nickname: None,
            initials: format!("F{id}"),
            phone: format!("+9055500002{id}"),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: true,
            favorite_order: order,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: id as u32,
            last_timestamp_secs: 100 + id as i64,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mk_acc = |id: u64, chats: Vec<Chat>| Account {
            id,
            name: format!("Acc {id}"),
            initials: format!("A{id}"),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: String::new(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats,
            active_chat_id: None,
        };
        let mut accounts = vec![
            mk_acc(1, vec![mk_fav_chat(10, 1), mk_fav_chat(11, 2)]),
            mk_acc(2, vec![mk_fav_chat(20, 3)]),
        ];
        // Unified reorder: move (2, 20) from index 2 to index 0
        assert!(reorder_favorite_in_accounts(&mut accounts, 2, 20, 0, None));
        let mut unified_ordered: Vec<(u64, u64, i64)> = accounts
            .iter()
            .flat_map(|a| {
                a.chats
                    .iter()
                    .map(move |c| (a.id, c.id, c.favorite_order))
            })
            .collect();
        unified_ordered.sort_by_key(|x| x.2);
        assert_eq!(
            unified_ordered,
            vec![(2, 20, 1), (1, 10, 2), (1, 11, 3)]
        );
        // Scoped reorder on account 1 only: move (1, 11) before (1, 10)
        assert!(reorder_favorite_in_accounts(&mut accounts, 1, 11, 0, Some(1)));
        assert_eq!(accounts[0].chats[1].favorite_order, 1);
        assert_eq!(accounts[0].chats[0].favorite_order, 2);
        // No-op when targeting same position
        assert!(!reorder_favorite_in_accounts(&mut accounts, 1, 11, 0, Some(1)));
    }

    #[test]
    fn focus_unified_chat_if_needed_switches_from_webapp_or_empty_account_to_active_chat() {
        let mut c = Chat {
            id: 501,
            wa_jid: Some("905550009999@s.whatsapp.net".to_owned()),
            alt_jid: None,
            name: "Alice".to_owned(),
            nickname: None,
            initials: "AL".to_owned(),
            phone: "+905550009999".to_owned(),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 1,
            typing_text: None,
            avatar_seed: 1,
            last_timestamp_secs: 1000,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        c.id = 501;

        let wa = Account {
            id: 2,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: crate::model::AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: String::new(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![c],
            active_chat_id: None,
        };
        let teams = Account {
            id: 3,
            name: "Teams".to_owned(),
            initials: "TE".to_owned(),
            provider: crate::model::AccountProvider::Teams,
            teams_url: "https://teams.cloud.microsoft/".to_owned(),
            teams_auto_launch: false,
            phone: String::new(),
            color_rgb: [98, 100, 167],
            enabled: true,
            muted: false,
            notify_sound: crate::model::NotificationTone::Default,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: Vec::new(),
            active_chat_id: None,
        };

        let mut accounts = vec![teams, wa];
        let mut active_id = 3; // Currently focused on Teams web app
        let link_statuses = HashMap::new();

        assert!(focus_unified_chat_in_accounts(
            &mut accounts,
            &mut active_id,
            &link_statuses
        ));
        assert_eq!(active_id, 2);
        assert_eq!(accounts[1].active_chat_id, Some(501));
    }

    #[test]
    fn stealth_presence_settings_deserialize_safely_from_legacy_json() {
        let defaults = AppSettings::default();
        assert!(!defaults.hide_my_online_status);
        assert!(defaults.keep_seeing_others_last_seen);

        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy JSON deserialize");
        assert!(!legacy.hide_my_online_status);
        assert!(legacy.keep_seeing_others_last_seen);

        let custom: AppSettings = serde_json::from_str(
            r#"{"hide_my_online_status": true, "keep_seeing_others_last_seen": true}"#,
        )
        .expect("custom stealth presence deserialize");
        assert!(custom.hide_my_online_status);
        assert!(custom.keep_seeing_others_last_seen);
    }

    fn mk_test_spec(kind: MediaKind) -> MediaDownloadSpec {
        MediaDownloadSpec {
            direct_path: "/v/t62.7118-24/test".to_owned(),
            media_key: vec![1u8; 32],
            file_sha256: vec![2u8; 32],
            file_enc_sha256: vec![3u8; 32],
            file_length: 1024,
            kind,
            mimetype: "image/jpeg".to_owned(),
            filename: None,
        }
    }

    #[test]
    fn auto_download_gate_enforces_connection_kind_cap_dedup_and_cooldown() {
        let now = Instant::now();
        let img_spec = mk_test_spec(MediaKind::Image);
        let stk_spec = mk_test_spec(MediaKind::Sticker);
        let vid_spec = mk_test_spec(MediaKind::Video);
        let doc_spec = mk_test_spec(MediaKind::Document);

        let mut inflight = HashSet::new();
        let mut failed_at = HashMap::new();

        assert!(should_queue_auto_download(
            true, 1, "WID1", &img_spec, &inflight, &failed_at, now
        ));
        assert!(should_queue_auto_download(
            true, 1, "WID1", &stk_spec, &inflight, &failed_at, now
        ));
        assert!(!should_queue_auto_download(
            false, 1, "WID1", &img_spec, &inflight, &failed_at, now
        ));
        assert!(!should_queue_auto_download(
            true, 1, "", &img_spec, &inflight, &failed_at, now
        ));
        assert!(!should_queue_auto_download(
            true, 1, "WID1", &vid_spec, &inflight, &failed_at, now
        ));
        assert!(!should_queue_auto_download(
            true, 1, "WID1", &doc_spec, &inflight, &failed_at, now
        ));

        inflight.insert((1, "WID1".to_owned()));
        assert!(!should_queue_auto_download(
            true, 1, "WID1", &img_spec, &inflight, &failed_at, now
        ));
        for i in 2..=10 {
            inflight.insert((1, format!("WID{i}")));
        }
        assert!(!should_queue_auto_download(
            true, 1, "WID11", &img_spec, &inflight, &failed_at, now
        ));

        inflight.clear();
        failed_at.insert((1, "WID_FAIL".to_owned()), (now, 1));
        assert!(!should_queue_auto_download(
            true,
            1,
            "WID_FAIL",
            &img_spec,
            &inflight,
            &failed_at,
            now + std::time::Duration::from_secs(15)
        ));
        assert!(should_queue_auto_download(
            true,
            1,
            "WID_FAIL",
            &img_spec,
            &inflight,
            &failed_at,
            now + std::time::Duration::from_secs(21)
        ));
        // Second failure stops auto-retrying until a manual tap clears failed_at.
        failed_at.insert((1, "WID_FAIL".to_owned()), (now, 2));
        assert!(!should_queue_auto_download(
            true,
            1,
            "WID_FAIL",
            &img_spec,
            &inflight,
            &failed_at,
            now + std::time::Duration::from_secs(3600)
        ));
    }

    #[test]
    fn media_backfill_and_outgoing_echo_preserve_media_spec_and_clear_stale_cache() {
        let missing_path = std::env::temp_dir().join("onyxhub_nonexistent_photo_9991.jpg");
        let _ = std::fs::remove_file(&missing_path);
        let recovered_path = std::env::temp_dir().join("onyxhub_recovered_photo_9991.jpg");
        std::fs::write(&recovered_path, b"stub-jpeg").expect("write temp file");
        let recovered_str = recovered_path.to_string_lossy().into_owned();
        let stale_str = missing_path.to_string_lossy().into_owned();

        let mut msg = mk_msg(42, 1_700_000_000);
        msg.media_path = Some(stale_str.clone());
        let spec = mk_test_spec(MediaKind::Image);

        let mut media_textures = HashMap::from([(stale_str.clone(), None)]);
        let mut media_lru = HashMap::from([(stale_str.clone(), 1u64)]);
        let mut img_inflight = HashSet::from([(false, stale_str.clone())]);
        let mut conv_row_heights = HashMap::from([(42u64, 96.0_f32)]);

        let changed = backfill_and_invalidate_media(
            &mut msg,
            Some(&spec),
            Some(&recovered_str),
            &mut media_textures,
            &mut media_lru,
            &mut img_inflight,
            &mut conv_row_heights,
        );
        assert!(changed);
        assert!(msg.media_spec.is_some());
        assert_eq!(msg.media_path.as_deref(), Some(recovered_str.as_str()));
        assert!(!media_textures.contains_key(&stale_str));
        assert!(!media_lru.contains_key(&stale_str));
        assert!(!img_inflight.contains(&(false, stale_str.clone())));
        assert!(!conv_row_heights.contains_key(&42));

        // Outgoing echo dedup populates media_spec while keeping valid local photo file
        let mut local_dup = mk_msg(43, 1_700_000_010);
        local_dup.outgoing = true;
        local_dup.media_path = Some(recovered_str.clone());
        local_dup.media_spec = None;
        let lid_map = HashMap::new();
        apply_outgoing_echo_metadata(
            &mut local_dup,
            "WA_ECHO_43",
            1_700_000_012,
            None,
            false,
            None,
            "905551112233",
            &lid_map,
            Some(&spec),
            Some(&stale_str),
            &mut media_textures,
            &mut media_lru,
            &mut img_inflight,
            &mut conv_row_heights,
        );
        assert_eq!(local_dup.wa_id.as_deref(), Some("WA_ECHO_43"));
        assert!(local_dup.media_spec.is_some());
        assert_eq!(
            local_dup.media_path.as_deref(),
            Some(recovered_str.as_str())
        );

        let _ = std::fs::remove_file(&recovered_path);
    }

    #[test]
    fn collect_synced_contacts_dedups_lid_pn_excludes_non_dms_and_sorts() {
        let existing_dm = Chat {
            id: 77,
            wa_jid: Some("100000001@lid".to_owned()),
            alt_jid: Some("905551112233@s.whatsapp.net".to_owned()),
            name: "+905551112233".to_owned(),
            nickname: None,
            initials: "90".to_owned(),
            phone: "+905551112233".to_owned(),
            subtitle: "WhatsApp".to_owned(),
            about: None,
            presence_text: None,
            participant_count: None,
            participants: Vec::new(),
            participant_entries: Vec::new(),
            avatar_path: None,
            is_business: false,
            is_group: false,
            pinned: false,
            muted: false,
            muted_until_secs: None,
            archived: false,
            favorite: false,
            favorite_order: 0,
            notes: String::new(),
            folders: Vec::new(),
            pinned_message_id: None,
            custom_wallpaper_path: None,
            disappearing_secs: 0,
            notify_sound: None,
            read_receipt_mode: crate::model::ReadReceiptMode::Default,
            unread_count: 0,
            typing_text: None,
            avatar_seed: 1,
            last_timestamp_secs: 100,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mut group_chat = existing_dm.clone();
        group_chat.id = 88;
        group_chat.wa_jid = Some("120363000000111@g.us".to_owned());
        group_chat.alt_jid = None;
        group_chat.is_group = true;
        group_chat.name = "Team Group".to_owned();

        let acc = Account {
            id: 1,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            phone: "+905550000000".to_owned(),
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::from([
                ("905551112233@s.whatsapp.net".to_owned(), "Zeynep Kaya".to_owned()),
                ("100000001@lid".to_owned(), "+905551112233".to_owned()),
                ("905559998877@s.whatsapp.net".to_owned(), "Ahmet Yilmaz".to_owned()),
                ("120363000000111@g.us".to_owned(), "Group Ignored".to_owned()),
                ("12345@newsletter".to_owned(), "Newsletter Ignored".to_owned()),
                ("status@broadcast".to_owned(), "Status Ignored".to_owned()),
            ]),
            lid_pn_map: HashMap::from([(
                "100000001@lid".to_owned(),
                "905551112233@s.whatsapp.net".to_owned(),
            )]),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: vec![existing_dm, group_chat],
            active_chat_id: Some(77),
        };

        let contacts = collect_synced_contacts(&acc);
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[0].name, "Ahmet Yilmaz");
        assert_eq!(contacts[0].jid, "905559998877@s.whatsapp.net");
        assert_eq!(contacts[0].existing_chat_id, None);

        assert_eq!(contacts[1].name, "Zeynep Kaya");
        assert_eq!(contacts[1].jid, "905551112233@s.whatsapp.net");
        assert_eq!(contacts[1].existing_chat_id, Some(77));

        let hits = search_synced_contacts(&[acc], Some(1), "ahmet", &HashSet::new(), 12);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Ahmet Yilmaz");
    }

    #[test]
    fn history_fetch_outcomes_continue_on_new_messages_and_exhaust_on_empty_page() {
        let mut meta: HashMap<(u64, String), HistoryFetchState> = HashMap::new();
        let jid = "905551112233@s.whatsapp.net".to_owned();
        meta.insert(
            (1, jid.clone()),
            HistoryFetchState {
                inflight_since: Some(Instant::now()),
                last_attempt_at: Some(Instant::now()),
                prev_msg_count: 80,
                auto_continue: true,
                exhausted: false,
                pages_loaded: 0,
            },
        );

        let cont = resolve_history_fetch_outcomes(
            &mut meta,
            1,
            vec![(jid.clone(), None, Some(jid.clone()), 42, 100)],
        );
        assert_eq!(cont, vec![(1, 42)]);
        let st = meta.get(&(1, jid.clone())).expect("state exists");
        assert!(st.inflight_since.is_none());
        assert!(st.last_attempt_at.is_none());
        assert!(!st.exhausted);
        assert_eq!(st.pages_loaded, 1);

        // Next fetch returns 0 new messages -> marks exhausted and stops auto_continue
        meta.get_mut(&(1, jid.clone())).unwrap().inflight_since = Some(Instant::now());
        let cont2 = resolve_history_fetch_outcomes(
            &mut meta,
            1,
            vec![(jid.clone(), None, Some(jid.clone()), 42, 0)],
        );
        assert!(cont2.is_empty());
        let st2 = meta.get(&(1, jid)).expect("state exists");
        assert!(st2.exhausted);
        assert!(!st2.auto_continue);
    }

    #[test]
    fn history_fetch_cooldown_blocks_non_force_retry_while_allowing_force() {
        let now = Instant::now();
        let failed = HistoryFetchState {
            inflight_since: None,
            last_attempt_at: Some(now),
            prev_msg_count: 10,
            auto_continue: false,
            exhausted: false,
            pages_loaded: 0,
        };
        assert!(!can_start_history_fetch(&failed, false, now + Duration::from_secs(5)));
        assert!(can_start_history_fetch(&failed, true, now + Duration::from_secs(5)));
        assert!(can_start_history_fetch(&failed, false, now + Duration::from_secs(21)));
    }

    #[test]
    fn resolve_download_dir_handles_empty_and_tilde_safely() {
        let empty = crate::model::resolve_download_dir("   ");
        assert!(empty.ends_with("downloads"));
        let tilde = crate::model::resolve_download_dir("~/Downloads/OnyxHub");
        assert!(!tilde.to_string_lossy().starts_with("~/"));
        let abs = crate::model::resolve_download_dir("/tmp/onyxhub-dl");
        assert_eq!(abs, std::path::PathBuf::from("/tmp/onyxhub-dl"));
    }

    #[test]
    fn app_lock_pin_hashing_and_verification_work() {
        let hashed = crate::model::hash_app_lock_pin("4829");
        assert!(hashed.starts_with("pbkdf2$"));
        assert!(!hashed.contains("4829"));
        assert!(crate::model::verify_app_lock_pin(&hashed, "4829"));
        assert!(!crate::model::verify_app_lock_pin(&hashed, "1234"));
        // Legacy plaintext fallback still verifies
        assert!(crate::model::verify_app_lock_pin("1234", "1234"));
        assert!(!crate::model::verify_app_lock_pin("1234", "9999"));
    }
}
