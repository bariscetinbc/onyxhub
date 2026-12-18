use std::collections::HashMap;

use chrono::Local;
use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::theme::{AccentPreset, BubbleStyle, ThemeMode};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainView {
    #[default]
    Chats,
    Calls,
    AccountsGrid,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MobileTab {
    #[default]
    Inbox,
    Starred,
    Networks,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatFilter {
    #[default]
    All,
    Unread,
    Private,
    Favorites,
    Groups,
    Starred,
    Drafts,
    Archived,
}

impl ChatFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Unread => "Unread",
            Self::Private => "Private",
            Self::Favorites => "Favorites",
            Self::Groups => "Groups",
            Self::Starred => "Starred",
            Self::Drafts => "Drafts",
            Self::Archived => "Archived",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Accounts,
    Appearance,
    Notifications,
    SystemTray,
    PrivacyDownloads,
    DiagnosticsAbout,
}

impl SettingsSection {
    pub fn all() -> &'static [Self] {
        &[
            Self::Accounts,
            Self::Appearance,
            Self::Notifications,
            Self::SystemTray,
            Self::PrivacyDownloads,
            Self::DiagnosticsAbout,
        ]
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Accounts => "Accounts",
            Self::Appearance => "Appearance",
            Self::Notifications => "Notifications",
            Self::SystemTray => "System & Tray",
            Self::PrivacyDownloads => "Privacy & Downloads",
            Self::DiagnosticsAbout => "About & Diagnostics",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Accounts => "Manage isolated profiles, colors, mute state, and active sessions.",
            Self::Appearance => {
                "Obsidian dark depth, bubbles, sidebar, zoom, and floating monitor."
            }
            Self::Notifications => "Desktop alerts, previews, sound, and quiet hours.",
            Self::SystemTray => "System tray icon and background execution when closed.",
            Self::PrivacyDownloads => "App lock passcode, read receipts, and download folder.",
            Self::DiagnosticsAbout => {
                "App version, shortcuts, GitHub updates, and live activity logs."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FloatingPanelMode {
    #[default]
    Always,
    WhenHidden,
    OnDemand,
}

impl FloatingPanelMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always visible",
            Self::WhenHidden => "When main window is hidden",
            Self::OnDemand => "On demand only",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickReplySnippet {
    pub shortcut: String,
    pub text: String,
}

fn default_quick_replies() -> Vec<QuickReplySnippet> {
    vec![
        QuickReplySnippet {
            shortcut: "brb".to_owned(),
            text: "Be right back in a few minutes!".to_owned(),
        },
        QuickReplySnippet {
            shortcut: "call".to_owned(),
            text: "Can we jump on a quick call?".to_owned(),
        },
        QuickReplySnippet {
            shortcut: "thanks".to_owned(),
            text: "Thanks so much! 🙏".to_owned(),
        },
        QuickReplySnippet {
            shortcut: "omw".to_owned(),
            text: "On my way! 🚀".to_owned(),
        },
    ]
}

fn default_font_size_px() -> f32 {
    13.5
}

fn default_wallpaper_dim() -> f32 {
    0.72
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // Appearance
    pub theme: ThemeMode,
    pub accent: AccentPreset,
    pub darkness_depth: f32,
    pub bubble_style: BubbleStyle,
    pub show_chat_doodle: bool,
    #[serde(default)]
    pub custom_wallpaper_path: Option<String>,
    #[serde(default = "default_wallpaper_dim")]
    pub wallpaper_dim: f32,
    #[serde(default = "default_font_size_px")]
    pub font_size_px: f32,
    pub compact_density: bool,
    pub show_account_rail: bool,
    pub show_chat_sidebar: bool,
    pub show_menu_bar: bool,
    #[serde(default = "default_true")]
    pub integrated_account_selector: bool,
    pub zoom_percent: u16,

    // Floating Monitoring Panel
    pub floating_panel_enabled: bool,
    pub floating_panel_mode: FloatingPanelMode,
    pub floating_panel_on_top: bool,
    pub floating_panel_lock_pos: bool,

    // Notifications
    pub notifications_enabled: bool,
    pub notify_show_name: bool,
    pub notify_show_preview: bool,
    pub notify_hide_when_locked: bool,
    pub notification_sound: bool,
    #[serde(default = "default_true")]
    pub send_message_sound: bool,
    #[serde(default = "default_true")]
    pub incoming_chat_sound: bool,
    pub global_mute: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: String,
    pub quiet_hours_end: String,

    // System & Tray
    pub close_to_tray: bool,
    pub show_tray_icon: bool,
    #[serde(default)]
    pub start_on_login: bool,

    // Privacy & Downloads
    pub download_folder: String,
    pub webview_proxy_url: String,
    #[serde(default)]
    pub custom_web_css: String,
    pub app_lock_enabled: bool,
    pub app_lock_pin: String,
    pub app_lock_timeout_mins: u32,
    pub privacy_blur: bool,
    pub send_read_receipts: bool,
    #[serde(default = "default_true")]
    pub keep_receiving_read_receipts: bool,
    #[serde(default)]
    pub hide_my_online_status: bool,
    #[serde(default = "default_true")]
    pub keep_seeing_others_last_seen: bool,

    // Composer Quick Replies & Custom Chat Folders
    pub quick_replies: Vec<QuickReplySnippet>,
    pub custom_folders: Vec<String>,

    // v2.0 Voice Transcription & Translation
    #[serde(default = "default_translate_lang")]
    pub translate_target_lang: String,
    #[serde(default)]
    pub whisper_api_url: String,
    #[serde(default)]
    pub whisper_api_key: String,

    // Emoji, Notifications & Mobile Chat UX
    #[serde(default = "default_enter_to_send")]
    pub enter_to_send: bool,
    #[serde(default)]
    pub mute_groups_only: bool,
    #[serde(default)]
    pub recent_emojis: Vec<String>,
    #[serde(default = "default_true")]
    pub double_click_to_reply: bool,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default = "default_true")]
    pub unified_chat: bool,
    #[serde(default)]
    pub run_in_background: bool,
    #[serde(default)]
    pub bg_permission_dismissed: bool,
    #[serde(default)]
    pub battery_opt_banner_dismissed: bool,
    #[serde(default)]
    pub biometric_unlock_enabled: bool,
    #[serde(default)]
    pub away_reply_enabled: bool,
    #[serde(default = "default_true")]
    pub away_reply_only_quiet_hours: bool,
    #[serde(default = "default_away_reply_message")]
    pub away_reply_message: String,
    #[serde(default = "default_true")]
    pub merge_unified_contacts: bool,
}

fn default_translate_lang() -> String {
    "en".to_owned()
}

fn default_enter_to_send() -> bool {
    !cfg!(target_os = "android")
}

fn default_true() -> bool {
    true
}

fn default_away_reply_message() -> String {
    "I'm currently away and will reply as soon as I'm back.".to_owned()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Obsidian,
            accent: AccentPreset::Emerald,
            darkness_depth: 0.72,
            bubble_style: BubbleStyle::Classic,
            show_chat_doodle: true,
            custom_wallpaper_path: None,
            wallpaper_dim: 0.72,
            font_size_px: 13.5,
            compact_density: false,
            show_account_rail: true,
            show_chat_sidebar: true,
            show_menu_bar: false,
            integrated_account_selector: true,
            zoom_percent: 100,

            floating_panel_enabled: true,
            floating_panel_mode: FloatingPanelMode::OnDemand,
            floating_panel_on_top: true,
            floating_panel_lock_pos: false,

            notifications_enabled: true,
            notify_show_name: true,
            notify_show_preview: true,
            notify_hide_when_locked: true,
            notification_sound: true,
            send_message_sound: true,
            incoming_chat_sound: true,
            global_mute: false,
            quiet_hours_enabled: false,
            quiet_hours_start: "23:00".to_owned(),
            quiet_hours_end: "07:30".to_owned(),

            close_to_tray: false,
            show_tray_icon: true,
            start_on_login: false,

            download_folder: "~/Downloads/OnyxHub".to_owned(),
            webview_proxy_url: String::new(),
            custom_web_css: String::new(),
            app_lock_enabled: false,
            app_lock_pin: "1234".to_owned(),
            app_lock_timeout_mins: 0,
            privacy_blur: false,
            send_read_receipts: true,
            keep_receiving_read_receipts: true,
            hide_my_online_status: false,
            keep_seeing_others_last_seen: true,

            quick_replies: default_quick_replies(),
            custom_folders: Vec::new(),

            translate_target_lang: default_translate_lang(),
            whisper_api_url: String::new(),
            whisper_api_key: String::new(),

            enter_to_send: default_enter_to_send(),
            mute_groups_only: false,
            recent_emojis: Vec::new(),
            double_click_to_reply: true,
            reduce_motion: false,
            unified_chat: true,
            run_in_background: false,
            bg_permission_dismissed: false,
            battery_opt_banner_dismissed: false,
            biometric_unlock_enabled: false,
            away_reply_enabled: false,
            away_reply_only_quiet_hours: true,
            away_reply_message: default_away_reply_message(),
            merge_unified_contacts: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeliveryStatus {
    Pending,
    Sent,
    Delivered,
    Read,
    Played,
}

impl DeliveryStatus {
    pub fn rank(self) -> u8 {
        match self {
            Self::Pending => 0,
            Self::Sent => 1,
            Self::Delivered => 2,
            Self::Read => 3,
            Self::Played => 4,
        }
    }

    /// Monotonically advances message delivery state (`Pending -> Sent -> Delivered -> Read -> Played`)
    /// so out-of-order multi-device receipts never downgrade blue ticks back to grey.
    pub fn advance(self, next: Self) -> Self {
        if next.rank() > self.rank() {
            next
        } else {
            self
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Sending…",
            Self::Sent => "Sent",
            Self::Delivered => "Delivered",
            Self::Read => "Read",
            Self::Played => "Played",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadReceiptMode {
    #[default]
    Default,
    AlwaysSend,
    NeverSend,
}

impl ReadReceiptMode {
    pub fn should_send(self, global_enabled: bool) -> bool {
        match self {
            Self::Default => global_enabled,
            Self::AlwaysSend => true,
            Self::NeverSend => false,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::AlwaysSend => "Blue ticks",
            Self::NeverSend => "Gray only",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocAttachment {
    pub filename: String,
    pub meta: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceNote {
    pub duration_secs: u32,
    pub bars: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuotedReply {
    pub author: String,
    pub preview: String,
    pub accent_seed: u32,
    #[serde(default)]
    pub wa_id: Option<String>,
    #[serde(default)]
    pub participant: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Document,
    Sticker,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaDownloadSpec {
    pub direct_path: String,
    pub media_key: Vec<u8>,
    pub file_sha256: Vec<u8>,
    pub file_enc_sha256: Vec<u8>,
    pub file_length: u64,
    pub kind: MediaKind,
    #[serde(default)]
    pub mimetype: String,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedLocation {
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedContact {
    pub name: String,
    #[serde(default)]
    pub phone: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedPoll {
    pub question: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub selectable_count: u32,
    #[serde(default)]
    pub secret: Vec<u8>,
    #[serde(default)]
    pub creator_jid: Option<String>,
    #[serde(default)]
    pub votes: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub my_votes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StatusUpdate {
    pub id: String,
    pub sender_jid: String,
    pub sender_name: String,
    pub timestamp_secs: i64,
    pub timestamp: String,
    pub text: String,
    #[serde(default)]
    pub bg_argb: Option<u32>,
    #[serde(default)]
    pub media_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: u64,
    #[serde(default)]
    pub wa_id: Option<String>,
    pub sender: String,
    #[serde(default)]
    pub sender_jid: Option<String>,
    pub outgoing: bool,
    #[serde(default)]
    pub timestamp_secs: i64,
    pub timestamp: String,
    #[serde(default)]
    pub date_header: Option<String>,
    pub body: String,
    pub status: DeliveryStatus,
    pub edited: bool,
    pub starred: bool,
    pub reply_to: Option<QuotedReply>,
    pub attachment: Option<DocAttachment>,
    pub voice_note: Option<VoiceNote>,
    #[serde(default)]
    pub media_caption: Option<String>,
    #[serde(default)]
    pub media_path: Option<String>,
    #[serde(default)]
    pub media_spec: Option<MediaDownloadSpec>,
    #[serde(default)]
    pub location: Option<SharedLocation>,
    #[serde(default)]
    pub contact_card: Option<SharedContact>,
    #[serde(default)]
    pub poll: Option<SharedPoll>,
    #[serde(default)]
    pub delivered_by: Vec<String>,
    #[serde(default)]
    pub read_by: Vec<String>,
    #[serde(default)]
    pub played_by: Vec<String>,
    #[serde(default)]
    pub delivered_at: HashMap<String, i64>,
    #[serde(default)]
    pub read_at: HashMap<String, i64>,
    #[serde(default)]
    pub played_at: HashMap<String, i64>,
    #[serde(default)]
    pub direct_delivered_at: Option<i64>,
    #[serde(default)]
    pub direct_read_at: Option<i64>,
    #[serde(default)]
    pub direct_played_at: Option<i64>,
    pub reactions: Vec<String>,
    #[serde(default)]
    pub voice_transcript: Option<String>,
    #[serde(default)]
    pub translated_body: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupMember {
    pub jid: String,
    #[serde(default)]
    pub phone_jid: Option<String>,
    #[serde(default)]
    pub lid_jid: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub is_admin: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chat {
    pub id: u64,
    #[serde(default)]
    pub wa_jid: Option<String>,
    #[serde(default)]
    pub alt_jid: Option<String>,
    pub name: String,
    #[serde(default)]
    pub nickname: Option<String>,
    pub initials: String,
    pub phone: String,
    pub subtitle: String,
    #[serde(default)]
    pub about: Option<String>,
    #[serde(default)]
    pub presence_text: Option<String>,
    #[serde(default)]
    pub participant_count: Option<u32>,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub participant_entries: Vec<GroupMember>,
    #[serde(default)]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub is_business: bool,
    pub is_group: bool,
    pub pinned: bool,
    pub muted: bool,
    #[serde(default)]
    pub muted_until_secs: Option<i64>,
    pub archived: bool,
    pub favorite: bool,
    #[serde(default)]
    pub favorite_order: i64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub pinned_message_id: Option<u64>,
    #[serde(default)]
    pub custom_wallpaper_path: Option<String>,
    #[serde(default)]
    pub disappearing_secs: u32,
    #[serde(default)]
    pub notify_sound: Option<NotificationTone>,
    #[serde(default)]
    pub read_receipt_mode: ReadReceiptMode,
    pub unread_count: usize,
    pub typing_text: Option<String>,
    pub avatar_seed: u32,
    #[serde(default)]
    pub last_timestamp_secs: i64,
    pub last_time: String,
    pub messages: Vec<Message>,
    pub draft: String,
}

impl Chat {
    /// Returns the user-set local nickname if present, otherwise the contact/group name.
    pub fn display_name(&self) -> &str {
        self.nickname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.name)
    }

    pub fn last_preview(&self) -> String {
        if let Some(t) = &self.typing_text {
            return t.clone();
        }
        match self.messages.last() {
            Some(m) => {
                if !m.body.is_empty() {
                    if self.is_group && !m.outgoing {
                        format!("{}: {}", m.sender, m.body)
                    } else {
                        m.body.clone()
                    }
                } else if let Some(att) = &m.attachment {
                    format!("File: {}", att.filename)
                } else if let Some(vn) = &m.voice_note {
                    format!(
                        "Voice message ({}:{:02})",
                        vn.duration_secs / 60,
                        vn.duration_secs % 60
                    )
                } else {
                    String::new()
                }
            }
            None => "Start a conversation".to_owned(),
        }
    }

    pub fn last_outgoing_status(&self) -> Option<DeliveryStatus> {
        self.messages
            .last()
            .filter(|m| m.outgoing)
            .map(|m| m.status)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountProvider {
    #[default]
    WhatsApp,
    Teams,
    Telegram,
    Discord,
    Slack,
    Messenger,
    Instagram,
    GoogleMessages,
    AppleMessages,
    GoogleChat,
    Element,
    CustomWeb,
}

impl AccountProvider {
    pub fn all() -> &'static [Self] {
        &[
            Self::WhatsApp,
            Self::Teams,
            Self::Telegram,
            Self::Discord,
            Self::Slack,
            Self::Messenger,
            Self::Instagram,
            Self::GoogleMessages,
            Self::AppleMessages,
            Self::GoogleChat,
            Self::Element,
            Self::CustomWeb,
        ]
    }

    pub fn is_web_app(self) -> bool {
        !matches!(self, Self::WhatsApp)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Teams => "Microsoft Teams",
            Self::Telegram => "Telegram",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Messenger => "Messenger",
            Self::Instagram => "Instagram DMs",
            Self::GoogleMessages => "Google Messages",
            Self::AppleMessages => "Apple Messages",
            Self::GoogleChat => "Google Chat",
            Self::Element => "Element (Matrix)",
            Self::CustomWeb => "Custom Web App",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Teams => "Teams",
            Self::Telegram => "Telegram",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Messenger => "Messenger",
            Self::Instagram => "Instagram",
            Self::GoogleMessages => "Messages",
            Self::AppleMessages => "iMessage",
            Self::GoogleChat => "GChat",
            Self::Element => "Element",
            Self::CustomWeb => "Web App",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::WhatsApp => "Native live client",
            Self::Teams => "Work chat & meetings",
            Self::Telegram => "Fast cloud chats",
            Self::Discord => "Servers & voice",
            Self::Slack => "Team channels",
            Self::Messenger => "Facebook chats",
            Self::Instagram => "Direct inbox",
            Self::GoogleMessages => "Phone SMS & RCS",
            Self::AppleMessages => "iMessage via Mac bridge",
            Self::GoogleChat => "Google Workspace chats",
            Self::Element => "Decentralized Matrix chat",
            Self::CustomWeb => "Any web messenger",
        }
    }

    pub fn default_url(self) -> &'static str {
        match self {
            Self::WhatsApp => "",
            Self::Teams => "https://teams.cloud.microsoft/",
            Self::Telegram => "https://web.telegram.org/a/",
            Self::Discord => "https://discord.com/app",
            Self::Slack => "https://app.slack.com/client",
            Self::Messenger => "https://www.messenger.com/",
            Self::Instagram => "https://www.instagram.com/direct/inbox/",
            Self::GoogleMessages => "https://messages.google.com/web",
            Self::AppleMessages => "https://chat.beeper.com/",
            Self::GoogleChat => "https://chat.google.com/",
            Self::Element => "https://app.element.io/",
            Self::CustomWeb => "https://",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            Self::WhatsApp => "Not linked",
            Self::Teams => "teams.cloud.microsoft",
            Self::Telegram => "web.telegram.org",
            Self::Discord => "discord.com",
            Self::Slack => "app.slack.com",
            Self::Messenger => "messenger.com",
            Self::Instagram => "instagram.com",
            Self::GoogleMessages => "messages.google.com",
            Self::AppleMessages => "BlueBubbles / Beeper bridge",
            Self::GoogleChat => "chat.google.com",
            Self::Element => "app.element.io",
            Self::CustomWeb => "Custom web app",
        }
    }

    pub fn brand_rgb(self) -> [u8; 3] {
        match self {
            Self::WhatsApp => [0x22, 0xc5, 0x5e],
            Self::Teams => [0x62, 0x64, 0xa7],
            Self::Telegram => [0x29, 0xa9, 0xeb],
            Self::Discord => [0x58, 0x65, 0xf2],
            Self::Slack => [0x61, 0x1f, 0x69],
            Self::Messenger => [0x00, 0x84, 0xff],
            Self::Instagram => [0xe1, 0x30, 0x6c],
            Self::GoogleMessages => [0x1a, 0x73, 0xe8],
            Self::AppleMessages => [0x34, 0xc7, 0x59],
            Self::GoogleChat => [0x00, 0xac, 0x47],
            Self::Element => [0x0d, 0xbd, 0x8b],
            Self::CustomWeb => [0x00, 0xa8, 0x84],
        }
    }

    pub fn name_hint(self) -> &'static str {
        match self {
            Self::WhatsApp => "e.g., Personal, Work, Support",
            Self::Teams => "e.g., Work Teams, School Teams",
            Self::Telegram => "e.g., Personal Telegram, Dev Group",
            Self::Discord => "e.g., Gaming, Community",
            Self::Slack => "e.g., Acme Corp, Engineering",
            Self::Messenger => "e.g., Family Messenger",
            Self::Instagram => "e.g., Brand Inbox, Personal IG",
            Self::GoogleMessages => "e.g., Pixel SMS",
            Self::AppleMessages => "e.g., iMessage (Mac Bridge)",
            Self::GoogleChat => "e.g., Work Google Chat",
            Self::Element => "e.g., Matrix, Open Source",
            Self::CustomWeb => "e.g., Matrix, Mattermost, Google Chat",
        }
    }
}

pub fn default_teams_url() -> String {
    "https://teams.cloud.microsoft/".to_owned()
}

static ANDROID_DATA_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_android_data_dir(dir: std::path::PathBuf) {
    let _ = ANDROID_DATA_DIR.set(dir);
}

/// Cross-platform user config directory (`obsidian-chat` subfolder).
/// - Android: `AndroidApp::internal_data_path()/obsidian-chat`
/// - Linux/BSD: `$XDG_CONFIG_HOME/obsidian-chat` or `$HOME/.config/obsidian-chat`
/// - macOS: `$HOME/Library/Application Support/obsidian-chat`
/// - Windows: `%APPDATA%\obsidian-chat` or `%LOCALAPPDATA%\obsidian-chat`
pub fn app_data_dir() -> std::path::PathBuf {
    if let Some(android_dir) = ANDROID_DATA_DIR.get() {
        return android_dir.join("obsidian-chat");
    }

    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| {
            std::path::PathBuf::from(h)
                .join("Library")
                .join("Application Support")
        })
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    base.join("obsidian-chat")
}

/// Resolves a user-configured download folder safely across desktop and Android.
/// Falls back to `app_data_dir()/downloads` when empty or when `~/` cannot be expanded
/// (e.g. Android where `HOME` is unset and relative paths point into read-only `/`).
pub fn resolve_download_dir(raw: &str) -> std::path::PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return app_data_dir().join("downloads");
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return std::path::PathBuf::from(home).join(rest);
        }
        return app_data_dir().join("downloads");
    }
    let candidate = std::path::PathBuf::from(trimmed);
    if cfg!(target_os = "android") && !candidate.is_absolute() {
        return app_data_dir().join("downloads");
    }
    candidate
}

/// Creates a directory (and parents) with owner-only `0o700` permissions on Unix.
pub fn ensure_private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Atomically creates/writes a private file with `0o600` permissions BEFORE writing bytes
/// on Unix (preventing any world-readable window) and fsyncs before returning.
pub fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    let _ = file.sync_all();
    Ok(())
}

/// Hashes an App Lock PIN with a random 16-byte salt using PBKDF2-HMAC-SHA256
/// so the passcode is never stored in plain text inside `state.json`.
pub fn hash_app_lock_pin(pin: &str) -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    let clean = pin.trim();
    if clean.is_empty() {
        return String::new();
    }
    if clean.starts_with("pbkdf2$") {
        return clean.to_owned();
    }
    let mut salt = [0u8; 16];
    let rng = SystemRandom::new();
    let _ = rng.fill(&mut salt);
    let mut out = [0u8; 32];
    let iters = std::num::NonZeroU32::MIN.saturating_add(199_999);
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        &salt,
        clean.as_bytes(),
        &mut out,
    );
    format!("pbkdf2${}${}", hex_encode(&salt), hex_encode(&out))
}

/// Verifies a user-entered App Lock PIN against either a hashed (`pbkdf2$...`)
/// or legacy plaintext stored PIN using constant-time comparison.
pub fn verify_app_lock_pin(stored: &str, entered: &str) -> bool {
    let stored = stored.trim();
    if stored.is_empty() {
        return true;
    }
    if let Some(rest) = stored.strip_prefix("pbkdf2$") {
        let Some((salt_hex, hash_hex)) = rest.split_once('$') else {
            return false;
        };
        let (Some(salt), Some(expected)) = (hex_decode(salt_hex), hex_decode(hash_hex)) else {
            return false;
        };
        if expected.len() != 32 {
            return false;
        }
        let iters = std::num::NonZeroU32::MIN.saturating_add(199_999);
        return ring::pbkdf2::verify(
            ring::pbkdf2::PBKDF2_HMAC_SHA256,
            iters,
            &salt,
            entered.trim().as_bytes(),
            &expected,
        )
        .is_ok();
    }
    // Legacy plaintext fallback (constant-time length+byte check)
    let a = stored.as_bytes();
    let b = entered.trim().as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn hex_decode(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationTone {
    #[default]
    Default,
    Chime,
    Ping,
    Soft,
    Silent,
}

impl NotificationTone {
    pub fn all() -> &'static [Self] {
        &[
            Self::Default,
            Self::Chime,
            Self::Ping,
            Self::Soft,
            Self::Silent,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Chime => "Chime",
            Self::Ping => "Ping",
            Self::Soft => "Soft",
            Self::Silent => "Silent",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub id: u64,
    #[serde(default)]
    pub provider: AccountProvider,
    pub name: String,
    pub initials: String,
    pub phone: String,
    #[serde(default = "default_teams_url")]
    pub teams_url: String,
    #[serde(default)]
    pub teams_auto_launch: bool,
    pub color_rgb: [u8; 3],
    pub enabled: bool,
    pub muted: bool,
    #[serde(default)]
    pub notify_sound: NotificationTone,
    #[serde(default)]
    pub live_synced: bool,
    #[serde(default)]
    pub contact_names: HashMap<String, String>,
    #[serde(default)]
    pub lid_pn_map: HashMap<String, String>,
    #[serde(default)]
    pub saved_stickers: Vec<String>,
    #[serde(default)]
    pub status_updates: Vec<StatusUpdate>,
    pub chats: Vec<Chat>,
    pub active_chat_id: Option<u64>,
}

impl Account {
    pub fn color(&self) -> Color32 {
        Color32::from_rgb(self.color_rgb[0], self.color_rgb[1], self.color_rgb[2])
    }

    pub fn unread_total(&self) -> usize {
        if !self.enabled {
            return 0;
        }
        self.chats
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.unread_count)
            .sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: u64,
    pub filename: String,
    pub size_label: String,
    pub account_name: String,
    pub saved_path: String,
    pub timestamp: String,
    pub completed: bool,
}

#[derive(Clone, Debug)]
pub struct ToastNotification {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub account_name: String,
    pub created_at: f64,
    pub reply_target: Option<(u64, u64)>,
    pub reply_draft: String,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScheduledMessage {
    pub id: u64,
    pub account_id: u64,
    pub chat_id: u64,
    pub chat_name: String,
    pub body: String,
    pub send_at_secs: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageReminder {
    pub id: u64,
    pub account_id: u64,
    pub chat_id: u64,
    pub msg_id: u64,
    pub chat_name: String,
    pub sender: String,
    pub preview: String,
    pub remind_at_secs: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub accounts: Vec<Account>,
    pub active_account_id: u64,
    pub downloads: Vec<DownloadItem>,
    #[serde(default)]
    pub scheduled_messages: Vec<ScheduledMessage>,
    #[serde(default)]
    pub reminders: Vec<MessageReminder>,
}

pub fn now_hhmm() -> String {
    Local::now().format("%H:%M").to_string()
}

pub fn load_state() -> Option<PersistedState> {
    let path = app_data_dir().join("state.json");
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<PersistedState>(&raw).ok()
}

pub fn initial_state() -> PersistedState {
    let accounts = vec![
        Account {
            id: 1,
            provider: AccountProvider::WhatsApp,
            name: "Personal".to_owned(),
            initials: "P".to_owned(),
            phone: "Not linked".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x22, 0xc5, 0x5e],
            enabled: true,
            muted: false,
            notify_sound: NotificationTone::Default,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
        Account {
            id: 2,
            provider: AccountProvider::WhatsApp,
            name: "Work".to_owned(),
            initials: "W".to_owned(),
            phone: "Not linked".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x58, 0x45, 0xd8],
            enabled: true,
            muted: false,
            notify_sound: NotificationTone::Default,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
        Account {
            id: 3,
            provider: AccountProvider::Teams,
            name: "Teams".to_owned(),
            initials: "T".to_owned(),
            phone: "teams.cloud.microsoft".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x62, 0x64, 0xa7],
            enabled: true,
            muted: false,
            notify_sound: NotificationTone::Default,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
    ];

    PersistedState {
        settings: AppSettings::default(),
        accounts,
        active_account_id: 1,
        downloads: Vec::new(),
        scheduled_messages: Vec::new(),
        reminders: Vec::new(),
    }
}
