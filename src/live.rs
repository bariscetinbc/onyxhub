use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use chrono::{Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc as tokio_mpsc;
use whatsapp_rust::download::{DownloadLimits, DownloadParams, MediaType};
use whatsapp_rust::pair::NATIVE_CAMERA_DEEP_LINK_PREFIX;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{
    Bot, BotHandle, Client, Event, EventHandler, Jid, MessageExt, SqliteStore, wa,
};
use whatsapp_rust::types::presence::{ChatActivity, PresenceStatus, ReceiptType};
use whatsapp_rust::wacore::net::HttpRequest;
use whatsapp_rust::wacore::store::DevicePropsOverride;
use whatsapp_rust::wacore::time::from_secs_or_now;
use whatsapp_rust::wacore::types::message::{MessageInfo, MessageSource};
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::{
    AppStateResyncMode, GroupCreateOptions, GroupDescription, GroupParticipantOptions,
    GroupSubject, MediaReuploadRequest, MediaRetryResult, MessageId, MessageRef, PresencePolicy,
    PreviousDescription, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
    StatusSendOptions, UploadOptions, WAPatchName,
};

use crate::model::{
    Account, AccountProvider, AppSettings, DeliveryStatus, DocAttachment, GroupMember,
    MediaDownloadSpec, MediaKind, QuotedReply, SharedContact, SharedLocation, SharedPoll,
    StatusUpdate, VoiceNote,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LiveLinkStatus {
    #[default]
    Offline,
    Connecting,
    QrCode(String),
    RequestingPairCode {
        phone: String,
    },
    PairCode {
        code: String,
        phone: String,
    },
    Paired {
        jid: Option<String>,
    },
    Connected {
        jid: Option<String>,
    },
    Disconnected(String),
    LoggedOut,
    Error(String),
}

impl LiveLinkStatus {
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Offline => "Offline",
            Self::Connecting => "Connecting…",
            Self::QrCode(_) => "Scan QR",
            Self::RequestingPairCode { .. } => "Requesting Code…",
            Self::PairCode { .. } => "Enter Code",
            Self::Paired { .. } => "Linked…",
            Self::Connected { .. } => "Live",
            Self::Disconnected(_) => "Reconnecting",
            Self::LoggedOut => "Logged out",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LiveMessageData {
    pub wa_id: String,
    pub sender: String,
    pub sender_jid: Option<String>,
    pub sender_alt_jid: Option<String>,
    pub outgoing: bool,
    pub timestamp_secs: i64,
    pub time_label: String,
    pub body: String,
    pub status: DeliveryStatus,
    pub media_caption: Option<String>,
    pub media_path: Option<String>,
    pub media_spec: Option<MediaDownloadSpec>,
    pub attachment: Option<DocAttachment>,
    pub voice_note: Option<VoiceNote>,
    #[serde(default)]
    pub reply_to: Option<QuotedReply>,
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
    pub reactions: Vec<String>,
}

/// Durable background journal entry written immediately when `whatsapp-rust`
/// decrypts an inbound message/edit/revoke/reaction so no update is ever lost if the UI
/// is minimized, idle, or exits before `state.json` finishes flushing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum JournalEvent {
    InboundMessage {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        chat_name: String,
        is_group: bool,
        msg: Box<LiveMessageData>,
    },
    MessageEdited {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
        new_body: String,
    },
    MessageRevoked {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
    },
    ReactionReceived {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
        emoji: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct JournalRecord {
    seq: u64,
    event: JournalEvent,
}

static JOURNAL_LOCK: Mutex<()> = Mutex::new(());
static JOURNAL_SEQ: AtomicU64 = AtomicU64::new(0);
static JOURNAL_INITIALIZED: AtomicBool = AtomicBool::new(false);
static MEDIA_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn ensure_journal_seq_initialized_locked(path: &std::path::Path) {
    if JOURNAL_INITIALIZED.load(Ordering::Acquire) {
        return;
    }
    let mut max_seq = JOURNAL_SEQ.load(Ordering::SeqCst);
    if let Ok(raw) = std::fs::read_to_string(path) {
        for line in raw.lines() {
            if let Ok(rec) = serde_json::from_str::<JournalRecord>(line.trim()) {
                if rec.seq > max_seq {
                    max_seq = rec.seq;
                }
            }
        }
    }
    JOURNAL_SEQ.store(max_seq, Ordering::SeqCst);
    JOURNAL_INITIALIZED.store(true, Ordering::Release);
}

fn live_journal_path() -> PathBuf {
    crate::model::app_data_dir().join("live_journal.jsonl")
}

pub fn live_journal_seq() -> u64 {
    JOURNAL_SEQ.load(Ordering::SeqCst)
}

fn append_live_journal(event: JournalEvent) {
    let _guard = JOURNAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = live_journal_path();
    ensure_journal_seq_initialized_locked(&path);
    let seq = JOURNAL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let rec = JournalRecord { seq, event };
    let Ok(line) = serde_json::to_string(&rec) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = crate::model::ensure_private_dir(parent);
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    if let Ok(mut f) = opts.open(&path) {
        let _ = writeln!(f, "{line}");
        let _ = f.flush();
    }
}

pub fn load_live_journal() -> Vec<JournalEvent> {
    let _guard = JOURNAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = live_journal_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        JOURNAL_INITIALIZED.store(true, Ordering::Release);
        return Vec::new();
    };
    let mut max_seq = JOURNAL_SEQ.load(Ordering::SeqCst);
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<JournalRecord>(trimmed) {
            if rec.seq > max_seq {
                max_seq = rec.seq;
            }
            out.push(rec.event);
        }
    }
    JOURNAL_SEQ.store(max_seq, Ordering::SeqCst);
    JOURNAL_INITIALIZED.store(true, Ordering::Release);
    out
}

pub fn prune_live_journal_up_to(saved_seq: u64) {
    let _guard = JOURNAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = live_journal_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let mut kept = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<JournalRecord>(trimmed) {
            if rec.seq > saved_seq {
                kept.push(trimmed.to_owned());
            }
        }
    }
    if kept.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else {
        let tmp = path.with_extension("jsonl.tmp");
        let body = format!("{}\n", kept.join("\n"));
        if crate::model::write_private_file(&tmp, body.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveChatSync {
    pub jid: String,
    pub alt_jid: Option<String>,
    pub name: String,
    pub is_group: bool,
    pub unread_count: usize,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    pub last_timestamp_secs: i64,
    pub messages: Vec<LiveMessageData>,
}

#[derive(Clone, Debug)]
pub enum LiveEvent {
    LinkStatus {
        account_id: u64,
        status: LiveLinkStatus,
    },
    HistoryBatch {
        account_id: u64,
        chats: Vec<LiveChatSync>,
        pushnames: Vec<(String, String)>,
        lid_pn_mappings: Vec<(String, String)>,
        progress: Option<u32>,
    },
    ContactName {
        account_id: u64,
        jid: String,
        alt_jid: Option<String>,
        full_name: Option<String>,
        first_name: Option<String>,
    },
    ContactDetails {
        account_id: u64,
        jid: String,
        pn_jid: Option<String>,
        lid_jid: Option<String>,
        display_name: Option<String>,
        about: Option<String>,
        is_business: bool,
        participant_count: Option<u32>,
        participants: Vec<GroupMember>,
    },
    AvatarLoaded {
        account_id: u64,
        jid: String,
        path: PathBuf,
    },
    PresenceUpdate {
        account_id: u64,
        jid: String,
        presence_text: String,
    },
    UserAboutUpdate {
        account_id: u64,
        jid: String,
        about: String,
    },
    InboundMessage {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        chat_name: String,
        is_group: bool,
        msg: Box<LiveMessageData>,
    },
    MessageEdited {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
        new_body: String,
    },
    MessageRevoked {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
    },
    ReactionReceived {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
        emoji: String,
    },
    ChatStateSync {
        account_id: u64,
        jid: String,
        pinned: Option<bool>,
        muted: Option<bool>,
        archived: Option<bool>,
        mark_read: Option<bool>,
        deleted: bool,
        cleared: bool,
    },
    TypingUpdate {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        typing: Option<String>,
    },
    ReceiptUpdate {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        actor_jid: Option<String>,
        actor_alt_jid: Option<String>,
        wa_ids: Vec<String>,
        status: DeliveryStatus,
        timestamp_secs: i64,
    },
    MessageSent {
        account_id: u64,
        local_msg_id: u64,
        wa_id: Option<String>,
        ok: bool,
        error: Option<String>,
    },
    MediaDownloaded {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        local_path: PathBuf,
        saved_download_path: Option<PathBuf>,
        filename: String,
        size_bytes: u64,
        auto_play_voice: bool,
        refreshed_direct_path: Option<String>,
    },
    MediaDownloadFailed {
        account_id: u64,
        wa_id: String,
        error: String,
        silent: bool,
    },
    PollCreated {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        question: String,
        options: Vec<String>,
        selectable_count: u32,
        secret: Vec<u8>,
        creator_jid: String,
    },
    PollVotesUpdated {
        account_id: u64,
        chat_jid: String,
        poll_msg_id: String,
        voter_jid: String,
        selected_options: Vec<String>,
    },
    StatusReceived {
        account_id: u64,
        update: StatusUpdate,
    },
    GroupCreated {
        account_id: u64,
        group_jid: String,
        subject: String,
    },
    GroupInviteLink {
        account_id: u64,
        group_jid: String,
        link: String,
    },
    GroupAdminResult {
        account_id: u64,
        group_jid: String,
        message: String,
        left_group: bool,
    },
    ContactsSyncComplete {
        account_id: u64,
        synced: bool,
    },
    HistoryFetchResult {
        account_id: u64,
        chat_jid: String,
        ok: bool,
        error: Option<String>,
    },
    ServerReadReceiptsState {
        account_id: u64,
        enabled: bool,
    },
    ServerLastSeenState {
        account_id: u64,
        enabled: bool,
    },
    Log {
        level: &'static str,
        message: String,
    },
}

#[derive(Clone, Debug)]
pub enum GroupAdminOp {
    SetSubject(String),
    SetDescription(String),
    AddParticipant(String),
    RemoveParticipant(String),
    PromoteParticipant(String),
    DemoteParticipant(String),
    SetDisappearing(u32),
    FetchInviteLink,
    LeaveGroup,
}

pub enum LiveCommand {
    Connect {
        account_id: u64,
        db_path: PathBuf,
    },
    EnsureConnected {
        account_id: u64,
        db_path: PathBuf,
    },
    Relink {
        account_id: u64,
        db_path: PathBuf,
    },
    PairWithPhone {
        account_id: u64,
        phone: String,
    },
    SendText {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        text: String,
        reply_to: Option<QuotedReply>,
    },
    EditMessage {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        new_text: String,
    },
    RevokeMessage {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        from_me: bool,
        sender_jid: Option<String>,
        for_everyone: bool,
        timestamp_secs: i64,
    },
    SendReaction {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        from_me: bool,
        sender_jid: Option<String>,
        emoji: String,
    },
    SendMedia {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        bytes: Vec<u8>,
        filename: String,
        mimetype: String,
        caption: Option<String>,
        is_image: bool,
        gif_playback: bool,
        thumb_bytes: Option<Vec<u8>>,
        reply_to: Option<QuotedReply>,
    },
    SendVoiceNote {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        bytes: Vec<u8>,
        duration_secs: u32,
        waveform: Vec<u8>,
    },
    DownloadMedia {
        account_id: u64,
        chat_jid: String,
        wa_id: String,
        spec: MediaDownloadSpec,
        save_to_downloads: Option<PathBuf>,
        auto_play_voice: bool,
        silent: bool,
        outgoing: bool,
        sender_jid: Option<String>,
    },
    MarkRead {
        account_id: u64,
        jid: String,
        wa_ids: Vec<String>,
        sender_jid: Option<String>,
    },
    SyncContactsAndGroups {
        account_id: u64,
    },
    SyncServerReadReceipts {
        account_id: u64,
        ensure_enabled: bool,
    },
    SetPresenceMode {
        account_id: u64,
        hide_online: bool,
    },
    SyncServerLastSeen {
        account_id: u64,
        ensure_enabled: bool,
    },
    EnrichChats {
        account_id: u64,
        targets: Vec<(String, Option<String>, bool)>,
    },
    FetchContactDetails {
        account_id: u64,
        jid: String,
        alt_jid: Option<String>,
        is_group: bool,
    },
    FetchHistory {
        account_id: u64,
        chat_jid: String,
        anchor_msg_id: String,
        anchor_from_me: bool,
        anchor_timestamp_ms: i64,
        count: i32,
    },
    RecoverMissedMessages {
        account_id: u64,
        db_path: PathBuf,
        known_wa_ids: HashSet<String>,
        filter_chat_jids: Option<HashSet<String>>,
    },
    Disconnect {
        account_id: u64,
    },
    CreatePoll {
        account_id: u64,
        jid: String,
        question: String,
        options: Vec<String>,
        multi_select: bool,
    },
    VotePoll {
        account_id: u64,
        chat_jid: String,
        poll_msg_id: String,
        creator_jid: String,
        secret: Vec<u8>,
        selected_options: Vec<String>,
    },
    SendLocation {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        lat: f64,
        lon: f64,
        name: Option<String>,
        address: Option<String>,
    },
    SendSticker {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        file_path: PathBuf,
    },
    CreateGroup {
        account_id: u64,
        subject: String,
        participants: Vec<String>,
    },
    GroupAdminAction {
        account_id: u64,
        group_jid: String,
        op: GroupAdminOp,
    },
    PostTextStatus {
        account_id: u64,
        text: String,
        bg_argb: u32,
        recipient_jids: Vec<String>,
    },
    PostBgGroupNotification {
        account_id: u64,
        chat_jid: String,
        chat_id: u64,
        sender_name: String,
        acc_label: String,
        show_name: bool,
        body: String,
    },
    Logout {
        account_id: u64,
        db_path: PathBuf,
    },
}

#[derive(Clone, Default)]
pub struct UiWaker {
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl UiWaker {
    pub fn set_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.ctx.lock() {
            if guard.is_none() {
                *guard = Some(ctx);
            }
        }
    }

    pub fn wake(&self) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

static UI_ATTACHED: AtomicBool = AtomicBool::new(false);
static UI_LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static BG_APP_LOCKED: AtomicBool = AtomicBool::new(false);
static GLOBAL_LIVE: OnceLock<LiveManager> = OnceLock::new();
static BG_NOTIFY_CONFIG: OnceLock<Mutex<BgNotifyConfig>> = OnceLock::new();
static BG_NOTIFIED_WA_IDS: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();

#[derive(Clone, Debug, Default)]
pub(crate) struct BgNotifyConfig {
    pub enabled: bool,
    pub show_name: bool,
    pub show_preview: bool,
    pub hide_when_locked: bool,
    pub global_mute: bool,
    pub mute_groups_only: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: String,
    pub quiet_hours_end: String,
    pub account_names: HashMap<u64, String>,
    pub muted_accounts: HashSet<u64>,
    pub muted_chat_jids: HashSet<(u64, String)>,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub chat_ids_by_jid: HashMap<(u64, String), u64>,
    pub chat_names_by_jid: HashMap<(u64, String), String>,
    pub contact_names_by_jid: HashMap<(u64, String), String>,
}

pub(crate) fn normalize_bg_jid(jid: &str) -> String {
    let t = jid.trim();
    if let Some((user, domain)) = t.split_once('@') {
        let bare = user.split(':').next().unwrap_or(user);
        format!("{bare}@{domain}")
    } else {
        t.to_owned()
    }
}

pub(crate) fn is_raw_number_name(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return true;
    }
    t.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')'))
}

fn cache_bg_chat_name(account_id: u64, jid: &str, name: &str) {
    let trimmed = name.trim();
    if jid.trim().is_empty() || is_raw_number_name(trimmed) {
        return;
    }
    let norm = normalize_bg_jid(jid);
    let slot = BG_NOTIFY_CONFIG.get_or_init(|| Mutex::new(BgNotifyConfig::default()));
    if let Ok(mut guard) = slot.lock() {
        guard
            .chat_names_by_jid
            .insert((account_id, norm), trimmed.to_owned());
    }
}

fn cache_bg_contact_name(account_id: u64, jid: &str, alt_jid: Option<&str>, name: &str) {
    let trimmed = name.trim();
    if is_raw_number_name(trimmed) {
        return;
    }
    let slot = BG_NOTIFY_CONFIG.get_or_init(|| Mutex::new(BgNotifyConfig::default()));
    if let Ok(mut guard) = slot.lock() {
        if !jid.trim().is_empty() {
            guard
                .contact_names_by_jid
                .insert((account_id, normalize_bg_jid(jid)), trimmed.to_owned());
        }
        if let Some(aj) = alt_jid.filter(|s| !s.trim().is_empty()) {
            guard
                .contact_names_by_jid
                .insert((account_id, normalize_bg_jid(aj)), trimmed.to_owned());
        }
    }
}

pub(crate) fn resolve_bg_notification_names(
    cfg: &BgNotifyConfig,
    account_id: u64,
    chat_jid: &str,
    alt_jid: Option<&str>,
    is_group: bool,
    sender_jid: &str,
    sender_alt_jid: Option<&str>,
    fallback_chat_name: &str,
    fallback_sender: &str,
) -> (Option<String>, String) {
    let norm_sender = normalize_bg_jid(sender_jid);
    let norm_sender_alt = sender_alt_jid.map(normalize_bg_jid);
    let resolved_sender = cfg
        .contact_names_by_jid
        .get(&(account_id, norm_sender.clone()))
        .or_else(|| {
            norm_sender_alt
                .as_ref()
                .and_then(|a| cfg.contact_names_by_jid.get(&(account_id, a.clone())))
        })
        .or_else(|| cfg.chat_names_by_jid.get(&(account_id, norm_sender)))
        .or_else(|| {
            norm_sender_alt
                .as_ref()
                .and_then(|a| cfg.chat_names_by_jid.get(&(account_id, a.clone())))
        })
        .cloned()
        .unwrap_or_else(|| fallback_sender.to_owned());

    let norm_chat = normalize_bg_jid(chat_jid);
    let norm_alt = alt_jid.map(normalize_bg_jid);
    let cached_chat = cfg
        .chat_names_by_jid
        .get(&(account_id, norm_chat.clone()))
        .or_else(|| {
            norm_alt
                .as_ref()
                .and_then(|a| cfg.chat_names_by_jid.get(&(account_id, a.clone())))
        })
        .filter(|n| !is_raw_number_name(n))
        .cloned();

    let resolved_chat = if let Some(name) = cached_chat {
        Some(name)
    } else if !is_group {
        cfg.contact_names_by_jid
            .get(&(account_id, norm_chat))
            .or_else(|| {
                norm_alt
                    .as_ref()
                    .and_then(|a| cfg.contact_names_by_jid.get(&(account_id, a.clone())))
            })
            .cloned()
            .or_else(|| Some(fallback_chat_name.to_owned()))
    } else if !is_raw_number_name(fallback_chat_name) {
        Some(fallback_chat_name.to_owned())
    } else {
        None
    };

    (resolved_chat, resolved_sender)
}

fn dispatch_bg_os_notification(
    account_id: u64,
    chat_id: u64,
    chat_jid: &str,
    title: String,
    body: String,
) {
    #[cfg(target_os = "android")]
    crate::android_bridge::android_notify_chat_message(
        account_id, chat_id, chat_jid, &title, &body,
    );
    #[cfg(not(target_os = "android"))]
    {
        let _ = (account_id, chat_id, chat_jid);
        crate::desktop_services::send_os_notification(title, body);
    }
}

fn epoch_millis_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn mark_ui_attached() {
    UI_ATTACHED.store(true, Ordering::Release);
    UI_LAST_TICK_MS.store(epoch_millis_now(), Ordering::Release);
}

pub fn mark_ui_detached() {
    UI_ATTACHED.store(false, Ordering::Release);
}

pub fn set_bg_app_locked(locked: bool) {
    BG_APP_LOCKED.store(locked, Ordering::Release);
}

pub fn is_bg_app_locked() -> bool {
    BG_APP_LOCKED.load(Ordering::Acquire)
}

pub fn mark_ui_active() {
    UI_LAST_TICK_MS.store(epoch_millis_now(), Ordering::Release);
}

pub fn is_ui_backgrounded() -> bool {
    if !UI_ATTACHED.load(Ordering::Acquire) {
        return true;
    }
    epoch_millis_now().saturating_sub(UI_LAST_TICK_MS.load(Ordering::Acquire)) > 9500
}

static HIDE_MY_ONLINE_STATUS: AtomicBool = AtomicBool::new(false);

pub fn set_hide_my_online_status(hide: bool) {
    HIDE_MY_ONLINE_STATUS.store(hide, Ordering::Release);
}

pub(crate) fn current_presence_policy() -> PresencePolicy {
    if HIDE_MY_ONLINE_STATUS.load(Ordering::Acquire) {
        PresencePolicy::Manual
    } else {
        PresencePolicy::Automatic
    }
}

pub fn sync_bg_notify_config(settings: &AppSettings, accounts: &[Account]) {
    set_hide_my_online_status(settings.hide_my_online_status);
    let mut chat_ids_by_jid = HashMap::new();
    let mut muted_chat_jids = HashSet::new();
    let mut chat_names_by_jid = HashMap::new();
    let mut contact_names_by_jid = HashMap::new();
    for acc in accounts {
        for chat in &acc.chats {
            let disp = chat.display_name().trim();
            let valid_disp = (!is_raw_number_name(disp)).then(|| disp.to_owned());
            if let Some(j) = &chat.wa_jid {
                let nj = normalize_bg_jid(j);
                chat_ids_by_jid.insert((acc.id, nj.clone()), chat.id);
                if chat.muted {
                    muted_chat_jids.insert((acc.id, nj.clone()));
                }
                if let Some(ref name) = valid_disp {
                    chat_names_by_jid.insert((acc.id, nj), name.clone());
                }
            }
            if let Some(aj) = &chat.alt_jid {
                let naj = normalize_bg_jid(aj);
                chat_ids_by_jid.insert((acc.id, naj.clone()), chat.id);
                if chat.muted {
                    muted_chat_jids.insert((acc.id, naj.clone()));
                }
                if let Some(ref name) = valid_disp {
                    chat_names_by_jid.insert((acc.id, naj), name.clone());
                }
            }
        }
        for (k, v) in &acc.contact_names {
            let vt = v.trim();
            if !is_raw_number_name(vt) {
                contact_names_by_jid.insert((acc.id, normalize_bg_jid(k)), vt.to_owned());
            }
        }
        for (lid, pn) in &acc.lid_pn_map {
            let nlid = normalize_bg_jid(lid);
            let npn = normalize_bg_jid(pn);
            if let Some(&cid) = chat_ids_by_jid
                .get(&(acc.id, npn.clone()))
                .or_else(|| chat_ids_by_jid.get(&(acc.id, nlid.clone())))
            {
                chat_ids_by_jid.entry((acc.id, nlid.clone())).or_insert(cid);
                chat_ids_by_jid.entry((acc.id, npn.clone())).or_insert(cid);
            }
            if muted_chat_jids.contains(&(acc.id, npn.clone()))
                || muted_chat_jids.contains(&(acc.id, nlid.clone()))
            {
                muted_chat_jids.insert((acc.id, nlid.clone()));
                muted_chat_jids.insert((acc.id, npn.clone()));
            }
            if let Some(cname) = chat_names_by_jid
                .get(&(acc.id, npn.clone()))
                .or_else(|| chat_names_by_jid.get(&(acc.id, nlid.clone())))
                .cloned()
            {
                chat_names_by_jid
                    .entry((acc.id, nlid.clone()))
                    .or_insert_with(|| cname.clone());
                chat_names_by_jid
                    .entry((acc.id, npn.clone()))
                    .or_insert(cname);
            }
            if let Some(pname) = contact_names_by_jid
                .get(&(acc.id, npn.clone()))
                .or_else(|| contact_names_by_jid.get(&(acc.id, nlid.clone())))
                .cloned()
            {
                contact_names_by_jid
                    .entry((acc.id, nlid))
                    .or_insert_with(|| pname.clone());
                contact_names_by_jid.entry((acc.id, npn)).or_insert(pname);
            }
        }
    }
    let slot = BG_NOTIFY_CONFIG.get_or_init(|| Mutex::new(BgNotifyConfig::default()));
    if let Ok(mut guard) = slot.lock() {
        for (k, v) in &guard.chat_names_by_jid {
            chat_names_by_jid
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
        for (k, v) in &guard.contact_names_by_jid {
            contact_names_by_jid
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
        *guard = BgNotifyConfig {
            enabled: settings.notifications_enabled,
            show_name: settings.notify_show_name,
            show_preview: settings.notify_show_preview,
            hide_when_locked: settings.notify_hide_when_locked || settings.app_lock_enabled,
            global_mute: settings.global_mute,
            mute_groups_only: settings.mute_groups_only,
            quiet_hours_enabled: settings.quiet_hours_enabled,
            quiet_hours_start: settings.quiet_hours_start.clone(),
            quiet_hours_end: settings.quiet_hours_end.clone(),
            account_names: accounts.iter().map(|a| (a.id, a.name.clone())).collect(),
            muted_accounts: accounts.iter().filter(|a| a.muted).map(|a| a.id).collect(),
            muted_chat_jids,
            chat_ids_by_jid,
            chat_names_by_jid,
            contact_names_by_jid,
        };
    }
}

fn parse_hhmm_mins(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let hh: u16 = h.parse().ok()?;
    let mm: u16 = m.parse().ok()?;
    if hh >= 24 || mm >= 60 {
        return None;
    }
    Some(hh * 60 + mm)
}

pub(crate) fn should_send_bg_notification(
    cfg: &BgNotifyConfig,
    account_id: u64,
    chat_jid: &str,
    alt_jid: Option<&str>,
    is_group: bool,
    cur_mins: u16,
) -> bool {
    if !cfg.enabled || cfg.global_mute || cfg.muted_accounts.contains(&account_id) {
        return false;
    }
    if cfg
        .muted_chat_jids
        .contains(&(account_id, normalize_bg_jid(chat_jid)))
        || alt_jid.is_some_and(|aj| {
            cfg.muted_chat_jids
                .contains(&(account_id, normalize_bg_jid(aj)))
        })
    {
        return false;
    }
    if cfg.mute_groups_only && is_group {
        return false;
    }
    if cfg.quiet_hours_enabled {
        if let (Some(start), Some(end)) = (
            parse_hhmm_mins(&cfg.quiet_hours_start),
            parse_hhmm_mins(&cfg.quiet_hours_end),
        ) {
            let in_quiet = if start <= end {
                cur_mins >= start && cur_mins < end
            } else {
                cur_mins >= start || cur_mins < end
            };
            if in_quiet {
                return false;
            }
        }
    }
    true
}

fn record_bg_notified(wa_id: &str) {
    if wa_id.is_empty() {
        return;
    }
    let slot = BG_NOTIFIED_WA_IDS.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Ok(mut guard) = slot.lock() {
        if guard.iter().any(|s| s == wa_id) {
            return;
        }
        if guard.len() >= 256 {
            guard.pop_front();
        }
        guard.push_back(wa_id.to_owned());
    }
}

pub fn take_bg_notified(wa_id: &str) -> bool {
    if wa_id.is_empty() {
        return false;
    }
    let Some(slot) = BG_NOTIFIED_WA_IDS.get() else {
        return false;
    };
    if let Ok(mut guard) = slot.lock() {
        if let Some(pos) = guard.iter().position(|s| s == wa_id) {
            guard.remove(pos);
            return true;
        }
    }
    false
}

#[derive(Clone)]
pub struct LiveManager {
    cmd_tx: tokio_mpsc::UnboundedSender<LiveCommand>,
    evt_rx: Arc<Mutex<mpsc::Receiver<LiveEvent>>>,
    pub waker: UiWaker,
}

impl LiveManager {
    pub fn global() -> Self {
        GLOBAL_LIVE.get_or_init(Self::spawn_worker).clone()
    }

    pub fn spawn() -> Self {
        Self::global()
    }

    fn spawn_worker() -> Self {
        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<LiveCommand>();
        let worker_cmd_tx = cmd_tx.clone();
        let (evt_tx, evt_rx) = mpsc::channel::<LiveEvent>();
        let waker = UiWaker::default();
        let worker_waker = waker.clone();

        std::thread::Builder::new()
            .name("obsidian-live-wa".to_owned())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();
                let Ok(rt) = rt else {
                    let _ = evt_tx.send(LiveEvent::Log {
                        level: "ERROR",
                        message: "Failed to initialize live async runtime.".to_owned(),
                    });
                    return;
                };

                rt.block_on(async move {
                    let mut sessions: HashMap<u64, ActiveSession> = HashMap::new();
                    let mut watch_tick =
                        tokio::time::interval(std::time::Duration::from_secs(5));
                    watch_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                    loop {
                        let cmd = tokio::select! {
                            maybe_cmd = cmd_rx.recv() => {
                                match maybe_cmd {
                                    Some(c) => c,
                                    None => break,
                                }
                            }
                            _ = watch_tick.tick() => {
                                // ZapFast LinkWatch: recover silently wedged sockets after sleep/network switch
                                for sess in sessions.values() {
                                    if sess.connected.load(Ordering::Relaxed)
                                        && !sess.client.is_socket_connected()
                                        && !sess.reconnecting.swap(true, Ordering::AcqRel)
                                    {
                                        let client = sess.client.clone();
                                        let reconnecting = sess.reconnecting.clone();
                                        tokio::spawn(async move {
                                            client.reconnect_immediately().await;
                                            reconnecting.store(false, Ordering::Release);
                                        });
                                    }
                                }
                                continue;
                            }
                        };

                        match cmd {
                            LiveCommand::EnsureConnected {
                                account_id,
                                db_path,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let is_conn = sess.connected.load(Ordering::Relaxed);
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: if is_conn {
                                                LiveLinkStatus::Connected { jid: None }
                                            } else {
                                                LiveLinkStatus::Connecting
                                            },
                                        },
                                    );
                                    continue;
                                }
                                start_or_relink_session(
                                    account_id,
                                    db_path,
                                    &mut sessions,
                                    &evt_tx,
                                    &worker_cmd_tx,
                                    &worker_waker,
                                )
                                .await;
                            }
                            LiveCommand::Connect {
                                account_id,
                                db_path,
                            }
                            | LiveCommand::Relink {
                                account_id,
                                db_path,
                            } => {
                                start_or_relink_session(
                                    account_id,
                                    db_path,
                                    &mut sessions,
                                    &evt_tx,
                                    &worker_cmd_tx,
                                    &worker_waker,
                                )
                                .await;
                            }
                            LiveCommand::PairWithPhone { account_id, phone } => {
                                let clean_digits: String =
                                    phone.chars().filter(|c| c.is_ascii_digit()).collect();
                                if clean_digits.len() < 7 {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::Error(
                                                "Enter a full international phone number (digits with country code)."
                                                    .to_owned(),
                                            ),
                                        },
                                    );
                                    continue;
                                }
                                if let Some(sess) = sessions.get(&account_id) {
                                    sess.pair_code_needs_refresh
                                        .store(false, std::sync::atomic::Ordering::Relaxed);
                                    if let Ok(mut g) = sess.pairing_phone.lock() {
                                        *g = Some(clean_digits.clone());
                                    }
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::RequestingPairCode {
                                                phone: clean_digits.clone(),
                                            },
                                        },
                                    );
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        client.cancel_pair_code().await;
                                        let opts = PairCodeOptions {
                                            phone_number: clean_digits.clone(),
                                            platform_id: Some(
                                                whatsapp_rust::pair_code::CompanionWebClientType::Chrome,
                                            ),
                                            ..Default::default()
                                        };
                                        match client.pair_with_code(opts).await {
                                            Ok(code) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::LinkStatus {
                                                        account_id,
                                                        status: LiveLinkStatus::PairCode {
                                                            code,
                                                            phone: clean_digits,
                                                        },
                                                    },
                                                );
                                            }
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::LinkStatus {
                                                        account_id,
                                                        status: LiveLinkStatus::Error(format!(
                                                            "Pairing code request failed: {err}"
                                                        )),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::Error(
                                                "Start the connection first before requesting a pairing code."
                                                    .to_owned(),
                                            ),
                                        },
                                    );
                                }
                            }
                            LiveCommand::SendText {
                                account_id,
                                local_msg_id,
                                jid,
                                text,
                                reply_to,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let connected = sess.connected.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        if !connected.load(Ordering::Acquire) {
                                            for _ in 0..30 {
                                                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                                                if connected.load(Ordering::Acquire) {
                                                    break;
                                                }
                                            }
                                        }
                                        let parsed: Result<Jid, _> = jid.parse();
                                        match parsed {
                                            Ok(target) => {
                                                let send_res = if let Some(ref qr) = reply_to
                                                    && let Some(ctx_info) = build_reply_context_info(qr)
                                                {
                                                    let mut ext =
                                                        wa::message::ExtendedTextMessage::default();
                                                    ext.text = Some(text.clone());
                                                    ext.context_info =
                                                        MessageField::some(ctx_info);
                                                    let mut wa_msg = wa::Message::default();
                                                    wa_msg.extended_text_message =
                                                        MessageField::some(ext);
                                                    client.send_message(target, wa_msg).await
                                                } else {
                                                    client.send_text(target, text.clone()).await
                                                };
                                                match send_res {
                                                    Ok(res) => {
                                                        let wa_id_str = res.message_id.to_string();
                                                        if !UI_ATTACHED.load(Ordering::Acquire) {
                                                            let now_secs = chrono::Utc::now().timestamp();
                                                            append_live_journal(JournalEvent::InboundMessage {
                                                                account_id,
                                                                chat_jid: jid.clone(),
                                                                alt_jid: None,
                                                                chat_name: String::new(),
                                                                is_group: jid.ends_with("@g.us"),
                                                                msg: Box::new(LiveMessageData {
                                                                    wa_id: wa_id_str.clone(),
                                                                    sender: "You".to_owned(),
                                                                    sender_jid: None,
                                                                    sender_alt_jid: None,
                                                                    body: text,
                                                                    outgoing: true,
                                                                    timestamp_secs: now_secs,
                                                                    time_label: chrono::Local::now()
                                                                        .format("%H:%M")
                                                                        .to_string(),
                                                                    status: DeliveryStatus::Sent,
                                                                    media_caption: None,
                                                                    media_path: None,
                                                                    media_spec: None,
                                                                    attachment: None,
                                                                    voice_note: None,
                                                                    reply_to: None,
                                                                    location: None,
                                                                    contact_card: None,
                                                                    poll: None,
                                                                    delivered_by: Vec::new(),
                                                                    read_by: Vec::new(),
                                                                    played_by: Vec::new(),
                                                                    delivered_at: HashMap::new(),
                                                                    read_at: HashMap::new(),
                                                                    played_at: HashMap::new(),
                                                                    reactions: Vec::new(),
                                                                }),
                                                            });
                                                        }
                                                        emit(
                                                            &tx,
                                                            &wk,
                                                            LiveEvent::MessageSent {
                                                                account_id,
                                                                local_msg_id,
                                                                wa_id: Some(wa_id_str),
                                                                ok: true,
                                                                error: None,
                                                            },
                                                        );
                                                    }
                                                    Err(err) => {
                                                        emit(
                                                            &tx,
                                                            &wk,
                                                            LiveEvent::MessageSent {
                                                                account_id,
                                                                local_msg_id,
                                                                wa_id: None,
                                                                ok: false,
                                                                error: Some(err.to_string()),
                                                            },
                                                        );
                                                    }
                                                }
                                            }
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MessageSent {
                                                        account_id,
                                                        local_msg_id,
                                                        wa_id: None,
                                                        ok: false,
                                                        error: Some(format!("Invalid recipient JID: {err}")),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MessageSent {
                                            account_id,
                                            local_msg_id,
                                            wa_id: None,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::SendMedia {
                                account_id,
                                local_msg_id,
                                jid,
                                bytes,
                                filename,
                                mimetype,
                                caption,
                                is_image,
                                gif_playback,
                                thumb_bytes: custom_thumb,
                                reply_to,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let parsed: Result<Jid, _> = jid.parse();
                                        match parsed {
                                            Ok(target) => {
                                                let is_gif_video = gif_playback && mimetype == "video/mp4";
                                                let media_type = if is_gif_video {
                                                    MediaType::Video
                                                } else if is_image {
                                                    MediaType::Image
                                                } else {
                                                    MediaType::Document
                                                };
                                                let (img_dims, thumb_bytes) = if is_image {
                                                    build_image_thumbnail(&bytes)
                                                } else if let Some(tb) = custom_thumb.as_deref() {
                                                    build_image_thumbnail(tb)
                                                } else {
                                                    (None, None)
                                                };
                                                let file_len = bytes.len() as u64;
                                                match client
                                                    .upload(bytes, media_type, UploadOptions::default())
                                                    .await
                                                {
                                                    Ok(up) => {
                                                        let reply_ctx = reply_to
                                                            .as_ref()
                                                            .and_then(build_reply_context_info);
                                                        let mut wa_msg = wa::Message::default();
                                                        if is_gif_video {
                                                            let mut vm = wa::message::VideoMessage::default();
                                                            vm.url = Some(up.url);
                                                            vm.direct_path = Some(up.direct_path);
                                                            vm.media_key = Some(up.media_key.to_vec());
                                                            vm.file_sha256 = Some(up.file_sha256.to_vec());
                                                            vm.file_enc_sha256 =
                                                                Some(up.file_enc_sha256.to_vec());
                                                            vm.file_length = Some(up.file_length.max(file_len));
                                                            vm.media_key_timestamp =
                                                                Some(up.media_key_timestamp);
                                                            vm.mimetype = Some(mimetype);
                                                            vm.gif_playback = Some(true);
                                                            if let Some(cap) = caption.filter(|s| !s.trim().is_empty()) {
                                                                vm.caption = Some(cap);
                                                            }
                                                            if let Some((w, h)) = img_dims {
                                                                vm.width = Some(w);
                                                                vm.height = Some(h);
                                                            }
                                                            if let Some(t) = thumb_bytes {
                                                                vm.jpeg_thumbnail = Some(t);
                                                            }
                                                            if let Some(ctx_info) = reply_ctx {
                                                                vm.context_info = MessageField::some(ctx_info);
                                                            }
                                                            wa_msg.video_message = MessageField::some(vm);
                                                        } else if is_image {
                                                            let mut im = wa::message::ImageMessage::default();
                                                            im.url = Some(up.url);
                                                            im.direct_path = Some(up.direct_path);
                                                            im.media_key = Some(up.media_key.to_vec());
                                                            im.file_sha256 = Some(up.file_sha256.to_vec());
                                                            im.file_enc_sha256 =
                                                                Some(up.file_enc_sha256.to_vec());
                                                            im.file_length = Some(up.file_length.max(file_len));
                                                            im.media_key_timestamp =
                                                                Some(up.media_key_timestamp);
                                                            im.mimetype = Some(mimetype);
                                                            if let Some(cap) = caption.filter(|s| !s.trim().is_empty()) {
                                                                im.caption = Some(cap);
                                                            }
                                                            if let Some((w, h)) = img_dims {
                                                                im.width = Some(w);
                                                                im.height = Some(h);
                                                            }
                                                            if let Some(t) = thumb_bytes {
                                                                im.jpeg_thumbnail = Some(t);
                                                            }
                                                            if let Some(ctx_info) = reply_ctx {
                                                                im.context_info = MessageField::some(ctx_info);
                                                            }
                                                            wa_msg.image_message = MessageField::some(im);
                                                        } else {
                                                            let mut dm = wa::message::DocumentMessage::default();
                                                            dm.url = Some(up.url);
                                                            dm.direct_path = Some(up.direct_path);
                                                            dm.media_key = Some(up.media_key.to_vec());
                                                            dm.file_sha256 = Some(up.file_sha256.to_vec());
                                                            dm.file_enc_sha256 =
                                                                Some(up.file_enc_sha256.to_vec());
                                                            dm.file_length = Some(up.file_length.max(file_len));
                                                            dm.media_key_timestamp =
                                                                Some(up.media_key_timestamp);
                                                            dm.mimetype = Some(mimetype);
                                                            dm.file_name = Some(filename.clone());
                                                            dm.title = Some(filename);
                                                            if let Some(cap) = caption.filter(|s| !s.trim().is_empty()) {
                                                                dm.caption = Some(cap);
                                                            }
                                                            if let Some(ctx_info) = reply_ctx {
                                                                dm.context_info = MessageField::some(ctx_info);
                                                            }
                                                            wa_msg.document_message = MessageField::some(dm);
                                                        }
                                                        match client.send_message(target, wa_msg).await {
                                                            Ok(res) => emit(
                                                                &tx,
                                                                &wk,
                                                                LiveEvent::MessageSent {
                                                                    account_id,
                                                                    local_msg_id,
                                                                    wa_id: Some(res.message_id.to_string()),
                                                                    ok: true,
                                                                    error: None,
                                                                },
                                                            ),
                                                            Err(err) => emit(
                                                                &tx,
                                                                &wk,
                                                                LiveEvent::MessageSent {
                                                                    account_id,
                                                                    local_msg_id,
                                                                    wa_id: None,
                                                                    ok: false,
                                                                    error: Some(err.to_string()),
                                                                },
                                                            ),
                                                        }
                                                    }
                                                    Err(err) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::MessageSent {
                                                            account_id,
                                                            local_msg_id,
                                                            wa_id: None,
                                                            ok: false,
                                                            error: Some(format!("Upload failed: {err}")),
                                                        },
                                                    ),
                                                }
                                            }
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: None,
                                                    ok: false,
                                                    error: Some(format!("Invalid recipient JID: {err}")),
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MessageSent {
                                            account_id,
                                            local_msg_id,
                                            wa_id: None,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::SendVoiceNote {
                                account_id,
                                local_msg_id,
                                jid,
                                bytes,
                                duration_secs,
                                waveform,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let parsed: Result<Jid, _> = jid.parse();
                                        match parsed {
                                            Ok(target) => {
                                                let file_len = bytes.len() as u64;
                                                let is_ogg = bytes.starts_with(b"OggS");
                                                match client
                                                    .upload(bytes, MediaType::Audio, UploadOptions::default())
                                                    .await
                                                {
                                                    Ok(up) => {
                                                        let mut am = wa::message::AudioMessage::default();
                                                        am.url = Some(up.url);
                                                        am.direct_path = Some(up.direct_path);
                                                        am.media_key = Some(up.media_key.to_vec());
                                                        am.file_sha256 = Some(up.file_sha256.to_vec());
                                                        am.file_enc_sha256 =
                                                            Some(up.file_enc_sha256.to_vec());
                                                        am.file_length = Some(up.file_length.max(file_len));
                                                        am.media_key_timestamp =
                                                            Some(up.media_key_timestamp);
                                                        am.mimetype = Some(if is_ogg {
                                                            "audio/ogg; codecs=opus".to_owned()
                                                        } else {
                                                            "audio/mp4".to_owned()
                                                        });
                                                        am.ptt = Some(true);
                                                        am.seconds = Some(duration_secs.max(1));
                                                        if !waveform.is_empty() {
                                                            am.waveform = Some(waveform);
                                                        }
                                                        let mut wa_msg = wa::Message::default();
                                                        wa_msg.audio_message = MessageField::some(am);
                                                        match client.send_message(target, wa_msg).await {
                                                            Ok(res) => emit(
                                                                &tx,
                                                                &wk,
                                                                LiveEvent::MessageSent {
                                                                    account_id,
                                                                    local_msg_id,
                                                                    wa_id: Some(res.message_id.to_string()),
                                                                    ok: true,
                                                                    error: None,
                                                                },
                                                            ),
                                                            Err(err) => emit(
                                                                &tx,
                                                                &wk,
                                                                LiveEvent::MessageSent {
                                                                    account_id,
                                                                    local_msg_id,
                                                                    wa_id: None,
                                                                    ok: false,
                                                                    error: Some(err.to_string()),
                                                                },
                                                            ),
                                                        }
                                                    }
                                                    Err(err) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::MessageSent {
                                                            account_id,
                                                            local_msg_id,
                                                            wa_id: None,
                                                            ok: false,
                                                            error: Some(format!("Voice upload failed: {err}")),
                                                        },
                                                    ),
                                                }
                                            }
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: None,
                                                    ok: false,
                                                    error: Some(format!("Invalid recipient JID: {err}")),
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MessageSent {
                                            account_id,
                                            local_msg_id,
                                            wa_id: None,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::DownloadMedia {
                                account_id,
                                chat_jid,
                                wa_id,
                                spec,
                                save_to_downloads,
                                auto_play_voice,
                                silent,
                                outgoing,
                                sender_jid,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let ext = extension_for_media(
                                            spec.kind,
                                            &spec.mimetype,
                                            spec.filename.as_deref(),
                                        );
                                        let cache_path = media_cache_path(
                                            account_id,
                                            &wa_id,
                                            &ext,
                                            false,
                                        );
                                        let filename = sanitize_download_filename(
                                            spec.filename
                                                .as_deref()
                                                .filter(|s| !s.trim().is_empty())
                                                .unwrap_or(&format!("media_{wa_id}.{ext}")),
                                            &ext,
                                        );
                                        if !wa_id.is_empty() && cache_path.is_file() {
                                            let cached_ok = if save_to_downloads.is_some() {
                                                std::fs::read(&cache_path).ok().and_then(|existing| {
                                                    is_valid_cached_media_bytes(spec.kind, &existing)
                                                        .then(|| {
                                                            let sz = existing.len() as u64;
                                                            let saved_dl =
                                                                write_optional_download_copy(
                                                                    save_to_downloads.as_deref(),
                                                                    &filename,
                                                                    &existing,
                                                                );
                                                            (sz, saved_dl)
                                                        })
                                                })
                                            } else {
                                                cached_media_file_size_if_valid(
                                                    spec.kind,
                                                    &cache_path,
                                                )
                                                .map(|sz| (sz, None))
                                            };
                                            if let Some((size_bytes, saved_dl)) = cached_ok {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MediaDownloaded {
                                                        account_id,
                                                        chat_jid,
                                                        wa_id,
                                                        local_path: cache_path,
                                                        saved_download_path: saved_dl,
                                                        filename,
                                                        size_bytes,
                                                        auto_play_voice,
                                                        refreshed_direct_path: None,
                                                    },
                                                );
                                                return;
                                            }
                                        }
                                        let mtype = match spec.kind {
                                            MediaKind::Image => MediaType::Image,
                                            MediaKind::Video => MediaType::Video,
                                            MediaKind::Audio => MediaType::Audio,
                                            MediaKind::Document => MediaType::Document,
                                            MediaKind::Sticker => MediaType::Sticker,
                                        };
                                        let initial_dp =
                                            normalize_direct_path(Some(&spec.direct_path), None)
                                                .unwrap_or_else(|| spec.direct_path.clone());
                                        let params = DownloadParams::encrypted(
                                            initial_dp,
                                            &spec.media_key,
                                            &spec.file_sha256,
                                            &spec.file_enc_sha256,
                                            spec.file_length,
                                            mtype,
                                        );
                                        let limits = DownloadLimits::new(
                                            64 * 1024 * 1024,
                                            64 * 1024 * 1024,
                                        );
                                        let download_result = match params {
                                            Ok(p) => match client.download(&p, limits).await {
                                                Ok(bytes) => Ok((bytes, None)),
                                                Err(first_err) => {
                                                    if let Some(fresh_dp) =
                                                        try_media_reupload_direct_path(
                                                            &client,
                                                            &chat_jid,
                                                            &wa_id,
                                                            outgoing,
                                                            sender_jid.as_deref(),
                                                            &spec.media_key,
                                                        )
                                                        .await
                                                    {
                                                        match DownloadParams::encrypted(
                                                            fresh_dp.clone(),
                                                            &spec.media_key,
                                                            &spec.file_sha256,
                                                            &spec.file_enc_sha256,
                                                            spec.file_length,
                                                            mtype,
                                                        ) {
                                                            Ok(retry_p) => match client
                                                                .download(&retry_p, limits)
                                                                .await
                                                            {
                                                                Ok(bytes) => {
                                                                    Ok((bytes, Some(fresh_dp)))
                                                                }
                                                                Err(_) => Err(format!(
                                                                    "Download failed: {first_err}"
                                                                )),
                                                            },
                                                            Err(_) => Err(format!(
                                                                "Download failed: {first_err}"
                                                            )),
                                                        }
                                                    } else {
                                                        Err(format!("Download failed: {first_err}"))
                                                    }
                                                }
                                            },
                                            Err(err) => Err(format!("Invalid media metadata: {err}")),
                                        };
                                        match download_result {
                                            Ok((bytes, refreshed_direct_path)) => {
                                                if let Some(parent) = cache_path.parent() {
                                                    let _ = crate::model::ensure_private_dir(parent);
                                                }
                                                let tmp_seq =
                                                    MEDIA_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
                                                let tmp_path = cache_path.with_extension(format!(
                                                    "{ext}.tmp.{}.{tmp_seq}",
                                                    std::process::id()
                                                ));
                                                let write_res =
                                                    crate::model::write_private_file(&tmp_path, &bytes)
                                                        .and_then(|()| {
                                                            std::fs::rename(&tmp_path, &cache_path)
                                                                .or_else(|_| {
                                                                    let _ = std::fs::remove_file(
                                                                        &tmp_path,
                                                                    );
                                                                    crate::model::write_private_file(
                                                                        &cache_path,
                                                                        &bytes,
                                                                    )
                                                                })
                                                        });
                                                if let Err(err) = write_res {
                                                    let _ = std::fs::remove_file(&tmp_path);
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::MediaDownloadFailed {
                                                            account_id,
                                                            wa_id,
                                                            error: format!("Save failed: {err}"),
                                                            silent,
                                                        },
                                                    );
                                                    return;
                                                }
                                                let saved_dl = write_optional_download_copy(
                                                    save_to_downloads.as_deref(),
                                                    &filename,
                                                    &bytes,
                                                );
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MediaDownloaded {
                                                        account_id,
                                                        chat_jid,
                                                        wa_id,
                                                        local_path: cache_path,
                                                        saved_download_path: saved_dl,
                                                        filename,
                                                        size_bytes: bytes.len() as u64,
                                                        auto_play_voice,
                                                        refreshed_direct_path,
                                                    },
                                                );
                                            }
                                            Err(error) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MediaDownloadFailed {
                                                    account_id,
                                                    wa_id,
                                                    error,
                                                    silent,
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MediaDownloadFailed {
                                            account_id,
                                            wa_id,
                                            error: "Account session is offline.".to_owned(),
                                            silent,
                                        },
                                    );
                                }
                            }
                            LiveCommand::MarkRead {
                                account_id,
                                jid,
                                wa_ids,
                                sender_jid,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    tokio::spawn(async move {
                                        if let Ok(target) = jid.parse::<Jid>() {
                                            let sender_parsed =
                                                sender_jid.as_deref().and_then(|s| s.parse::<Jid>().ok());
                                            let refs: Vec<&str> =
                                                wa_ids.iter().map(|s| s.as_str()).collect();
                                            let _ = client
                                                .mark_as_read(&target, sender_parsed.as_ref(), &refs)
                                                .await;
                                        }
                                    });
                                }
                            }
                            LiveCommand::SyncContactsAndGroups { account_id } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        // 1. Replay ALL phonebook contacts from WhatsApp app-state so
                                        // saved names (full_name / first_name) arrive via ContactUpdate.
                                        let sync_timeout = std::time::Duration::from_secs(45);
                                        let res1 = tokio::time::timeout(
                                            sync_timeout,
                                            client.resync_app_state(
                                                [WAPatchName::CriticalUnblockLow],
                                                AppStateResyncMode::Snapshot,
                                            ),
                                        )
                                        .await;
                                        let mut synced = matches!(
                                            &res1,
                                            Ok(Ok(rep)) if rep.synced.contains(&WAPatchName::CriticalUnblockLow)
                                        );
                                        if res1.is_err() {
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "WARN",
                                                    message: format!(
                                                        "Contact app-state sync timed out on account #{account_id}."
                                                    ),
                                                },
                                            );
                                        } else if !synced {
                                            tokio::time::sleep(std::time::Duration::from_secs(3))
                                                .await;
                                            let res2 = tokio::time::timeout(
                                                sync_timeout,
                                                client.resync_app_state(
                                                    [WAPatchName::CriticalUnblockLow],
                                                    AppStateResyncMode::Snapshot,
                                                ),
                                            )
                                            .await;
                                            synced = matches!(
                                                &res2,
                                                Ok(Ok(rep)) if rep.synced.contains(&WAPatchName::CriticalUnblockLow)
                                            );
                                            if !synced {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::Log {
                                                        level: "WARN",
                                                        message: format!(
                                                            "Contact app-state resync did not complete on account #{account_id}."
                                                        ),
                                                    },
                                                );
                                            }
                                        }

                                        // 2. Fetch all participating groups to populate group titles
                                        // and member counts immediately.
                                        if let Ok(groups) = client.groups().list_participating().await {
                                            for g in groups {
                                                let gjid = g.id.to_non_ad().to_string();
                                                if let Some(ref subj) = g.subject {
                                                    cache_bg_chat_name(account_id, &gjid, subj);
                                                }
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::ContactDetails {
                                                        account_id,
                                                        jid: gjid,
                                                        pn_jid: None,
                                                        lid_jid: None,
                                                        display_name: g.subject,
                                                        about: None,
                                                        is_business: false,
                                                        participant_count: g.participant_count,
                                                        participants: Vec::new(),
                                                    },
                                                );
                                            }
                                        }

                                        if let Ok(priv_settings) =
                                            client.fetch_privacy_settings().await
                                        {
                                            use whatsapp_rust::wacore::iq::privacy::{
                                                PrivacyCategory, PrivacyValue,
                                            };
                                            let enabled = !matches!(
                                                priv_settings
                                                    .get_value(&PrivacyCategory::ReadReceipts),
                                                Some(PrivacyValue::None)
                                            );
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::ServerReadReceiptsState {
                                                    account_id,
                                                    enabled,
                                                },
                                            );
                                            let last_seen_enabled = !matches!(
                                                priv_settings.get_value(&PrivacyCategory::Last),
                                                Some(PrivacyValue::None)
                                            );
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::ServerLastSeenState {
                                                    account_id,
                                                    enabled: last_seen_enabled,
                                                },
                                            );
                                        }
                                        emit(
                                            &tx,
                                            &wk,
                                            LiveEvent::ContactsSyncComplete { account_id, synced },
                                        );
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::ContactsSyncComplete {
                                            account_id,
                                            synced: false,
                                        },
                                    );
                                }
                            }
                            LiveCommand::SyncServerReadReceipts {
                                account_id,
                                ensure_enabled,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        use whatsapp_rust::wacore::iq::privacy::{
                                            PrivacyCategory, PrivacyValue,
                                        };
                                        if let Ok(settings) =
                                            client.fetch_privacy_settings().await
                                        {
                                            let mut enabled = !matches!(
                                                settings.get_value(&PrivacyCategory::ReadReceipts),
                                                Some(PrivacyValue::None)
                                            );
                                            if !enabled && ensure_enabled {
                                                if client
                                                    .set_privacy_setting(
                                                        PrivacyCategory::ReadReceipts,
                                                        PrivacyValue::All,
                                                    )
                                                    .await
                                                    .is_ok()
                                                {
                                                    enabled = true;
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::Log {
                                                            level: "INFO",
                                                            message: "Enabled WhatsApp server read receipts so you can see others' colored ticks.".to_owned(),
                                                        },
                                                    );
                                                }
                                            }
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::ServerReadReceiptsState {
                                                    account_id,
                                                    enabled,
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                            LiveCommand::SetPresenceMode {
                                account_id,
                                hide_online,
                            } => {
                                set_hide_my_online_status(hide_online);
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    client.set_presence_policy(if hide_online {
                                        PresencePolicy::Manual
                                    } else {
                                        PresencePolicy::Automatic
                                    });
                                    tokio::spawn(async move {
                                        if hide_online {
                                            let _ = client.presence().set_unavailable().await;
                                        } else {
                                            let _ = client.presence().set_available().await;
                                        }
                                    });
                                }
                            }
                            LiveCommand::SyncServerLastSeen {
                                account_id,
                                ensure_enabled,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        use whatsapp_rust::wacore::iq::privacy::{
                                            PrivacyCategory, PrivacyValue,
                                        };
                                        if let Ok(settings) =
                                            client.fetch_privacy_settings().await
                                        {
                                            let mut enabled = !matches!(
                                                settings.get_value(&PrivacyCategory::Last),
                                                Some(PrivacyValue::None)
                                            );
                                            if !enabled && ensure_enabled {
                                                if client
                                                    .set_privacy_setting(
                                                        PrivacyCategory::Last,
                                                        PrivacyValue::Contacts,
                                                    )
                                                    .await
                                                    .is_ok()
                                                {
                                                    enabled = true;
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::Log {
                                                            level: "INFO",
                                                            message: "Enabled WhatsApp server last-seen sharing for Contacts so others' last seen reaches OnyxHub.".to_owned(),
                                                        },
                                                    );
                                                }
                                            }
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::ServerLastSeenState {
                                                    account_id,
                                                    enabled,
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                            LiveCommand::EnrichChats {
                                account_id,
                                targets,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        // Batch-fetch DM user info (PN/LID mapping, About status, Business verified name)
                                        let mut dm_jids = Vec::new();
                                        for (jid_s, alt_s, is_group) in &targets {
                                            if !is_group {
                                                let preferred = alt_s
                                                    .as_deref()
                                                    .filter(|s| s.ends_with("@s.whatsapp.net"))
                                                    .unwrap_or(jid_s.as_str());
                                                if let Ok(j) = preferred.parse::<Jid>() {
                                                    dm_jids.push(j);
                                                }
                                            }
                                        }
                                        for chunk in dm_jids.chunks(25) {
                                            if let Ok(map) = client.contacts().get_user_info(chunk).await {
                                                for (jid, info) in map {
                                                    let verified = info
                                                        .verified_name
                                                        .as_ref()
                                                        .and_then(|v| v.name.clone())
                                                        .filter(|s| !s.trim().is_empty());
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::ContactDetails {
                                                            account_id,
                                                            jid: jid.to_string(),
                                                            pn_jid: info.pn_jid.map(|j| j.to_string()),
                                                            lid_jid: info.lid.map(|j| j.to_string()),
                                                            display_name: verified,
                                                            about: info
                                                                .status
                                                                .filter(|s| !s.trim().is_empty()),
                                                            is_business: info.is_business,
                                                            participant_count: None,
                                                            participants: Vec::new(),
                                                        },
                                                    );
                                                }
                                            }
                                        }

                                        // Fetch profile pictures for up to 24 visible chats
                                        for (jid_s, alt_s, is_group) in targets.into_iter().take(24) {
                                            let lookup_jid = alt_s
                                                .as_deref()
                                                .filter(|s| !is_group && s.ends_with("@s.whatsapp.net"))
                                                .unwrap_or(jid_s.as_str());
                                            if let Ok(parsed) = lookup_jid.parse::<Jid>() {
                                                if let Some(path) =
                                                    fetch_and_cache_avatar(&client, account_id, &parsed, is_group, false)
                                                        .await
                                                {
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::AvatarLoaded {
                                                            account_id,
                                                            jid: jid_s,
                                                            path,
                                                        },
                                                    );
                                                }
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::FetchContactDetails {
                                account_id,
                                jid,
                                alt_jid,
                                is_group,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let lookup_str = alt_jid
                                            .as_deref()
                                            .filter(|s| !is_group && s.ends_with("@s.whatsapp.net"))
                                            .unwrap_or(jid.as_str());
                                        let Ok(parsed) = lookup_str.parse::<Jid>() else {
                                            return;
                                        };

                                        if is_group {
                                            if let Ok(meta) = client.groups().fetch_metadata(&parsed).await {
                                                if let Some(ref subj) = meta.subject {
                                                    cache_bg_chat_name(account_id, &jid, subj);
                                                }
                                                let count = meta.participants.len() as u32;
                                                let lookup_jids: Vec<Jid> = meta
                                                    .participants
                                                    .iter()
                                                    .take(100)
                                                    .map(|p| {
                                                        p.phone_number
                                                            .as_ref()
                                                            .unwrap_or(&p.jid)
                                                            .to_non_ad()
                                                    })
                                                    .collect();
                                                let info_map = if !lookup_jids.is_empty() {
                                                    client
                                                        .contacts()
                                                        .get_user_info(&lookup_jids)
                                                        .await
                                                        .unwrap_or_default()
                                                } else {
                                                    HashMap::new()
                                                };
                                                let members: Vec<GroupMember> = meta
                                                    .participants
                                                    .iter()
                                                    .map(|p| {
                                                        let jid_str = p.jid.to_non_ad().to_string();
                                                        let mut phone_jid = p
                                                            .phone_number
                                                            .as_ref()
                                                            .map(|j| j.to_non_ad().to_string())
                                                            .or_else(|| {
                                                                jid_str
                                                                    .ends_with("@s.whatsapp.net")
                                                                    .then(|| jid_str.clone())
                                                            });
                                                        let mut lid_jid = p
                                                            .lid
                                                            .as_ref()
                                                            .map(|j| j.to_non_ad().to_string())
                                                            .or_else(|| {
                                                                jid_str
                                                                    .ends_with("@lid")
                                                                    .then(|| jid_str.clone())
                                                            });
                                                        let lookup_key = p
                                                            .phone_number
                                                            .as_ref()
                                                            .unwrap_or(&p.jid)
                                                            .to_non_ad();
                                                        let mut display_name = p
                                                            .username
                                                            .as_ref()
                                                            .map(|u| u.to_string())
                                                            .filter(|s| !s.trim().is_empty());
                                                        if let Some(uinfo) = info_map
                                                            .get(&lookup_key)
                                                            .or_else(|| info_map.get(&p.jid.to_non_ad()))
                                                        {
                                                            if phone_jid.is_none() {
                                                                phone_jid = uinfo
                                                                    .pn_jid
                                                                    .as_ref()
                                                                    .map(|j| j.to_non_ad().to_string());
                                                            }
                                                            if lid_jid.is_none() {
                                                                lid_jid = uinfo
                                                                    .lid
                                                                    .as_ref()
                                                                    .map(|j| j.to_non_ad().to_string());
                                                            }
                                                            if display_name.is_none() {
                                                                display_name = uinfo
                                                                    .verified_name
                                                                    .as_ref()
                                                                    .and_then(|v| v.name.clone())
                                                                    .filter(|s| !s.trim().is_empty());
                                                            }
                                                        }
                                                        GroupMember {
                                                            jid: jid_str,
                                                            phone_jid,
                                                            lid_jid,
                                                            display_name,
                                                            is_admin: p.is_admin(),
                                                        }
                                                    })
                                                    .collect();
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::ContactDetails {
                                                        account_id,
                                                        jid: jid.clone(),
                                                        pn_jid: None,
                                                        lid_jid: None,
                                                        display_name: meta.subject,
                                                        about: meta
                                                            .description
                                                            .filter(|s| !s.trim().is_empty()),
                                                        is_business: false,
                                                        participant_count: Some(count),
                                                        participants: members,
                                                    },
                                                );
                                            }
                                        } else {
                                            let _ = client.presence().subscribe(parsed.clone()).await;
                                            if let Ok(map) = client
                                                .contacts()
                                                .get_user_info(std::slice::from_ref(&parsed))
                                                .await
                                            {
                                                if let Some(info) = map.values().next() {
                                                    let verified = info
                                                        .verified_name
                                                        .as_ref()
                                                        .and_then(|v| v.name.clone())
                                                        .filter(|s| !s.trim().is_empty());
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::ContactDetails {
                                                            account_id,
                                                            jid: jid.clone(),
                                                            pn_jid: info
                                                                .pn_jid
                                                                .as_ref()
                                                                .map(|j| j.to_string()),
                                                            lid_jid: info
                                                                .lid
                                                                .as_ref()
                                                                .map(|j| j.to_string()),
                                                            display_name: verified,
                                                            about: info
                                                                .status
                                                                .clone()
                                                                .filter(|s| !s.trim().is_empty()),
                                                            is_business: info.is_business,
                                                            participant_count: None,
                                                            participants: Vec::new(),
                                                        },
                                                    );
                                                }
                                            }
                                        }

                                        if let Some(path) =
                                            fetch_and_cache_avatar(&client, account_id, &parsed, is_group, true)
                                                .await
                                        {
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::AvatarLoaded {
                                                    account_id,
                                                    jid,
                                                    path,
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                            LiveCommand::FetchHistory {
                                account_id,
                                chat_jid,
                                anchor_msg_id,
                                anchor_from_me,
                                anchor_timestamp_ms,
                                count,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        match chat_jid.parse::<Jid>() {
                                            Ok(parsed) => match client
                                                .fetch_message_history(
                                                    &parsed,
                                                    &anchor_msg_id,
                                                    anchor_from_me,
                                                    anchor_timestamp_ms,
                                                    count,
                                                )
                                                .await
                                            {
                                                Ok(_) => {
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::Log {
                                                            level: "INFO",
                                                            message: format!(
                                                                "Requested on-demand history ({count} msgs) for {chat_jid}."
                                                            ),
                                                        },
                                                    );
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::HistoryFetchResult {
                                                            account_id,
                                                            chat_jid,
                                                            ok: true,
                                                            error: None,
                                                        },
                                                    );
                                                }
                                                Err(err) => {
                                                    let err_str = err.to_string();
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::Log {
                                                            level: "WARN",
                                                            message: format!(
                                                                "On-demand history request for {chat_jid} failed: {err_str}"
                                                            ),
                                                        },
                                                    );
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::HistoryFetchResult {
                                                            account_id,
                                                            chat_jid,
                                                            ok: false,
                                                            error: Some(err_str),
                                                        },
                                                    );
                                                }
                                            },
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::HistoryFetchResult {
                                                    account_id,
                                                    chat_jid,
                                                    ok: false,
                                                    error: Some(err.to_string()),
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::HistoryFetchResult {
                                            account_id,
                                            chat_jid,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::EditMessage {
                                account_id,
                                chat_jid,
                                wa_id,
                                new_text,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let Ok(jid) = chat_jid.parse::<Jid>() else {
                                            return;
                                        };
                                        let mut msg = wa::Message::default();
                                        msg.conversation = Some(new_text);
                                        match client
                                            .edit_message_raw(
                                                jid,
                                                wa_id,
                                                msg,
                                                whatsapp_rust::EditOptions::default(),
                                            )
                                            .await
                                        {
                                            Ok(_) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "INFO",
                                                    message: "Edited message synced to WhatsApp."
                                                        .to_owned(),
                                                },
                                            ),
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "WARN",
                                                    message: format!(
                                                        "WhatsApp message edit failed: {err}"
                                                    ),
                                                },
                                            ),
                                        }
                                    });
                                }
                            }
                            LiveCommand::RevokeMessage {
                                account_id,
                                chat_jid,
                                wa_id,
                                from_me,
                                sender_jid,
                                for_everyone,
                                timestamp_secs,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let Ok(jid) = chat_jid.parse::<Jid>() else {
                                            return;
                                        };
                                        if for_everyone && from_me {
                                            match client
                                                .revoke_message_raw(
                                                    &jid,
                                                    &wa_id,
                                                    whatsapp_rust::send::RevokeType::Sender,
                                                )
                                                .await
                                            {
                                                Ok(_) => emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::Log {
                                                        level: "INFO",
                                                        message:
                                                            "Deleted message for everyone on WhatsApp."
                                                                .to_owned(),
                                                    },
                                                ),
                                                Err(err) => emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::Log {
                                                        level: "WARN",
                                                        message: format!(
                                                            "WhatsApp delete-for-everyone failed: {err}"
                                                        ),
                                                    },
                                                ),
                                            }
                                        } else if let Ok(mid) = whatsapp_rust::MessageId::new(wa_id) {
                                            let sender_parsed = sender_jid
                                                .as_deref()
                                                .and_then(|s| s.parse::<Jid>().ok());
                                            if let Ok(mref) = whatsapp_rust::MessageRef::new(
                                                &jid,
                                                mid,
                                                sender_parsed.as_ref(),
                                                from_me,
                                            ) {
                                                let _ = client
                                                    .chat_actions()
                                                    .delete_message_for_me(
                                                        &mref,
                                                        true,
                                                        (timestamp_secs > 0)
                                                            .then_some(timestamp_secs),
                                                    )
                                                    .await;
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::SendReaction {
                                account_id,
                                chat_jid,
                                wa_id,
                                from_me,
                                sender_jid,
                                emoji,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let Ok(jid) = chat_jid.parse::<Jid>() else {
                                            return;
                                        };
                                        let Ok(mid) = whatsapp_rust::MessageId::new(wa_id) else {
                                            return;
                                        };
                                        let sender_parsed = sender_jid
                                            .as_deref()
                                            .and_then(|s| s.parse::<Jid>().ok());
                                        if let Ok(mref) = whatsapp_rust::MessageRef::new(
                                            &jid,
                                            mid,
                                            sender_parsed.as_ref(),
                                            from_me,
                                        ) {
                                            if let Err(err) =
                                                client.send_reaction(&mref, &emoji).await
                                            {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::Log {
                                                        level: "WARN",
                                                        message: format!(
                                                            "WhatsApp reaction failed: {err}"
                                                        ),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::RecoverMissedMessages {
                                account_id,
                                db_path,
                                known_wa_ids,
                                filter_chat_jids,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let now_secs = chrono::Utc::now().timestamp();
                                        let min_ts = now_secs.saturating_sub(72 * 3600);
                                        let db_copy = db_path.clone();
                                        let Ok((own_users, rows)) =
                                            tokio::task::spawn_blocking(move || {
                                                query_recent_msg_secrets(&db_copy, min_ts)
                                            })
                                            .await
                                        else {
                                            return;
                                        };
                                        let mut candidates = Vec::new();
                                        let mut seen_ids = HashSet::new();
                                        for (chat_s, sender_s, msg_id, msg_ts) in rows {
                                            if msg_id.is_empty()
                                                || known_wa_ids.contains(&msg_id)
                                                || !seen_ids.insert(msg_id.clone())
                                            {
                                                continue;
                                            }
                                            if chat_s == "status@broadcast"
                                                || chat_s.ends_with("@newsletter")
                                            {
                                                continue;
                                            }
                                            if let Some(filter) = filter_chat_jids.as_ref() {
                                                let norm_chat = chat_s
                                                    .parse::<Jid>()
                                                    .map(|j| j.to_non_ad().to_string())
                                                    .unwrap_or_else(|_| chat_s.clone());
                                                if !filter.contains(&norm_chat)
                                                    && !filter.contains(&chat_s)
                                                {
                                                    continue;
                                                }
                                            }
                                            candidates.push((chat_s, sender_s, msg_id, msg_ts));
                                            if candidates.len() >= 30 {
                                                break;
                                            }
                                        }
                                        if candidates.is_empty() {
                                            return;
                                        }
                                        let mut requested = 0usize;
                                        for (chat_s, sender_s, msg_id, msg_ts) in candidates {
                                            let Ok(chat_jid) = chat_s.parse::<Jid>() else {
                                                continue;
                                            };
                                            let Ok(sender_jid) = sender_s.parse::<Jid>() else {
                                                continue;
                                            };
                                            let chat_non_ad = chat_jid.to_non_ad();
                                            let sender_non_ad = sender_jid.to_non_ad();
                                            let is_group = chat_s.ends_with("@g.us");
                                            let is_from_me = own_users
                                                .iter()
                                                .any(|u| !u.is_empty() && u == sender_non_ad.user);
                                            let info = MessageInfo {
                                                id: msg_id.into(),
                                                timestamp: from_secs_or_now(msg_ts),
                                                source: MessageSource {
                                                    chat: chat_non_ad,
                                                    sender: sender_non_ad,
                                                    is_from_me,
                                                    is_group,
                                                    ..Default::default()
                                                },
                                                ..Default::default()
                                            };
                                            let info_arc = Arc::new(info);
                                            if client
                                                .send_pdo_placeholder_resend_request(&info_arc)
                                                .await
                                                .is_ok()
                                            {
                                                requested += 1;
                                            }
                                            tokio::time::sleep(std::time::Duration::from_millis(
                                                120,
                                            ))
                                            .await;
                                        }
                                        if requested > 0 {
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "INFO",
                                                    message: format!(
                                                        "Requested recovery of {requested} missed message(s) from primary phone."
                                                    ),
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                            LiveCommand::CreatePoll {
                                account_id,
                                jid,
                                question,
                                options,
                                multi_select,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    let poll_secrets = sess.poll_secrets.clone();
                                    tokio::spawn(async move {
                                        let Ok(target) = jid.parse::<Jid>() else {
                                            return;
                                        };
                                        let selectable = if multi_select { 0 } else { 1 };
                                        match client
                                            .polls()
                                            .create(target, &question, &options, selectable)
                                            .await
                                        {
                                            Ok(created) => {
                                                let wa_id = created.send_result().message_id.to_string();
                                                let creator_jid = created.creator().to_string();
                                                let secret = created.secret().as_bytes().to_vec();
                                                if let Ok(mut guard) = poll_secrets.lock() {
                                                    if guard.len() > 256 {
                                                        guard.clear();
                                                    }
                                                    guard.insert(
                                                        wa_id.clone(),
                                                        (
                                                            creator_jid.clone(),
                                                            secret.clone(),
                                                            options.clone(),
                                                        ),
                                                    );
                                                }
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::PollCreated {
                                                        account_id,
                                                        chat_jid: jid,
                                                        wa_id,
                                                        question,
                                                        options,
                                                        selectable_count: selectable,
                                                        secret,
                                                        creator_jid,
                                                    },
                                                );
                                            }
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "WARN",
                                                    message: format!("Create poll failed: {err}"),
                                                },
                                            ),
                                        }
                                    });
                                }
                            }
                            LiveCommand::VotePoll {
                                account_id,
                                chat_jid,
                                poll_msg_id,
                                creator_jid,
                                secret,
                                selected_options,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let (Ok(chat), Ok(creator)) =
                                            (chat_jid.parse::<Jid>(), creator_jid.parse::<Jid>())
                                        else {
                                            return;
                                        };
                                        match client
                                            .polls()
                                            .vote_raw(
                                                chat,
                                                &poll_msg_id,
                                                &creator,
                                                &secret,
                                                &selected_options,
                                            )
                                            .await
                                        {
                                            Ok(_) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "INFO",
                                                    message: "Poll vote sent to WhatsApp.".to_owned(),
                                                },
                                            ),
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "WARN",
                                                    message: format!("Poll vote failed: {err}"),
                                                },
                                            ),
                                        }
                                    });
                                }
                            }
                            LiveCommand::SendLocation {
                                account_id,
                                local_msg_id,
                                jid,
                                lat,
                                lon,
                                name,
                                address,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let target = match jid.parse::<Jid>() {
                                            Ok(t) => t,
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MessageSent {
                                                        account_id,
                                                        local_msg_id,
                                                        wa_id: None,
                                                        ok: false,
                                                        error: Some(format!("Invalid recipient JID: {err}")),
                                                    },
                                                );
                                                return;
                                            }
                                        };
                                        let mut loc = wa::message::LocationMessage::default();
                                        loc.degrees_latitude = Some(lat);
                                        loc.degrees_longitude = Some(lon);
                                        loc.name = name;
                                        loc.address = address;
                                        let mut wa_msg = wa::Message::default();
                                        wa_msg.location_message = MessageField::some(loc);
                                        match client.send_message(target, wa_msg).await {
                                            Ok(res) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: Some(res.message_id.to_string()),
                                                    ok: true,
                                                    error: None,
                                                },
                                            ),
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: None,
                                                    ok: false,
                                                    error: Some(err.to_string()),
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MessageSent {
                                            account_id,
                                            local_msg_id,
                                            wa_id: None,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::SendSticker {
                                account_id,
                                local_msg_id,
                                jid,
                                file_path,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let target = match jid.parse::<Jid>() {
                                            Ok(t) => t,
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MessageSent {
                                                        account_id,
                                                        local_msg_id,
                                                        wa_id: None,
                                                        ok: false,
                                                        error: Some(format!("Invalid recipient JID: {err}")),
                                                    },
                                                );
                                                return;
                                            }
                                        };
                                        let Ok(bytes) = tokio::fs::read(&file_path).await else {
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: None,
                                                    ok: false,
                                                    error: Some(
                                                        "Could not read cached sticker file."
                                                            .to_owned(),
                                                    ),
                                                },
                                            );
                                            return;
                                        };
                                        let file_len = bytes.len() as u64;
                                        match client
                                            .upload(
                                                bytes,
                                                MediaType::Sticker,
                                                UploadOptions::default(),
                                            )
                                            .await
                                        {
                                            Ok(up) => {
                                                let mut sm = wa::message::StickerMessage::default();
                                                sm.url = Some(up.url);
                                                sm.direct_path = Some(up.direct_path);
                                                sm.media_key = Some(up.media_key.to_vec());
                                                sm.file_sha256 = Some(up.file_sha256.to_vec());
                                                sm.file_enc_sha256 =
                                                    Some(up.file_enc_sha256.to_vec());
                                                sm.file_length = Some(up.file_length.max(file_len));
                                                sm.media_key_timestamp =
                                                    Some(up.media_key_timestamp);
                                                sm.mimetype = Some("image/webp".to_owned());
                                                sm.is_animated = Some(false);
                                                let mut wa_msg = wa::Message::default();
                                                wa_msg.sticker_message = MessageField::some(sm);
                                                match client.send_message(target, wa_msg).await {
                                                    Ok(res) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::MessageSent {
                                                            account_id,
                                                            local_msg_id,
                                                            wa_id: Some(res.message_id.to_string()),
                                                            ok: true,
                                                            error: None,
                                                        },
                                                    ),
                                                    Err(err) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::MessageSent {
                                                            account_id,
                                                            local_msg_id,
                                                            wa_id: None,
                                                            ok: false,
                                                            error: Some(err.to_string()),
                                                        },
                                                    ),
                                                }
                                            }
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::MessageSent {
                                                    account_id,
                                                    local_msg_id,
                                                    wa_id: None,
                                                    ok: false,
                                                    error: Some(format!(
                                                        "Sticker upload failed: {err}"
                                                    )),
                                                },
                                            ),
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::MessageSent {
                                            account_id,
                                            local_msg_id,
                                            wa_id: None,
                                            ok: false,
                                            error: Some("Account session is offline.".to_owned()),
                                        },
                                    );
                                }
                            }
                            LiveCommand::CreateGroup {
                                account_id,
                                subject,
                                participants,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let mut p_opts = Vec::new();
                                        for raw in &participants {
                                            let trimmed = raw.trim();
                                            let jid_str = if trimmed.contains('@') {
                                                trimmed.to_owned()
                                            } else {
                                                let d: String = trimmed
                                                    .chars()
                                                    .filter(|c| c.is_ascii_digit())
                                                    .collect();
                                                if d.len() < 7 {
                                                    continue;
                                                }
                                                format!("{d}@s.whatsapp.net")
                                            };
                                            if let Ok(pj) = jid_str.parse::<Jid>() {
                                                p_opts.push(GroupParticipantOptions::new(pj));
                                            }
                                        }
                                        let mut opts = GroupCreateOptions::new(subject.clone());
                                        opts.participants = p_opts;
                                        match client.groups().create_group(opts).await {
                                            Ok(created) => {
                                                let gjid =
                                                    created.metadata.id.to_non_ad().to_string();
                                                let final_subj = created
                                                    .metadata
                                                    .subject
                                                    .unwrap_or_else(|| subject.clone());
                                                cache_bg_chat_name(account_id, &gjid, &final_subj);
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupCreated {
                                                        account_id,
                                                        group_jid: created.metadata.id.to_string(),
                                                        subject: final_subj,
                                                    },
                                                );
                                            }
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::GroupAdminResult {
                                                    account_id,
                                                    group_jid: String::new(),
                                                    message: format!(
                                                        "Could not create group: {err}"
                                                    ),
                                                    left_group: false,
                                                },
                                            ),
                                        }
                                    });
                                }
                            }
                            LiveCommand::GroupAdminAction {
                                account_id,
                                group_jid,
                                op,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let Ok(gjid) = group_jid.parse::<Jid>() else {
                                            return;
                                        };
                                        let parse_member = |raw: &str| -> Option<Jid> {
                                            let t = raw.trim();
                                            if t.contains('@') {
                                                t.parse::<Jid>().ok()
                                            } else {
                                                let d: String = t
                                                    .chars()
                                                    .filter(|c| c.is_ascii_digit())
                                                    .collect();
                                                (d.len() >= 7)
                                                    .then(|| format!("{d}@s.whatsapp.net"))
                                                    .and_then(|s| s.parse::<Jid>().ok())
                                            }
                                        };
                                        match op {
                                            GroupAdminOp::SetSubject(subj) => {
                                                let cached_subj = subj.clone();
                                                let msg = match GroupSubject::new(subj) {
                                                    Ok(gs) => match client
                                                        .groups()
                                                        .set_subject(gjid.clone(), gs)
                                                        .await
                                                    {
                                                        Ok(()) => {
                                                            cache_bg_chat_name(
                                                                account_id,
                                                                &group_jid,
                                                                &cached_subj,
                                                            );
                                                            "Group name updated.".to_owned()
                                                        }
                                                        Err(e) => {
                                                            format!("Failed to rename group: {e}")
                                                        }
                                                    },
                                                    Err(e) => format!("Invalid group name: {e}"),
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::SetDescription(desc) => {
                                                let gd_res = if desc.trim().is_empty() {
                                                    Ok(None)
                                                } else {
                                                    GroupDescription::new(desc).map(Some)
                                                };
                                                let msg = match gd_res {
                                                    Ok(gd) => match client
                                                        .groups()
                                                        .set_description(
                                                            gjid.clone(),
                                                            gd,
                                                            PreviousDescription::Resolve,
                                                        )
                                                        .await
                                                    {
                                                        Ok(()) => {
                                                            "Group description updated.".to_owned()
                                                        }
                                                        Err(e) => format!(
                                                            "Failed to update description: {e}"
                                                        ),
                                                    },
                                                    Err(e) => {
                                                        format!("Invalid description: {e}")
                                                    }
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::AddParticipant(who) => {
                                                let msg = if let Some(mj) = parse_member(&who) {
                                                    match client
                                                        .groups()
                                                        .add_participants(gjid.clone(), &[mj])
                                                        .await
                                                    {
                                                        Ok(_) => "Member added.".to_owned(),
                                                        Err(e) => {
                                                            format!("Could not add member: {e}")
                                                        }
                                                    }
                                                } else {
                                                    "Enter a valid phone number with country code."
                                                        .to_owned()
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::RemoveParticipant(who) => {
                                                let msg = if let Some(mj) = parse_member(&who) {
                                                    match client
                                                        .groups()
                                                        .remove_participants(gjid.clone(), &[mj])
                                                        .await
                                                    {
                                                        Ok(_) => "Member removed.".to_owned(),
                                                        Err(e) => {
                                                            format!("Could not remove member: {e}")
                                                        }
                                                    }
                                                } else {
                                                    "Invalid member identifier.".to_owned()
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::PromoteParticipant(who) => {
                                                let msg = if let Some(mj) = parse_member(&who) {
                                                    match client
                                                        .groups()
                                                        .promote_participants(gjid.clone(), &[mj])
                                                        .await
                                                    {
                                                        Ok(_) => "Member promoted to admin."
                                                            .to_owned(),
                                                        Err(e) => format!("Promote failed: {e}"),
                                                    }
                                                } else {
                                                    "Invalid member identifier.".to_owned()
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::DemoteParticipant(who) => {
                                                let msg = if let Some(mj) = parse_member(&who) {
                                                    match client
                                                        .groups()
                                                        .demote_participants(gjid.clone(), &[mj])
                                                        .await
                                                    {
                                                        Ok(_) => "Admin demoted.".to_owned(),
                                                        Err(e) => format!("Demote failed: {e}"),
                                                    }
                                                } else {
                                                    "Invalid member identifier.".to_owned()
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::SetDisappearing(secs) => {
                                                let msg = if !group_jid.ends_with("@g.us") {
                                                    "Disappearing timer is only supported on group chats."
                                                        .to_owned()
                                                } else {
                                                    match client
                                                        .groups()
                                                        .set_ephemeral(gjid.clone(), secs)
                                                        .await
                                                    {
                                                        Ok(()) => if secs == 0 {
                                                            "Disappearing messages turned off."
                                                                .to_owned()
                                                        } else {
                                                            "Disappearing messages timer updated."
                                                                .to_owned()
                                                        },
                                                        Err(e) => format!(
                                                            "Could not update disappearing timer: {e}"
                                                        ),
                                                    }
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: false,
                                                    },
                                                );
                                            }
                                            GroupAdminOp::FetchInviteLink => {
                                                match client
                                                    .groups()
                                                    .get_invite_link(gjid.clone(), false)
                                                    .await
                                                {
                                                    Ok(link) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::GroupInviteLink {
                                                            account_id,
                                                            group_jid,
                                                            link,
                                                        },
                                                    ),
                                                    Err(e) => emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::GroupAdminResult {
                                                            account_id,
                                                            group_jid,
                                                            message: format!(
                                                                "Invite link unavailable: {e}"
                                                            ),
                                                            left_group: false,
                                                        },
                                                    ),
                                                }
                                            }
                                            GroupAdminOp::LeaveGroup => {
                                                let (msg, left) = match client
                                                    .groups()
                                                    .leave(gjid.clone())
                                                    .await
                                                {
                                                    Ok(()) => ("Left group.".to_owned(), true),
                                                    Err(e) => (
                                                        format!("Could not leave group: {e}"),
                                                        false,
                                                    ),
                                                };
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::GroupAdminResult {
                                                        account_id,
                                                        group_jid,
                                                        message: msg,
                                                        left_group: left,
                                                    },
                                                );
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::PostTextStatus {
                                account_id,
                                text,
                                bg_argb,
                                recipient_jids,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let mut recips: Vec<Jid> = recipient_jids
                                            .iter()
                                            .filter_map(|s| s.parse::<Jid>().ok())
                                            .collect();
                                        if let Some(own) = client.pn() {
                                            let own_na = own.to_non_ad();
                                            if !recips.contains(&own_na) {
                                                recips.push(own_na);
                                            }
                                        }
                                        match client
                                            .status()
                                            .send_text(
                                                &text,
                                                bg_argb,
                                                wa::message::extended_text_message::FontType::SYSTEM,
                                                &recips,
                                                StatusSendOptions::default(),
                                            )
                                            .await
                                        {
                                            Ok(_) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "INFO",
                                                    message: "Status update posted to WhatsApp."
                                                        .to_owned(),
                                                },
                                            ),
                                            Err(err) => emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::Log {
                                                    level: "WARN",
                                                    message: format!("Post status failed: {err}"),
                                                },
                                            ),
                                        }
                                    });
                                }
                            }
                            LiveCommand::PostBgGroupNotification {
                                account_id,
                                chat_jid,
                                chat_id,
                                sender_name,
                                acc_label,
                                show_name,
                                body,
                            } => {
                                let norm_jid = normalize_bg_jid(&chat_jid);
                                let cached = BG_NOTIFY_CONFIG
                                    .get()
                                    .and_then(|m| m.lock().ok())
                                    .and_then(|g| {
                                        g.chat_names_by_jid
                                            .get(&(account_id, norm_jid))
                                            .cloned()
                                    });
                                if let Some(group_name) = cached {
                                    let title = if show_name {
                                        format!("{sender_name} · {group_name} · {acc_label}")
                                    } else {
                                        format!("OnyxHub · {acc_label}")
                                    };
                                    dispatch_bg_os_notification(
                                        account_id, chat_id, &chat_jid, title, body,
                                    );
                                } else if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let mut resolved_group: Option<String> = None;
                                        if let Ok(parsed) = chat_jid.parse::<Jid>() {
                                            if let Ok(Ok(meta)) = tokio::time::timeout(
                                                std::time::Duration::from_secs(4),
                                                client.groups().fetch_metadata(&parsed),
                                            )
                                            .await
                                            {
                                                if let Some(subj) = meta
                                                    .subject
                                                    .as_deref()
                                                    .map(str::trim)
                                                    .filter(|s| !is_raw_number_name(s))
                                                    .map(ToOwned::to_owned)
                                                {
                                                    cache_bg_chat_name(
                                                        account_id,
                                                        &chat_jid,
                                                        &subj,
                                                    );
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::ContactDetails {
                                                            account_id,
                                                            jid: chat_jid.clone(),
                                                            pn_jid: None,
                                                            lid_jid: None,
                                                            display_name: Some(subj.clone()),
                                                            about: meta
                                                                .description
                                                                .filter(|s| !s.trim().is_empty()),
                                                            is_business: false,
                                                            participant_count: Some(
                                                                meta.participants.len() as u32,
                                                            ),
                                                            participants: Vec::new(),
                                                        },
                                                    );
                                                    resolved_group = Some(subj);
                                                }
                                            }
                                        }
                                        let group_label =
                                            resolved_group.unwrap_or_else(|| "Group".to_owned());
                                        let title = if show_name {
                                            format!("{sender_name} · {group_label} · {acc_label}")
                                        } else {
                                            format!("OnyxHub · {acc_label}")
                                        };
                                        dispatch_bg_os_notification(
                                            account_id, chat_id, &chat_jid, title, body,
                                        );
                                    });
                                } else {
                                    let title = if show_name {
                                        format!("{sender_name} · Group · {acc_label}")
                                    } else {
                                        format!("OnyxHub · {acc_label}")
                                    };
                                    dispatch_bg_os_notification(
                                        account_id, chat_id, &chat_jid, title, body,
                                    );
                                }
                            }
                            LiveCommand::Disconnect { account_id } => {
                                if let Some(sess) = sessions.remove(&account_id) {
                                    let _ = tokio::time::timeout(
                                        std::time::Duration::from_secs(2),
                                        sess.handle.shutdown(),
                                    )
                                    .await;
                                }
                                emit(
                                    &evt_tx,
                                    &worker_waker,
                                    LiveEvent::LinkStatus {
                                        account_id,
                                        status: LiveLinkStatus::Offline,
                                    },
                                );
                            }
                            LiveCommand::Logout {
                                account_id,
                                db_path,
                            } => {
                                if let Some(sess) = sessions.remove(&account_id) {
                                    let _ = sess.client.logout().await;
                                    let _ = tokio::time::timeout(
                                        std::time::Duration::from_secs(2),
                                        sess.handle.shutdown(),
                                    )
                                    .await;
                                }
                                let _ = std::fs::remove_file(&db_path);
                                let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
                                let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
                                purge_account_local_files(account_id);
                                emit(
                                    &evt_tx,
                                    &worker_waker,
                                    LiveEvent::LinkStatus {
                                        account_id,
                                        status: LiveLinkStatus::LoggedOut,
                                    },
                                );
                            }
                        }
                    }
                });
            })
            .expect("spawn live WhatsApp worker thread");

        Self {
            cmd_tx,
            evt_rx: Arc::new(Mutex::new(evt_rx)),
            waker,
        }
    }

    pub fn send(&self, cmd: LiveCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn drain_events(&self) -> Vec<LiveEvent> {
        let mut out = Vec::new();
        if let Ok(rx) = self.evt_rx.lock() {
            while let Ok(ev) = rx.try_recv() {
                out.push(ev);
            }
        }
        out
    }

    /// Drains up to `max_events` (and at most 1 heavy `HistorySync` batch per frame)
    /// so Android's UI / `ALooper` thread never stalls > 5s during initial sync bursts.
    pub fn drain_events_limited(&self, max_events: usize) -> (Vec<LiveEvent>, bool) {
        let mut out = Vec::new();
        let mut has_more = false;
        let cap = max_events.max(1);
        if let Ok(rx) = self.evt_rx.lock() {
            while out.len() < cap {
                match rx.try_recv() {
                    Ok(ev) => {
                        let is_heavy = matches!(ev, LiveEvent::HistoryBatch { .. });
                        out.push(ev);
                        if is_heavy {
                            has_more = true;
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            if out.len() >= cap {
                has_more = true;
            }
        }
        (out, has_more)
    }
}

fn finalize_history_sync_messages(msgs: &mut Vec<LiveMessageData>) {
    msgs.sort_by_key(|m| m.timestamp_secs);
    if cfg!(target_os = "android") && msgs.len() > 500 {
        let drop_n = msgs.len() - 500;
        msgs.drain(0..drop_n);
    }
}

fn full_history_sync_config() -> wa::device_props::HistorySyncConfig {
    let mut cfg = whatsapp_rust::wacore::store::device::default_history_sync_config();
    if cfg!(target_os = "android") {
        cfg.full_sync_days_limit = Some(365);
        cfg.full_sync_size_mb_limit = Some(128);
        cfg.storage_quota_mb = Some(128);
        cfg.recent_sync_days_limit = Some(90);
    } else {
        cfg.full_sync_days_limit = Some(3650);
        cfg.full_sync_size_mb_limit = Some(512);
        cfg.storage_quota_mb = Some(512);
        cfg.recent_sync_days_limit = Some(365);
    }
    cfg.on_demand_ready = Some(true);
    cfg.complete_on_demand_ready = Some(true);
    cfg.support_group_history = Some(true);
    cfg
}

async fn start_or_relink_session(
    account_id: u64,
    db_path: PathBuf,
    sessions: &mut HashMap<u64, ActiveSession>,
    evt_tx: &mpsc::Sender<LiveEvent>,
    worker_cmd_tx: &tokio_mpsc::UnboundedSender<LiveCommand>,
    worker_waker: &UiWaker,
) {
    if let Some(prev) = sessions.remove(&account_id) {
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(2), prev.handle.shutdown()).await;
    }
    emit(
        evt_tx,
        worker_waker,
        LiveEvent::LinkStatus {
            account_id,
            status: LiveLinkStatus::Connecting,
        },
    );
    if let Some(parent) = db_path.parent() {
        let _ = crate::model::ensure_private_dir(parent);
    }
    let db_str = db_path.to_string_lossy().to_string();
    match SqliteStore::open(&db_str).await {
        Ok(store) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                for suffix in ["", "-wal", "-shm"] {
                    let p = if suffix.is_empty() {
                        db_path.clone()
                    } else {
                        PathBuf::from(format!("{db_str}{suffix}"))
                    };
                    if p.exists() {
                        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
                    }
                }
            }
            let connected_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let pairing_phone = Arc::new(Mutex::new(None::<String>));
            let pair_code_needs_refresh = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let poll_secrets = Arc::new(Mutex::new(HashMap::new()));
            let handler = BridgeEventHandler {
                account_id,
                db_path: db_path.clone(),
                evt_tx: evt_tx.clone(),
                cmd_tx: worker_cmd_tx.clone(),
                waker: worker_waker.clone(),
                connected: connected_flag.clone(),
                pairing_phone: pairing_phone.clone(),
                pair_code_needs_refresh: pair_code_needs_refresh.clone(),
                poll_secrets: poll_secrets.clone(),
            };
            let bot_res = Bot::builder()
                .with_backend(store)
                .with_presence_policy(current_presence_policy())
                .with_device_props(
                    DevicePropsOverride::new()
                        .with_os(zapfast_device_name())
                        .with_version(zapfast_app_version())
                        .with_platform_type(wa::device_props::PlatformType::DESKTOP)
                        .with_require_full_sync(true)
                        .with_history_sync_config(full_history_sync_config()),
                )
                .with_event_handler(handler)
                .build()
                .await;

            match bot_res {
                Ok(bot) => {
                    let handle = bot.spawn();
                    let client = handle.client();
                    sessions.insert(
                        account_id,
                        ActiveSession {
                            handle,
                            client,
                            connected: connected_flag,
                            reconnecting: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                            pairing_phone,
                            pair_code_needs_refresh,
                            poll_secrets,
                        },
                    );
                    emit(
                        evt_tx,
                        worker_waker,
                        LiveEvent::Log {
                            level: "INFO",
                            message: format!(
                                "Started ZapFast native WhatsApp session for account #{account_id}."
                            ),
                        },
                    );
                }
                Err(err) => {
                    emit(
                        evt_tx,
                        worker_waker,
                        LiveEvent::LinkStatus {
                            account_id,
                            status: LiveLinkStatus::Error(format!("Connection error: {err}")),
                        },
                    );
                }
            }
        }
        Err(err) => {
            emit(
                evt_tx,
                worker_waker,
                LiveEvent::LinkStatus {
                    account_id,
                    status: LiveLinkStatus::Error(format!("Could not open session store: {err}")),
                },
            );
        }
    }
}

pub fn start_headless_background_sync() {
    let Some(state) = crate::model::load_state() else {
        return;
    };
    if !state.settings.run_in_background {
        return;
    }
    sync_bg_notify_config(&state.settings, &state.accounts);
    let live = LiveManager::global();
    for acc in &state.accounts {
        if acc.enabled && acc.provider == AccountProvider::WhatsApp && has_saved_session(acc.id) {
            live.send(LiveCommand::EnsureConnected {
                account_id: acc.id,
                db_path: session_db_path(acc.id),
            });
        }
    }
}

pub fn dispatch_headless_quick_reply(
    account_id: u64,
    chat_id: u64,
    chat_jid_fallback: &str,
    raw_text: &str,
) -> bool {
    let text = raw_text.trim().to_owned();
    if text.is_empty() {
        return false;
    }
    let wa_jid = crate::model::load_state()
        .and_then(|state| {
            state
                .accounts
                .into_iter()
                .find(|a| a.id == account_id)
                .and_then(|a| a.chats.into_iter().find(|c| c.id == chat_id))
                .and_then(|c| c.wa_jid)
        })
        .or_else(|| (!chat_jid_fallback.is_empty()).then_some(chat_jid_fallback.to_owned()));
    let Some(wa_jid) = wa_jid else {
        return false;
    };
    let live = LiveManager::global();
    if has_saved_session(account_id) {
        live.send(LiveCommand::EnsureConnected {
            account_id,
            db_path: session_db_path(account_id),
        });
    }
    let local_msg_id = epoch_millis_now();
    live.send(LiveCommand::SendText {
        account_id,
        local_msg_id,
        jid: wa_jid,
        text,
        reply_to: None,
    });
    true
}

pub fn dispatch_headless_mark_read(account_id: u64, chat_id: u64, chat_jid_fallback: &str) -> bool {
    let Some(state) = crate::model::load_state() else {
        return false;
    };
    let chat_opt = state
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .and_then(|a| {
            if chat_id > 0 {
                a.chats.iter().find(|c| c.id == chat_id)
            } else {
                a.chats
                    .iter()
                    .find(|c| c.wa_jid.as_deref() == Some(chat_jid_fallback))
            }
        });
    let receipt_mode = chat_opt.map(|c| c.read_receipt_mode).unwrap_or_default();
    if !receipt_mode.should_send(state.settings.send_read_receipts) {
        return false;
    }
    let Some(wa_jid) = chat_opt
        .and_then(|c| c.wa_jid.clone())
        .or_else(|| (!chat_jid_fallback.is_empty()).then_some(chat_jid_fallback.to_owned()))
    else {
        return false;
    };
    let live = LiveManager::global();
    if has_saved_session(account_id) {
        live.send(LiveCommand::EnsureConnected {
            account_id,
            db_path: session_db_path(account_id),
        });
    }
    if let Some(chat) = chat_opt {
        let mut by_sender: HashMap<Option<String>, Vec<String>> = HashMap::new();
        for m in chat.messages.iter().rev().take(60) {
            if !m.outgoing {
                if let Some(wid) = &m.wa_id {
                    let s = if chat.is_group {
                        m.sender_jid.clone()
                    } else {
                        None
                    };
                    by_sender.entry(s).or_default().push(wid.clone());
                }
            }
        }
        for (sender_jid, wa_ids) in by_sender {
            if !wa_ids.is_empty() {
                live.send(LiveCommand::MarkRead {
                    account_id,
                    jid: wa_jid.clone(),
                    wa_ids,
                    sender_jid,
                });
            }
        }
    }
    true
}

fn build_reply_context_info(qr: &QuotedReply) -> Option<wa::ContextInfo> {
    let stanza_id = qr.wa_id.as_deref().filter(|s| !s.is_empty())?;
    let mut quoted = wa::Message::default();
    quoted.conversation = Some(qr.preview.clone());
    let mut ctx_info = wa::ContextInfo::default();
    ctx_info.stanza_id = Some(stanza_id.to_owned());
    if let Some(ref part) = qr.participant {
        if !part.is_empty() {
            ctx_info.participant = Some(part.clone());
        }
    }
    ctx_info.quoted_message = MessageField::some(quoted);
    Some(ctx_info)
}

type PollSecretsMap = Arc<Mutex<HashMap<String, (String, Vec<u8>, Vec<String>)>>>;

struct ActiveSession {
    handle: BotHandle,
    client: Arc<Client>,
    connected: Arc<std::sync::atomic::AtomicBool>,
    reconnecting: Arc<std::sync::atomic::AtomicBool>,
    pairing_phone: Arc<Mutex<Option<String>>>,
    pair_code_needs_refresh: Arc<std::sync::atomic::AtomicBool>,
    poll_secrets: PollSecretsMap,
}

struct BridgeEventHandler {
    account_id: u64,
    db_path: PathBuf,
    evt_tx: mpsc::Sender<LiveEvent>,
    cmd_tx: tokio_mpsc::UnboundedSender<LiveCommand>,
    waker: UiWaker,
    connected: Arc<std::sync::atomic::AtomicBool>,
    pairing_phone: Arc<Mutex<Option<String>>>,
    pair_code_needs_refresh: Arc<std::sync::atomic::AtomicBool>,
    poll_secrets: PollSecretsMap,
}

fn zapfast_device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_default();
    let host = host.trim();
    if host.is_empty() {
        "OnyxHub".to_owned()
    } else {
        format!("OnyxHub ({host})")
    }
}

fn zapfast_app_version() -> wa::device_props::AppVersion {
    let mut parts = env!("CARGO_PKG_VERSION")
        .split('.')
        .map(|part| part.parse::<u32>().ok());
    let mut proto = wa::device_props::AppVersion::default();
    proto.primary = parts.next().flatten();
    proto.secondary = parts.next().flatten();
    proto.tertiary = parts.next().flatten();
    proto
}

impl EventHandler for BridgeEventHandler {
    fn handle_event(&self, event: Arc<Event>) {
        match event.as_ref() {
            Event::PairingQrCode(qr) => {
                // While an 8-character phone pairing code is active, don't let background
                // QR rotation overwrite the displayed code — EXCEPT if a disconnect wiped
                // pair_code_state on the new socket, in which case re-request a fresh valid code.
                let phone_opt = self.pairing_phone.lock().ok().and_then(|g| g.clone());
                if let Some(phone) = phone_opt {
                    if self
                        .pair_code_needs_refresh
                        .swap(false, std::sync::atomic::Ordering::Relaxed)
                    {
                        let _ = self.cmd_tx.send(LiveCommand::PairWithPhone {
                            account_id: self.account_id,
                            phone,
                        });
                    }
                } else {
                    // ZapFast native camera deep-link prefix: allows even the stock phone camera
                    // to open WhatsApp directly at Linked devices.
                    let deep_link = format!("{NATIVE_CAMERA_DEEP_LINK_PREFIX}{}", qr.code);
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::LinkStatus {
                            account_id: self.account_id,
                            status: LiveLinkStatus::QrCode(deep_link),
                        },
                    );
                }
            }
            Event::PairingQrCodesExhausted(exhausted) => {
                // Only spin up a fresh QR client when NOT actively linking with a phone code;
                // dropping the client mid-phone-pair invalidates the 8-character code.
                let pairing_by_phone = self
                    .pairing_phone
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .is_some();
                if exhausted.disconnected && !pairing_by_phone {
                    let _ = self.cmd_tx.send(LiveCommand::Relink {
                        account_id: self.account_id,
                        db_path: self.db_path.clone(),
                    });
                }
            }
            Event::PairingCode(pc) => {
                let phone = self
                    .pairing_phone
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_default();
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::PairCode {
                            code: pc.code.clone(),
                            phone,
                        },
                    },
                );
            }
            Event::PairingCodeRefresh(_) => {
                if let Some(phone) = self.pairing_phone.lock().ok().and_then(|g| g.clone()) {
                    let _ = self.cmd_tx.send(LiveCommand::PairWithPhone {
                        account_id: self.account_id,
                        phone,
                    });
                }
            }
            Event::PairingCodeError(err) => {
                self.pair_code_needs_refresh
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Error(format!(
                            "Could not link by phone number: {}",
                            err.error
                        )),
                    },
                );
            }
            Event::PairSuccess(ok) => {
                self.pair_code_needs_refresh
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Paired {
                            jid: Some(ok.id.to_string()),
                        },
                    },
                );
            }
            Event::PairError(err) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Error(err.error.clone()),
                    },
                );
            }
            Event::Connected(_) => {
                self.connected
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                if is_ui_backgrounded() {
                    let _ = self.cmd_tx.send(LiveCommand::SyncContactsAndGroups {
                        account_id: self.account_id,
                    });
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Connected { jid: None },
                    },
                );
            }
            Event::Disconnected(d) => {
                self.connected
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if self
                    .pairing_phone
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .is_some()
                {
                    self.pair_code_needs_refresh
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Disconnected(format!("{:?}", d.reason)),
                    },
                );
            }
            Event::LoggedOut(_) => {
                self.connected
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                self.pair_code_needs_refresh
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                purge_account_local_files(self.account_id);
                let _ = self.cmd_tx.send(LiveCommand::Disconnect {
                    account_id: self.account_id,
                });
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::LoggedOut,
                    },
                );
            }
            Event::HistorySync(lazy) => {
                let progress = lazy.progress();
                if let Some(sync) = lazy.get() {
                    let lid_pn_mappings: Vec<(String, String)> = sync
                        .phone_number_to_lid_mappings
                        .iter()
                        .filter_map(|m| {
                            let pn = m.pn_jid.as_deref().filter(|s| !s.is_empty())?;
                            let lid = m.lid_jid.as_deref().filter(|s| !s.is_empty())?;
                            let norm_pn = pn
                                .parse::<Jid>()
                                .map(|j| j.to_non_ad().to_string())
                                .unwrap_or_else(|_| pn.to_owned());
                            let norm_lid = lid
                                .parse::<Jid>()
                                .map(|j| j.to_non_ad().to_string())
                                .unwrap_or_else(|_| lid.to_owned());
                            Some((norm_pn, norm_lid))
                        })
                        .collect();
                    let mut lid_map_local: HashMap<&str, &str> = HashMap::new();
                    for (pn, lid) in &lid_pn_mappings {
                        lid_map_local.insert(pn.as_str(), lid.as_str());
                        lid_map_local.insert(lid.as_str(), pn.as_str());
                    }
                    let pushnames_vec: Vec<(String, String)> = sync
                        .pushnames
                        .iter()
                        .filter_map(|p| {
                            let id = p.id.clone()?;
                            let name = p.pushname.clone().filter(|s| !s.trim().is_empty())?;
                            Some((id, name))
                        })
                        .collect();
                    let pushnames: HashMap<&str, &str> = pushnames_vec
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();

                    let mut synced_chats = Vec::new();
                    for conv in &sync.conversations {
                        let jid = conv.id.clone();
                        if jid.is_empty()
                            || jid == "status@broadcast"
                            || jid.ends_with("@newsletter")
                        {
                            continue;
                        }
                        let is_group = jid.ends_with("@g.us");
                        let alt_jid = if jid.ends_with("@lid") {
                            conv.pn_jid.clone().filter(|s| !s.is_empty())
                        } else {
                            conv.lid_jid.clone().filter(|s| !s.is_empty())
                        };
                        let name = conv
                            .display_name
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| conv.name.as_deref().filter(|s| !s.trim().is_empty()))
                            .or_else(|| pushnames.get(jid.as_str()).copied())
                            .or_else(|| alt_jid.as_deref().and_then(|a| pushnames.get(a).copied()))
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| {
                                friendly_jid_name(alt_jid.as_deref().unwrap_or(&jid))
                            });
                        if !is_raw_number_name(&name) {
                            cache_bg_chat_name(self.account_id, &jid, &name);
                            if let Some(aj) = alt_jid.as_deref() {
                                cache_bg_chat_name(self.account_id, aj, &name);
                            }
                        }

                        // Parse ALL messages in the conversation FIRST, then sort chronologically
                        // and keep the newest 80. WhatsApp HistorySync often delivers messages
                        // newest-first, so slicing before sorting previously dropped recent messages!
                        let mut msgs = Vec::new();
                        for hmsg in &conv.messages {
                            let Some(info) = hmsg.message.as_option() else {
                                continue;
                            };
                            let Some(wa_msg) = info.message.as_option() else {
                                continue;
                            };
                            let Some(body) = describe_wa_message(wa_msg) else {
                                continue;
                            };
                            let key = &info.key;
                            let outgoing = key.from_me.unwrap_or(false);
                            let wa_id = key.id.clone().unwrap_or_default();
                            let ts = info.message_timestamp.unwrap_or(0) as i64;
                            let raw_participant = info
                                .participant
                                .as_deref()
                                .or(key.participant.as_deref())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| {
                                    s.parse::<Jid>()
                                        .map(|j| j.to_non_ad().to_string())
                                        .unwrap_or_else(|_| s.to_owned())
                                });
                            let sender = if outgoing {
                                "You".to_owned()
                            } else if is_group {
                                info.push_name
                                    .as_deref()
                                    .filter(|s| !s.trim().is_empty())
                                    .or_else(|| {
                                        raw_participant.as_deref().and_then(|pj| {
                                            pushnames.get(pj).copied().or_else(|| {
                                                lid_map_local
                                                    .get(pj)
                                                    .and_then(|alt| pushnames.get(*alt).copied())
                                            })
                                        })
                                    })
                                    .map(ToOwned::to_owned)
                                    .unwrap_or_else(|| {
                                        raw_participant
                                            .as_deref()
                                            .map(friendly_jid_name)
                                            .unwrap_or_else(|| "Member".to_owned())
                                    })
                            } else {
                                info.push_name
                                    .as_deref()
                                    .filter(|s| !s.trim().is_empty())
                                    .map(ToOwned::to_owned)
                                    .unwrap_or_else(|| name.clone())
                            };
                            let extracted = extract_wa_media(self.account_id, &wa_id, wa_msg);
                            let is_voice = extracted.voice_note.is_some();
                            let mut delivered_by: Vec<String> = Vec::new();
                            let mut read_by: Vec<String> = Vec::new();
                            let mut played_by: Vec<String> = Vec::new();
                            let mut delivered_at: HashMap<String, i64> = HashMap::new();
                            let mut read_at: HashMap<String, i64> = HashMap::new();
                            let mut played_at: HashMap<String, i64> = HashMap::new();
                            let mut total_ur_users: usize = 0;
                            let mut any_unplayed_ur = false;
                            let mut any_unread_ur = false;
                            let mut any_undelivered_ur = false;
                            if outgoing {
                                let mut seen_ur = std::collections::HashSet::new();
                                for ur in &info.user_receipt {
                                    let uid = ur.user_jid.trim();
                                    if uid.is_empty() {
                                        continue;
                                    }
                                    let norm = uid
                                        .parse::<Jid>()
                                        .map(|j| j.to_non_ad().to_string())
                                        .unwrap_or_else(|_| uid.to_owned());
                                    if seen_ur.insert(norm.clone()) {
                                        total_ur_users += 1;
                                    }
                                    let played_ts = ur.played_timestamp.unwrap_or(0);
                                    let read_ts = ur.read_timestamp.unwrap_or(0);
                                    let deliv_ts = ur.receipt_timestamp.unwrap_or(0);
                                    let is_played = is_voice && played_ts > 0;
                                    let is_read = is_played || read_ts > 0;
                                    let is_deliv = is_read
                                        || deliv_ts > 0
                                        || !ur.delivered_device_jid.is_empty();
                                    if is_played {
                                        if !played_by.contains(&norm) {
                                            played_by.push(norm.clone());
                                        }
                                        if played_ts > 0 {
                                            played_at.entry(norm.clone()).or_insert(played_ts);
                                        }
                                    } else {
                                        any_unplayed_ur = true;
                                    }
                                    if is_read {
                                        if !read_by.contains(&norm) {
                                            read_by.push(norm.clone());
                                        }
                                        let rt = if read_ts > 0 { read_ts } else { played_ts };
                                        if rt > 0 {
                                            read_at.entry(norm.clone()).or_insert(rt);
                                        }
                                        if !delivered_by.contains(&norm) {
                                            delivered_by.push(norm.clone());
                                        }
                                        let dt = if deliv_ts > 0 { deliv_ts } else { rt };
                                        if dt > 0 {
                                            delivered_at.entry(norm).or_insert(dt);
                                        }
                                    } else {
                                        any_unread_ur = true;
                                        if is_deliv {
                                            if !delivered_by.contains(&norm) {
                                                delivered_by.push(norm.clone());
                                            }
                                            if deliv_ts > 0 {
                                                delivered_at.entry(norm).or_insert(deliv_ts);
                                            }
                                        } else {
                                            any_undelivered_ur = true;
                                        }
                                    }
                                }
                            }
                            let raw_proto_status = match info.status {
                                Some(wa::web_message_info::Status::PLAYED) if is_voice => {
                                    DeliveryStatus::Played
                                }
                                Some(wa::web_message_info::Status::READ)
                                | Some(wa::web_message_info::Status::PLAYED) => {
                                    DeliveryStatus::Read
                                }
                                Some(wa::web_message_info::Status::DELIVERY_ACK) => {
                                    DeliveryStatus::Delivered
                                }
                                _ => DeliveryStatus::Sent,
                            };
                            // For historical group messages that include per-user receipts, derive
                            // the exact Sent/Delivered/Read/Played state from those receipts so partial
                            // group reads never falsely show blue ticks and complete reads do.
                            let status = if is_group && outgoing && total_ur_users > 0 {
                                if is_voice && !any_unplayed_ur && played_by.len() >= total_ur_users
                                {
                                    DeliveryStatus::Played
                                } else if !any_unread_ur && read_by.len() >= total_ur_users {
                                    DeliveryStatus::Read
                                } else if !any_undelivered_ur
                                    && delivered_by.len() >= total_ur_users
                                {
                                    DeliveryStatus::Delivered
                                } else {
                                    DeliveryStatus::Sent
                                }
                            } else {
                                raw_proto_status
                            };
                            let (time_label, _) = format_unix_ts(ts);
                            let reply_to = extract_wa_quoted_reply(wa_msg, &name, Some(&pushnames));
                            let (location, contact_card, mut poll) = extract_wa_rich_cards(wa_msg);
                            if let Some(ref mut sp) = poll {
                                let creator = raw_participant.clone().unwrap_or_default();
                                if !creator.is_empty() {
                                    sp.creator_jid = Some(creator.clone());
                                }
                                if !sp.secret.is_empty() && !wa_id.is_empty() {
                                    if let Ok(mut guard) = self.poll_secrets.lock() {
                                        if guard.len() > 256 {
                                            guard.clear();
                                        }
                                        guard.insert(
                                            wa_id.clone(),
                                            (creator, sp.secret.clone(), sp.options.clone()),
                                        );
                                    }
                                }
                            }
                            let mut reaction_counts: Vec<(String, usize)> = Vec::new();
                            for r in &info.reactions {
                                if let Some(em) =
                                    r.text.as_deref().map(str::trim).filter(|s| !s.is_empty())
                                {
                                    if let Some((_, cnt)) =
                                        reaction_counts.iter_mut().find(|(k, _)| k == em)
                                    {
                                        *cnt += 1;
                                    } else {
                                        reaction_counts.push((em.to_owned(), 1));
                                    }
                                }
                            }
                            let reactions: Vec<String> = reaction_counts
                                .into_iter()
                                .map(|(em, cnt)| if cnt > 1 { format!("{em} {cnt}") } else { em })
                                .collect();
                            msgs.push(LiveMessageData {
                                wa_id,
                                sender,
                                sender_jid: raw_participant,
                                sender_alt_jid: None,
                                outgoing,
                                timestamp_secs: ts,
                                time_label,
                                body: extracted.body_override.unwrap_or(body),
                                status,
                                media_caption: extracted.media_caption,
                                media_path: extracted.media_path,
                                media_spec: extracted.media_spec,
                                attachment: extracted.attachment,
                                voice_note: extracted.voice_note,
                                reply_to,
                                location,
                                contact_card,
                                poll,
                                delivered_by,
                                read_by,
                                played_by,
                                delivered_at,
                                read_at,
                                played_at,
                                reactions,
                            });
                        }
                        finalize_history_sync_messages(&mut msgs);
                        let conv_ts = conv.conversation_timestamp.map(|t| t as i64).unwrap_or(0);
                        let msg_ts = msgs.last().map(|m| m.timestamp_secs).unwrap_or(0);
                        let last_ts = conv_ts.max(msg_ts);

                        synced_chats.push(LiveChatSync {
                            jid,
                            alt_jid,
                            name,
                            is_group,
                            unread_count: conv.unread_count.unwrap_or(0) as usize,
                            pinned: conv.pinned.unwrap_or(0) > 0,
                            muted: conv.mute_end_time.unwrap_or(0) != 0,
                            archived: conv.archived.unwrap_or(false),
                            last_timestamp_secs: last_ts,
                            messages: msgs,
                        });
                    }
                    if !synced_chats.is_empty()
                        || !pushnames_vec.is_empty()
                        || !lid_pn_mappings.is_empty()
                    {
                        synced_chats.sort_by_key(|a| std::cmp::Reverse(a.last_timestamp_secs));
                        emit(
                            &self.evt_tx,
                            &self.waker,
                            LiveEvent::HistoryBatch {
                                account_id: self.account_id,
                                chats: synced_chats,
                                pushnames: pushnames_vec,
                                lid_pn_mappings,
                                progress,
                            },
                        );
                    }
                }
            }
            Event::ContactUpdate(u) => {
                let jid = u.jid.to_string();
                let alt_jid = if jid.ends_with("@lid") {
                    u.action.pn_jid.clone().filter(|s| !s.is_empty())
                } else {
                    u.action.lid_jid.clone().filter(|s| !s.is_empty())
                };
                let full_name = u.action.full_name.clone().filter(|s| !s.trim().is_empty());
                let first_name = u.action.first_name.clone().filter(|s| !s.trim().is_empty());
                if let Some(best) = full_name.as_deref().or(first_name.as_deref()) {
                    cache_bg_contact_name(self.account_id, &jid, alt_jid.as_deref(), best);
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ContactName {
                        account_id: self.account_id,
                        jid,
                        alt_jid,
                        full_name,
                        first_name,
                    },
                );
            }
            Event::Presence(p) => {
                let presence_text = match p.status {
                    PresenceStatus::Available => "online".to_owned(),
                    PresenceStatus::Unavailable => {
                        if let Some(last) = p.last_seen {
                            let (tm, dt) = format_unix_ts(last.as_secs());
                            if dt == "Today" {
                                format!("last seen today at {tm}")
                            } else if dt == "Yesterday" {
                                format!("last seen yesterday at {tm}")
                            } else {
                                format!("last seen {dt} at {tm}")
                            }
                        } else {
                            "offline".to_owned()
                        }
                    }
                    _ => "offline".to_owned(),
                };
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::PresenceUpdate {
                        account_id: self.account_id,
                        jid: p.from.to_non_ad().to_string(),
                        presence_text,
                    },
                );
            }
            Event::UserAboutUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::UserAboutUpdate {
                        account_id: self.account_id,
                        jid: u.jid.to_string(),
                        about: u.status.clone(),
                    },
                );
            }
            Event::Messages(batch) => {
                for inbound in batch.iter() {
                    let chat_jid = inbound.info.source.chat.to_non_ad().to_string();
                    if chat_jid.ends_with("@newsletter") {
                        continue;
                    }
                    if chat_jid == "status@broadcast" {
                        let sender_jid = inbound.info.source.sender.to_non_ad().to_string();
                        let push = inbound.info.push_name.as_str().trim();
                        let sender_name = if inbound.info.source.is_from_me {
                            "My Status".to_owned()
                        } else if !push.is_empty() {
                            push.to_owned()
                        } else {
                            friendly_jid_name(&sender_jid)
                        };
                        let ts = inbound.info.timestamp.as_secs();
                        let (time_label, _) = format_unix_ts(ts);
                        let wa_id = inbound.info.id.to_string();
                        let base = inbound.message.get_base_message();
                        let bg_argb = base
                            .extended_text_message
                            .as_option()
                            .and_then(|etm| etm.background_argb);
                        let text = describe_wa_message(&inbound.message).unwrap_or_default();
                        if !text.is_empty() {
                            emit(
                                &self.evt_tx,
                                &self.waker,
                                LiveEvent::StatusReceived {
                                    account_id: self.account_id,
                                    update: StatusUpdate {
                                        id: wa_id,
                                        sender_jid,
                                        sender_name,
                                        timestamp_secs: ts,
                                        timestamp: time_label,
                                        text,
                                        bg_argb,
                                        media_path: None,
                                    },
                                },
                            );
                        }
                        continue;
                    }
                    let outgoing = inbound.info.source.is_from_me;
                    let is_group = inbound.info.source.is_group;
                    let sender_alt_str = inbound
                        .info
                        .source
                        .sender_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string());
                    let recipient_alt_str = inbound
                        .info
                        .source
                        .recipient_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string());
                    let alt_jid = resolve_dm_alt_jid(
                        &chat_jid,
                        is_group,
                        outgoing,
                        sender_alt_str.as_deref(),
                        recipient_alt_str.as_deref(),
                    );

                    // Handle live poll vote updates before regular message body decoding
                    let base_msg = inbound.message.get_base_message();
                    if let Some(pu) = base_msg.poll_update_message.as_option() {
                        if let (Some(poll_id), Some(vote)) = (
                            pu.poll_creation_message_key
                                .as_option()
                                .and_then(|k| k.id.clone()),
                            pu.vote.as_option(),
                        ) {
                            let enc_payload = vote.enc_payload.clone().unwrap_or_default();
                            let enc_iv = vote.enc_iv.clone().unwrap_or_default();
                            if !enc_payload.is_empty() && !enc_iv.is_empty() {
                                let entry = self
                                    .poll_secrets
                                    .lock()
                                    .ok()
                                    .and_then(|g| g.get(&poll_id).cloned());
                                if let Some((creator_jid, secret, opts)) = entry {
                                    let voter_primary =
                                        inbound.info.source.sender.to_non_ad().to_string();
                                    let voter_alt = inbound
                                        .info
                                        .source
                                        .sender_alt
                                        .as_ref()
                                        .map(|j| j.to_non_ad().to_string());
                                    let mut decoded: Option<Vec<Vec<u8>>> = None;
                                    for creator in [&creator_jid, &chat_jid] {
                                        if creator.is_empty() {
                                            continue;
                                        }
                                        for voter in
                                            [Some(voter_primary.as_str()), voter_alt.as_deref()]
                                                .into_iter()
                                                .flatten()
                                        {
                                            if let Ok(hashes) =
                                                whatsapp_rust::wacore::poll::decrypt_poll_vote_with_secret(
                                                    whatsapp_rust::wacore::poll::PollVoteCiphertext {
                                                        enc_payload: &enc_payload,
                                                        enc_iv: &enc_iv,
                                                    },
                                                    &secret,
                                                    &poll_id,
                                                    creator,
                                                    voter,
                                                )
                                            {
                                                decoded = Some(hashes);
                                                break;
                                            }
                                        }
                                        if decoded.is_some() {
                                            break;
                                        }
                                    }
                                    if let Some(hashes) = decoded {
                                        let selected: Vec<String> = opts
                                            .iter()
                                            .filter(|opt| {
                                                let h =
                                                    whatsapp_rust::wacore::poll::compute_option_hash(
                                                        opt,
                                                    );
                                                hashes.iter().any(|dh| dh.as_slice() == h)
                                            })
                                            .cloned()
                                            .collect();
                                        emit(
                                            &self.evt_tx,
                                            &self.waker,
                                            LiveEvent::PollVotesUpdated {
                                                account_id: self.account_id,
                                                chat_jid,
                                                poll_msg_id: poll_id,
                                                voter_jid: if outgoing {
                                                    "me".to_owned()
                                                } else {
                                                    voter_primary
                                                },
                                                selected_options: selected,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(proto) = base_msg.protocol_message.as_option() {
                        if let Some(target_id) = proto.key.as_option().and_then(|k| k.id.clone()) {
                            match proto.r#type {
                                Some(wa::message::protocol_message::Type::MESSAGE_EDIT) => {
                                    if let Some(edited) = proto.edited_message.as_option() {
                                        if let Some(new_body) = describe_wa_message(edited) {
                                            append_live_journal(JournalEvent::MessageEdited {
                                                account_id: self.account_id,
                                                chat_jid: chat_jid.clone(),
                                                alt_jid: alt_jid.clone(),
                                                target_wa_id: target_id.clone(),
                                                new_body: new_body.clone(),
                                            });
                                            emit(
                                                &self.evt_tx,
                                                &self.waker,
                                                LiveEvent::MessageEdited {
                                                    account_id: self.account_id,
                                                    chat_jid,
                                                    alt_jid,
                                                    target_wa_id: target_id,
                                                    new_body,
                                                },
                                            );
                                            continue;
                                        }
                                    }
                                }
                                Some(wa::message::protocol_message::Type::REVOKE) => {
                                    append_live_journal(JournalEvent::MessageRevoked {
                                        account_id: self.account_id,
                                        chat_jid: chat_jid.clone(),
                                        alt_jid: alt_jid.clone(),
                                        target_wa_id: target_id.clone(),
                                    });
                                    emit(
                                        &self.evt_tx,
                                        &self.waker,
                                        LiveEvent::MessageRevoked {
                                            account_id: self.account_id,
                                            chat_jid,
                                            alt_jid,
                                            target_wa_id: target_id,
                                        },
                                    );
                                    continue;
                                }
                                _ => {}
                            }
                        }
                    }

                    // Handle live message reactions before regular body decoding
                    if let Some(react) = base_msg.reaction_message.as_option() {
                        if let Some(target_id) = react.key.as_option().and_then(|k| k.id.clone()) {
                            let emoji = react.text.clone().unwrap_or_default();
                            append_live_journal(JournalEvent::ReactionReceived {
                                account_id: self.account_id,
                                chat_jid: chat_jid.clone(),
                                alt_jid: alt_jid.clone(),
                                target_wa_id: target_id.clone(),
                                emoji: emoji.clone(),
                            });
                            emit(
                                &self.evt_tx,
                                &self.waker,
                                LiveEvent::ReactionReceived {
                                    account_id: self.account_id,
                                    chat_jid,
                                    alt_jid,
                                    target_wa_id: target_id,
                                    emoji,
                                },
                            );
                            continue;
                        }
                    }

                    let Some(body) = describe_wa_message(&inbound.message) else {
                        continue;
                    };
                    let push = inbound.info.push_name.as_str().trim();
                    let sender = if outgoing {
                        "You".to_owned()
                    } else if !push.is_empty() {
                        push.to_owned()
                    } else {
                        friendly_jid_name(&inbound.info.source.sender.to_non_ad().to_string())
                    };
                    let bg_cfg = BG_NOTIFY_CONFIG
                        .get()
                        .and_then(|m| m.lock().ok())
                        .map(|g| g.clone());
                    let mut chat_name = if !is_group && !outgoing && !push.is_empty() {
                        push.to_owned()
                    } else {
                        friendly_jid_name(alt_jid.as_deref().unwrap_or(&chat_jid))
                    };
                    if is_group {
                        let norm_chat = normalize_bg_jid(&chat_jid);
                        if let Some(cached) = bg_cfg
                            .as_ref()
                            .and_then(|g| g.chat_names_by_jid.get(&(self.account_id, norm_chat)))
                        {
                            chat_name = cached.clone();
                        }
                    }
                    let ts = inbound.info.timestamp.as_secs();
                    let (time_label, _) = format_unix_ts(ts);
                    let wa_id = inbound.info.id.to_string();
                    let extracted = extract_wa_media(self.account_id, &wa_id, &inbound.message);
                    let already_full = extracted
                        .media_path
                        .as_deref()
                        .is_some_and(|p| p.contains("_full_") && std::path::Path::new(p).is_file());
                    let auto_dl_req = if !already_full {
                        extracted
                            .media_spec
                            .as_ref()
                            .filter(|s| matches!(s.kind, MediaKind::Image | MediaKind::Sticker))
                            .map(|spec| (chat_jid.clone(), wa_id.clone(), spec.clone()))
                    } else {
                        None
                    };
                    let sender_jid_str = inbound.info.source.sender.to_non_ad().to_string();
                    let sender_alt_str = inbound
                        .info
                        .source
                        .sender_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string())
                        .filter(|s| s != &sender_jid_str);
                    let reply_to = extract_wa_quoted_reply(&inbound.message, &chat_name, None);
                    let (location, contact_card, mut poll) =
                        extract_wa_rich_cards(&inbound.message);
                    if let Some(ref mut sp) = poll {
                        sp.creator_jid = Some(sender_jid_str.clone());
                        if !sp.secret.is_empty() && !wa_id.is_empty() {
                            if let Ok(mut guard) = self.poll_secrets.lock() {
                                if guard.len() > 256 {
                                    guard.clear();
                                }
                                guard.insert(
                                    wa_id.clone(),
                                    (
                                        sender_jid_str.clone(),
                                        sp.secret.clone(),
                                        sp.options.clone(),
                                    ),
                                );
                            }
                        }
                    }
                    let sender_jid_for_dl = (!outgoing).then(|| sender_jid_str.clone());
                    let live_msg = LiveMessageData {
                        wa_id,
                        sender,
                        sender_jid: (!outgoing).then_some(sender_jid_str),
                        sender_alt_jid: (!outgoing).then_some(sender_alt_str).flatten(),
                        outgoing,
                        timestamp_secs: ts,
                        time_label,
                        body: extracted.body_override.unwrap_or(body),
                        status: if outgoing {
                            DeliveryStatus::Sent
                        } else {
                            DeliveryStatus::Delivered
                        },
                        media_caption: extracted.media_caption,
                        media_path: extracted.media_path,
                        media_spec: extracted.media_spec,
                        attachment: extracted.attachment,
                        voice_note: extracted.voice_note,
                        reply_to,
                        location,
                        contact_card,
                        poll,
                        delivered_by: Vec::new(),
                        read_by: Vec::new(),
                        played_by: Vec::new(),
                        delivered_at: HashMap::new(),
                        read_at: HashMap::new(),
                        played_at: HashMap::new(),
                        reactions: Vec::new(),
                    };
                    append_live_journal(JournalEvent::InboundMessage {
                        account_id: self.account_id,
                        chat_jid: chat_jid.clone(),
                        alt_jid: alt_jid.clone(),
                        chat_name: chat_name.clone(),
                        is_group,
                        msg: Box::new(live_msg.clone()),
                    });
                    if !outgoing
                        && is_ui_backgrounded()
                        && chrono::Utc::now().timestamp() - live_msg.timestamp_secs <= 600
                    {
                        let cfg = bg_cfg.unwrap_or_default();
                        let now = Local::now();
                        let cur_mins = (now.hour() * 60 + now.minute()) as u16;
                        if should_send_bg_notification(
                            &cfg,
                            self.account_id,
                            &chat_jid,
                            alt_jid.as_deref(),
                            is_group,
                            cur_mins,
                        ) {
                            record_bg_notified(&live_msg.wa_id);
                            let acc_label = cfg
                                .account_names
                                .get(&self.account_id)
                                .cloned()
                                .unwrap_or_else(|| "WhatsApp".to_owned());
                            let (resolved_chat_opt, resolved_sender) =
                                resolve_bg_notification_names(
                                    &cfg,
                                    self.account_id,
                                    &chat_jid,
                                    alt_jid.as_deref(),
                                    is_group,
                                    live_msg.sender_jid.as_deref().unwrap_or(""),
                                    live_msg.sender_alt_jid.as_deref(),
                                    &chat_name,
                                    &live_msg.sender,
                                );
                            let resolved_chat_id = cfg
                                .chat_ids_by_jid
                                .get(&(self.account_id, normalize_bg_jid(&chat_jid)))
                                .copied()
                                .or_else(|| {
                                    alt_jid.as_ref().and_then(|aj| {
                                        cfg.chat_ids_by_jid
                                            .get(&(self.account_id, normalize_bg_jid(aj)))
                                            .copied()
                                    })
                                })
                                .unwrap_or(0);
                            let preview = if !live_msg.body.trim().is_empty() {
                                live_msg.body.clone()
                            } else if let Some(cap) = &live_msg.media_caption {
                                cap.clone()
                            } else if let Some(att) = &live_msg.attachment {
                                format!("File: {}", att.filename)
                            } else if live_msg.voice_note.is_some() {
                                "Voice message".to_owned()
                            } else {
                                "New message".to_owned()
                            };
                            let hide_locked = cfg.hide_when_locked && is_bg_app_locked();
                            let body = if cfg.show_preview && !hide_locked {
                                preview
                            } else {
                                "New message".to_owned()
                            };
                            if is_group && resolved_chat_opt.is_none() && !hide_locked {
                                let _ = self.cmd_tx.send(LiveCommand::PostBgGroupNotification {
                                    account_id: self.account_id,
                                    chat_jid: chat_jid.clone(),
                                    chat_id: resolved_chat_id,
                                    sender_name: resolved_sender,
                                    acc_label,
                                    show_name: cfg.show_name && !hide_locked,
                                    body,
                                });
                            } else {
                                let sender_display = if is_group {
                                    format!(
                                        "{resolved_sender} · {}",
                                        resolved_chat_opt.unwrap_or_else(|| "Group".to_owned())
                                    )
                                } else {
                                    resolved_chat_opt.unwrap_or_else(|| chat_name.clone())
                                };
                                let title = if cfg.show_name && !hide_locked {
                                    format!("{sender_display} · {acc_label}")
                                } else {
                                    format!("OnyxHub · {acc_label}")
                                };
                                dispatch_bg_os_notification(
                                    self.account_id,
                                    resolved_chat_id,
                                    &chat_jid,
                                    title,
                                    body,
                                );
                            }
                        }
                    }
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::InboundMessage {
                            account_id: self.account_id,
                            chat_jid,
                            alt_jid,
                            chat_name,
                            is_group,
                            msg: Box::new(live_msg),
                        },
                    );
                    if let Some((dl_chat_jid, dl_wa_id, dl_spec)) = auto_dl_req {
                        let _ = self.cmd_tx.send(LiveCommand::DownloadMedia {
                            account_id: self.account_id,
                            chat_jid: dl_chat_jid,
                            wa_id: dl_wa_id,
                            spec: dl_spec,
                            save_to_downloads: None,
                            auto_play_voice: false,
                            silent: true,
                            outgoing,
                            sender_jid: sender_jid_for_dl,
                        });
                    }
                }
            }
            Event::UndecryptableMessage(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::Log {
                        level: "WARN",
                        message: format!(
                            "Waiting for primary phone to resend undecryptable message {} in {}.",
                            u.info.id,
                            u.info.source.chat.to_non_ad()
                        ),
                    },
                );
            }
            Event::ChatPresence(cp) => {
                let chat_jid = cp.source.chat.to_non_ad().to_string();
                let sender_alt_str = cp
                    .source
                    .sender_alt
                    .as_ref()
                    .map(|j| j.to_non_ad().to_string());
                let recipient_alt_str = cp
                    .source
                    .recipient_alt
                    .as_ref()
                    .map(|j| j.to_non_ad().to_string());
                let alt_jid = resolve_dm_alt_jid(
                    &chat_jid,
                    chat_jid.ends_with("@g.us"),
                    cp.source.is_from_me,
                    sender_alt_str.as_deref(),
                    recipient_alt_str.as_deref(),
                );
                let typing = match cp.state {
                    ChatActivity::Typing => Some("typing…".to_owned()),
                    ChatActivity::RecordingAudio => Some("recording audio…".to_owned()),
                    ChatActivity::Idle | _ => None,
                };
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::TypingUpdate {
                        account_id: self.account_id,
                        chat_jid,
                        alt_jid,
                        typing,
                    },
                );
            }
            Event::Receipt(r) => {
                // `ReadSelf` / `PlayedSelf` means WE read an incoming message on another device
                // (e.g. our phone) — clear local unread count instead of marking outgoing ticks Read!
                if matches!(r.r#type, ReceiptType::ReadSelf | ReceiptType::PlayedSelf) {
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::ChatStateSync {
                            account_id: self.account_id,
                            jid: r.source.chat.to_non_ad().to_string(),
                            pinned: None,
                            muted: None,
                            archived: None,
                            mark_read: Some(true),
                            deleted: false,
                            cleared: false,
                        },
                    );
                    return;
                }
                let status = match r.r#type {
                    ReceiptType::Played => Some(DeliveryStatus::Played),
                    ReceiptType::Read => Some(DeliveryStatus::Read),
                    ReceiptType::Delivered => Some(DeliveryStatus::Delivered),
                    ReceiptType::Sent | ReceiptType::Sender => Some(DeliveryStatus::Sent),
                    _ => None,
                };
                if let Some(status) = status {
                    let raw_ts = r.timestamp.as_secs();
                    let timestamp_secs = if raw_ts > 0 {
                        raw_ts
                    } else {
                        chrono::Utc::now().timestamp()
                    };
                    let chat_str = r.source.chat.to_non_ad().to_string();
                    let actor_str = r.source.sender.to_non_ad().to_string();
                    let actor_alt = r
                        .source
                        .sender_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string())
                        .filter(|s| s != &actor_str);
                    let sender_alt_str = r
                        .source
                        .sender_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string());
                    let recipient_alt_str = r
                        .source
                        .recipient_alt
                        .as_ref()
                        .map(|j| j.to_non_ad().to_string());
                    let alt_jid = resolve_dm_alt_jid(
                        &chat_str,
                        chat_str.ends_with("@g.us"),
                        r.source.is_from_me,
                        sender_alt_str.as_deref(),
                        recipient_alt_str.as_deref(),
                    );
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::ReceiptUpdate {
                            account_id: self.account_id,
                            chat_jid: chat_str,
                            alt_jid,
                            actor_jid: (!actor_str.is_empty()).then_some(actor_str),
                            actor_alt_jid: actor_alt,
                            wa_ids: r.message_ids.iter().map(|s| s.to_string()).collect(),
                            status,
                            timestamp_secs,
                        },
                    );
                }
            }
            Event::PinUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: u.action.pinned,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::MuteUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: u.action.muted,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::ArchiveUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: u.action.archived,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::MarkChatAsReadUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: u.action.read,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::DeleteChatUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: true,
                        cleared: false,
                    },
                );
            }
            Event::ClearChatUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: true,
                    },
                );
            }
            Event::GroupUpdate(gu) => {
                if let whatsapp_rust::wacore::stanza::groups::GroupNotificationAction::Subject {
                    subject,
                    ..
                } = gu.action.as_ref()
                {
                    let trimmed = subject.trim();
                    if !trimmed.is_empty() {
                        let gjid = gu.group_jid.to_non_ad().to_string();
                        cache_bg_chat_name(self.account_id, &gjid, trimmed);
                        emit(
                            &self.evt_tx,
                            &self.waker,
                            LiveEvent::ContactDetails {
                                account_id: self.account_id,
                                jid: gjid,
                                pn_jid: None,
                                lid_jid: None,
                                display_name: Some(trimmed.to_owned()),
                                about: None,
                                is_business: false,
                                participant_count: None,
                                participants: Vec::new(),
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

fn emit(tx: &mpsc::Sender<LiveEvent>, waker: &UiWaker, ev: LiveEvent) {
    if !UI_ATTACHED.load(Ordering::Relaxed) {
        return;
    }
    let _ = tx.send(ev);
    waker.wake();
}

fn extract_wa_quoted_reply(
    msg: &wa::Message,
    chat_name: &str,
    pushnames: Option<&HashMap<&str, &str>>,
) -> Option<QuotedReply> {
    let base = msg.get_base_message();
    let ctx_info = base
        .extended_text_message
        .as_option()
        .and_then(|m| m.context_info.as_option())
        .or_else(|| {
            base.image_message
                .as_option()
                .and_then(|m| m.context_info.as_option())
        })
        .or_else(|| {
            base.video_message
                .as_option()
                .and_then(|m| m.context_info.as_option())
        })
        .or_else(|| {
            base.audio_message
                .as_option()
                .and_then(|m| m.context_info.as_option())
        })
        .or_else(|| {
            base.document_message
                .as_option()
                .and_then(|m| m.context_info.as_option())
        })
        .or_else(|| {
            base.sticker_message
                .as_option()
                .and_then(|m| m.context_info.as_option())
        })?;
    let quoted = ctx_info.quoted_message.as_option()?;
    let preview = describe_wa_message(quoted)?
        .chars()
        .take(90)
        .collect::<String>();
    let participant = ctx_info
        .participant
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<Jid>()
                .map(|j| j.to_non_ad().to_string())
                .unwrap_or_else(|_| s.to_owned())
        });
    let author = participant
        .as_deref()
        .and_then(|pj| {
            pushnames
                .and_then(|m| m.get(pj).copied())
                .map(ToOwned::to_owned)
        })
        .or_else(|| participant.as_deref().map(friendly_jid_name))
        .unwrap_or_else(|| chat_name.to_owned());
    Some(QuotedReply {
        author,
        preview,
        accent_seed: 0,
        wa_id: ctx_info.stanza_id.clone(),
        participant,
    })
}

fn extract_vcard_phone(vcard: &str) -> Option<String> {
    for line in vcard.lines() {
        let trimmed = line.trim();
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("TEL") {
            if let Some((_, val)) = trimmed.split_once(':') {
                let phone = val.trim();
                if !phone.is_empty() {
                    return Some(phone.to_owned());
                }
            }
        }
    }
    None
}

fn extract_wa_rich_cards(
    msg: &wa::Message,
) -> (
    Option<SharedLocation>,
    Option<SharedContact>,
    Option<SharedPoll>,
) {
    let base = msg.get_base_message();

    let location = if let Some(loc) = base.location_message.as_option() {
        match (loc.degrees_latitude, loc.degrees_longitude) {
            (Some(lat), Some(lon)) => Some(SharedLocation {
                lat,
                lon,
                name: loc.name.clone().filter(|s| !s.trim().is_empty()),
                address: loc.address.clone().filter(|s| !s.trim().is_empty()),
            }),
            _ => None,
        }
    } else if let Some(loc) = base.live_location_message.as_option() {
        match (loc.degrees_latitude, loc.degrees_longitude) {
            (Some(lat), Some(lon)) => Some(SharedLocation {
                lat,
                lon,
                name: loc
                    .caption
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| Some("Live Location".to_owned())),
                address: None,
            }),
            _ => None,
        }
    } else {
        None
    };

    let contact_card = base.contact_message.as_option().map(|c| {
        let name = c
            .display_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Contact".to_owned());
        let phone = c.vcard.as_deref().and_then(extract_vcard_phone);
        SharedContact { name, phone }
    });

    let poll = base
        .poll_creation_message
        .as_option()
        .or_else(|| base.poll_creation_message_v2.as_option())
        .or_else(|| base.poll_creation_message_v3.as_option())
        .map(|p| {
            let question = p
                .name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Poll".to_owned());
            let options = p
                .options
                .iter()
                .filter_map(|o| o.option_name.clone().filter(|s| !s.trim().is_empty()))
                .collect();
            let selectable_count = p.selectable_options_count.unwrap_or(0);
            let secret = msg
                .message_context_info
                .as_option()
                .and_then(|c| c.message_secret.clone())
                .unwrap_or_default();
            SharedPoll {
                question,
                options,
                selectable_count,
                secret,
                creator_jid: None,
                votes: HashMap::new(),
                my_votes: Vec::new(),
            }
        });

    (location, contact_card, poll)
}

fn describe_wa_message(msg: &wa::Message) -> Option<String> {
    let base = msg.get_base_message();
    if let Some(text) = base.text_content() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(img) = base
        .image_message
        .as_option()
        .or_else(|| base.instant_image_message.as_option())
    {
        if let Some(cap) = img.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return Some(format!("Photo: {}", cap.trim()));
        }
        return Some("Photo".to_owned());
    }
    if let Some(vid) = base
        .video_message
        .as_option()
        .or_else(|| base.instant_video_message.as_option())
    {
        if let Some(cap) = vid.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return Some(format!("Video: {}", cap.trim()));
        }
        return Some("Video".to_owned());
    }
    if base.audio_message.as_option().is_some() {
        return Some("Voice message".to_owned());
    }
    if let Some(doc) = base.document_message.as_option() {
        let name = doc
            .file_name
            .as_deref()
            .or(doc.title.as_deref())
            .unwrap_or("Document");
        return Some(format!("File: {name}"));
    }
    if base.sticker_message.as_option().is_some() {
        return Some("Sticker".to_owned());
    }
    if base.location_message.as_option().is_some()
        || base.live_location_message.as_option().is_some()
    {
        return Some("Location shared".to_owned());
    }
    if let Some(contact) = base.contact_message.as_option() {
        let cname = contact.display_name.as_deref().unwrap_or("Contact");
        return Some(format!("Contact: {cname}"));
    }
    if base.contacts_array_message.as_option().is_some() {
        return Some("Shared contacts".to_owned());
    }
    if base.ptv_message.as_option().is_some() {
        return Some("Video note".to_owned());
    }
    if let Some(poll) = base
        .poll_creation_message
        .as_option()
        .or_else(|| base.poll_creation_message_v2.as_option())
        .or_else(|| base.poll_creation_message_v3.as_option())
    {
        let q = poll.name.as_deref().unwrap_or("Poll");
        return Some(format!("Poll: {q}"));
    }
    if let Some(ev) = base.event_message.as_option() {
        let name = ev.name.as_deref().unwrap_or("Event");
        return Some(format!("Event: {name}"));
    }
    if base.album_message.as_option().is_some() {
        return Some("Media album".to_owned());
    }
    if let Some(inv) = base.group_invite_message.as_option() {
        let gname = inv.group_name.as_deref().unwrap_or("Group");
        return Some(format!("Group invite: {gname}"));
    }
    if let Some(inter) = base.interactive_message.as_option() {
        let txt = inter
            .body
            .as_option()
            .and_then(|b| b.text.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Interactive message");
        return Some(txt.to_owned());
    }
    if let Some(btn) = base.buttons_message.as_option() {
        let txt = btn
            .content_text
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Message");
        return Some(txt.to_owned());
    }
    if let Some(lst) = base.list_message.as_option() {
        let txt = lst
            .description
            .as_deref()
            .or(lst.title.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("List message");
        return Some(txt.to_owned());
    }
    if base.template_message.as_option().is_some() {
        return Some("Template message".to_owned());
    }
    if base.order_message.as_option().is_some() {
        return Some("Order".to_owned());
    }
    if base.product_message.as_option().is_some() {
        return Some("Product shared".to_owned());
    }
    None
}

/// Read-only query of `whatsapp-rust`'s SQLite session store to retrieve our own PN/LID
/// user identifiers and recent decrypted `(chat, sender, msg_id, message_ts)` rows so
/// Obsidian Chat can automatically recover any missed messages via WhatsApp PDO.
type RecentMsgSecretRow = (String, String, String, i64);

fn query_recent_msg_secrets(db_path: &Path, min_ts: i64) -> (Vec<String>, Vec<RecentMsgSecretRow>) {
    use std::ffi::{CStr, CString};
    use std::ptr;

    let mut own_users = Vec::new();
    let mut rows = Vec::new();
    let Some(path_str) = db_path.to_str() else {
        return (own_users, rows);
    };
    let Ok(c_path) = CString::new(path_str) else {
        return (own_users, rows);
    };

    unsafe {
        let mut db: *mut libsqlite3_sys::sqlite3 = ptr::null_mut();
        let rc = libsqlite3_sys::sqlite3_open_v2(
            c_path.as_ptr(),
            &mut db,
            libsqlite3_sys::SQLITE_OPEN_READONLY,
            ptr::null(),
        );
        if rc != libsqlite3_sys::SQLITE_OK || db.is_null() {
            if !db.is_null() {
                libsqlite3_sys::sqlite3_close(db);
            }
            return (own_users, rows);
        }
        libsqlite3_sys::sqlite3_busy_timeout(db, 1500);

        let read_text = |stmt: *mut libsqlite3_sys::sqlite3_stmt, col: i32| -> Option<String> {
            let p = libsqlite3_sys::sqlite3_column_text(stmt, col);
            if p.is_null() {
                None
            } else {
                Some(CStr::from_ptr(p.cast()).to_string_lossy().into_owned())
            }
        };

        // 1) Own PN & LID user strings
        if let Ok(q_dev) = CString::new("SELECT pn, lid FROM device LIMIT 1") {
            let mut stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
            if libsqlite3_sys::sqlite3_prepare_v2(
                db,
                q_dev.as_ptr(),
                -1,
                &mut stmt,
                ptr::null_mut(),
            ) == libsqlite3_sys::SQLITE_OK
                && !stmt.is_null()
            {
                if libsqlite3_sys::sqlite3_step(stmt) == libsqlite3_sys::SQLITE_ROW {
                    for col in [0, 1] {
                        if let Some(raw) = read_text(stmt, col) {
                            let user = raw
                                .parse::<Jid>()
                                .map(|j| j.to_non_ad().user.to_string())
                                .unwrap_or_else(|_| {
                                    raw.split('@')
                                        .next()
                                        .unwrap_or(&raw)
                                        .split(':')
                                        .next()
                                        .unwrap_or(&raw)
                                        .to_owned()
                                });
                            if !user.is_empty() {
                                own_users.push(user);
                            }
                        }
                    }
                }
                libsqlite3_sys::sqlite3_finalize(stmt);
            }
        }

        // 2) Recent msg_secrets rows (newest first)
        if let Ok(q_sec) = CString::new(
            "SELECT chat, sender, msg_id, message_ts FROM msg_secrets WHERE message_ts >= ?1 ORDER BY message_ts DESC LIMIT 250",
        ) {
            let mut stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
            if libsqlite3_sys::sqlite3_prepare_v2(
                db,
                q_sec.as_ptr(),
                -1,
                &mut stmt,
                ptr::null_mut(),
            ) == libsqlite3_sys::SQLITE_OK
                && !stmt.is_null()
            {
                libsqlite3_sys::sqlite3_bind_int64(stmt, 1, min_ts);
                while libsqlite3_sys::sqlite3_step(stmt) == libsqlite3_sys::SQLITE_ROW {
                    let chat = read_text(stmt, 0).unwrap_or_default();
                    let sender = read_text(stmt, 1).unwrap_or_default();
                    let msg_id = read_text(stmt, 2).unwrap_or_default();
                    let ts = libsqlite3_sys::sqlite3_column_int64(stmt, 3);
                    if !chat.is_empty() && !sender.is_empty() && !msg_id.is_empty() {
                        rows.push((chat, sender, msg_id, ts));
                    }
                }
                libsqlite3_sys::sqlite3_finalize(stmt);
            }
        }

        libsqlite3_sys::sqlite3_close(db);
    }

    (own_users, rows)
}

pub fn friendly_jid_name(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    let user = user.split(':').next().unwrap_or(user);
    if user.chars().all(|c| c.is_ascii_digit()) && user.len() >= 7 {
        format!("+{user}")
    } else if user.is_empty() {
        jid.to_owned()
    } else {
        user.to_owned()
    }
}

pub fn format_unix_ts(ts_secs: i64) -> (String, String) {
    if ts_secs <= 0 {
        return (String::new(), "Today".to_owned());
    }
    let Some(dt) = Local.timestamp_opt(ts_secs, 0).single() else {
        return (String::new(), "Today".to_owned());
    };
    let today = Local::now().date_naive();
    let msg_date = dt.date_naive();
    let time_label = dt.format("%H:%M").to_string();
    let date_label = if msg_date == today {
        "Today".to_owned()
    } else if Some(msg_date) == today.pred_opt() {
        "Yesterday".to_owned()
    } else {
        dt.format("%A, %-d %B %Y").to_string()
    };
    (time_label, date_label)
}

pub fn session_db_path(account_id: u64) -> PathBuf {
    crate::model::app_data_dir()
        .join("sessions")
        .join(format!("account_{account_id}.db"))
}

pub fn has_saved_session(account_id: u64) -> bool {
    let p = session_db_path(account_id);
    std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)
}

/// Removes an account's isolated SQLite session database and all cached contact avatars on disk.
pub fn purge_account_local_files(account_id: u64) {
    let db_path = session_db_path(account_id);
    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
    let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));

    let avatar_dir = crate::model::app_data_dir().join("avatars");
    let prefix = format!("acc_{account_id}_");
    if let Ok(entries) = std::fs::read_dir(&avatar_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    let media_dir = crate::model::app_data_dir().join("media_cache");
    if let Ok(entries) = std::fs::read_dir(&media_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

#[derive(Default)]
struct ExtractedMedia {
    body_override: Option<String>,
    media_caption: Option<String>,
    media_path: Option<String>,
    media_spec: Option<MediaDownloadSpec>,
    attachment: Option<DocAttachment>,
    voice_note: Option<VoiceNote>,
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(48)
        .collect()
}

pub fn media_cache_path(account_id: u64, wa_id: &str, ext: &str, is_thumb: bool) -> PathBuf {
    let safe_id = sanitize_id(wa_id);
    let kind_tag = if is_thumb { "thumb" } else { "full" };
    crate::model::app_data_dir()
        .join("media_cache")
        .join(format!("acc_{account_id}_{kind_tag}_{safe_id}.{ext}"))
}

fn extension_for_media(kind: MediaKind, mimetype: &str, filename: Option<&str>) -> String {
    if let Some(name) = filename {
        if let Some(ext) = std::path::Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
        {
            let clean: String = ext
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(8)
                .collect();
            if !clean.is_empty() {
                return clean.to_ascii_lowercase();
            }
        }
    }
    let mt = mimetype.to_ascii_lowercase();
    if mt.contains("png") {
        "png".to_owned()
    } else if mt.contains("webp") {
        "webp".to_owned()
    } else if mt.contains("jpeg") || mt.contains("jpg") {
        "jpg".to_owned()
    } else if mt.contains("pdf") {
        "pdf".to_owned()
    } else if mt.contains("ogg") || mt.contains("opus") {
        "ogg".to_owned()
    } else if mt.contains("mpeg") || mt.contains("mp3") {
        "mp3".to_owned()
    } else if mt.contains("mp4") {
        if matches!(kind, MediaKind::Audio) {
            "m4a".to_owned()
        } else {
            "mp4".to_owned()
        }
    } else {
        match kind {
            MediaKind::Image => "jpg".to_owned(),
            MediaKind::Sticker => "webp".to_owned(),
            MediaKind::Video => "mp4".to_owned(),
            MediaKind::Audio => "ogg".to_owned(),
            MediaKind::Document => "bin".to_owned(),
        }
    }
}

fn is_valid_cached_media_bytes(kind: MediaKind, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if matches!(kind, MediaKind::Image | MediaKind::Sticker) {
        matches!(
            image::guess_format(bytes),
            Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
        )
    } else {
        true
    }
}

fn cached_media_file_size_if_valid(kind: MediaKind, path: &std::path::Path) -> Option<u64> {
    let len = std::fs::metadata(path).ok()?.len();
    if len == 0 {
        return None;
    }
    if matches!(kind, MediaKind::Image | MediaKind::Sticker) {
        use std::io::Read;
        let mut f = std::fs::File::open(path).ok()?;
        let mut head = [0u8; 64];
        let n = f.read(&mut head).ok()?;
        if !is_valid_cached_media_bytes(kind, &head[..n]) {
            return None;
        }
    }
    Some(len)
}

fn existing_full_media_cache_path(
    account_id: u64,
    wa_id: &str,
    kind: MediaKind,
    mimetype: &str,
    filename: Option<&str>,
) -> Option<String> {
    if wa_id.is_empty() {
        return None;
    }
    let ext = extension_for_media(kind, mimetype, filename);
    let path = media_cache_path(account_id, wa_id, &ext, false);
    if !path.is_file() {
        return None;
    }
    cached_media_file_size_if_valid(kind, &path).map(|_| path.to_string_lossy().into_owned())
}

fn save_thumbnail(account_id: u64, wa_id: &str, bytes: &[u8]) -> Option<String> {
    if wa_id.is_empty() || bytes.len() < 32 {
        return None;
    }
    let ext = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        image::ImageFormat::WebP => "webp",
        _ => return None,
    };
    let path = media_cache_path(account_id, wa_id, ext, true);
    let needs_write = !path.is_file()
        || std::fs::metadata(&path)
            .ok()
            .is_none_or(|m| m.len() == 0);
    if needs_write {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&path, bytes).is_err() {
            return None;
        }
    }
    Some(path.to_string_lossy().into_owned())
}

/// Strips any directory components, traversal (`..`), control characters, and leading dots
/// from an untrusted remote filename so it can never escape the target download folder.
pub(crate) fn sanitize_download_filename(raw: &str, fallback_ext: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let cleaned = cleaned.trim_start_matches('.').trim();
    let cleaned = cleaned.replace("..", "_");
    let capped: String = cleaned.chars().take(120).collect();
    if capped.is_empty() || capped == "." || capped == ".." {
        let safe_ext: String = fallback_ext
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        if safe_ext.is_empty() {
            "media_download.bin".to_owned()
        } else {
            format!("media_download.{safe_ext}")
        }
    } else {
        capped
    }
}

fn write_optional_download_copy(
    dl_dir: Option<&std::path::Path>,
    filename: &str,
    bytes: &[u8],
) -> Option<PathBuf> {
    let dir = dl_dir?;
    let safe_name = sanitize_download_filename(filename, "bin");
    let _ = std::fs::create_dir_all(dir);
    let dest = dir.join(&safe_name);
    std::fs::write(&dest, bytes).ok().map(|_| dest)
}

async fn try_media_reupload_direct_path(
    client: &whatsapp_rust::Client,
    chat_jid: &str,
    wa_id: &str,
    outgoing: bool,
    sender_jid: Option<&str>,
    media_key: &[u8],
) -> Option<String> {
    if wa_id.is_empty() || media_key.len() != 32 {
        return None;
    }
    let key_arr: [u8; 32] = media_key.try_into().ok()?;
    let chat = chat_jid.parse::<Jid>().ok()?;
    let msg_id = MessageId::new(wa_id).ok()?;
    let sender = if outgoing {
        None
    } else {
        sender_jid.and_then(|s| s.parse::<Jid>().ok())
    };
    let target = MessageRef::new(&chat, msg_id, sender.as_ref(), outgoing).ok()?;
    match client
        .media_reupload()
        .request(&MediaReuploadRequest {
            target,
            media_key: &key_arr,
        })
        .await
    {
        Ok(MediaRetryResult::Success { direct_path }) => {
            Some(normalize_direct_path(Some(&direct_path), None).unwrap_or(direct_path))
        }
        _ => None,
    }
}

fn normalize_direct_path(direct_path: Option<&String>, url: Option<&String>) -> Option<String> {
    for cand in [direct_path, url].into_iter().flatten() {
        let trimmed = cand.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(after_scheme) = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
        {
            if let Some(slash_idx) = after_scheme.find('/') {
                let path_part = &after_scheme[slash_idx..];
                if path_part.len() > 1 {
                    return Some(path_part.to_owned());
                }
            }
            continue;
        }
        if trimmed.starts_with('/') {
            return Some(trimmed.to_owned());
        }
        return Some(format!("/{trimmed}"));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn make_spec(
    kind: MediaKind,
    direct_path: Option<&String>,
    url: Option<&String>,
    media_key: Option<&Vec<u8>>,
    file_sha256: Option<&Vec<u8>>,
    file_enc_sha256: Option<&Vec<u8>>,
    file_length: Option<u64>,
    mimetype: Option<&String>,
    filename: Option<String>,
) -> Option<MediaDownloadSpec> {
    let dp = normalize_direct_path(direct_path, url)?;
    let mk = media_key.filter(|b| b.len() == 32)?.clone();
    let sha = file_sha256.filter(|b| b.len() == 32)?.clone();
    let esha = file_enc_sha256.filter(|b| b.len() == 32)?.clone();
    Some(MediaDownloadSpec {
        direct_path: dp,
        media_key: mk,
        file_sha256: sha,
        file_enc_sha256: esha,
        file_length: file_length.unwrap_or(0),
        kind,
        mimetype: mimetype.cloned().unwrap_or_default(),
        filename,
    })
}

fn extract_wa_media(account_id: u64, wa_id: &str, msg: &wa::Message) -> ExtractedMedia {
    let base = msg.get_base_message();
    let mut out = ExtractedMedia::default();

    if let Some(img) = base
        .image_message
        .as_option()
        .or_else(|| base.instant_image_message.as_option())
    {
        let cap = img
            .caption
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        out.body_override = Some(cap.clone().unwrap_or_default());
        out.media_caption = Some(cap.unwrap_or_else(|| "Photo".to_owned()));
        out.media_path = existing_full_media_cache_path(
            account_id,
            wa_id,
            MediaKind::Image,
            img.mimetype.as_deref().unwrap_or(""),
            None,
        )
        .or_else(|| {
            img.jpeg_thumbnail
                .as_deref()
                .and_then(|thumb| save_thumbnail(account_id, wa_id, thumb))
        });
        out.media_spec = make_spec(
            MediaKind::Image,
            img.direct_path.as_ref(),
            img.url.as_ref(),
            img.media_key.as_ref(),
            img.file_sha256.as_ref(),
            img.file_enc_sha256.as_ref(),
            img.file_length,
            img.mimetype.as_ref(),
            None,
        );
        return out;
    }

    if let Some(stk) = base.sticker_message.as_option() {
        out.body_override = Some(String::new());
        out.media_caption = Some("Sticker".to_owned());
        out.media_path = existing_full_media_cache_path(
            account_id,
            wa_id,
            MediaKind::Sticker,
            stk.mimetype.as_deref().unwrap_or(""),
            None,
        )
        .or_else(|| {
            stk.png_thumbnail
                .as_deref()
                .and_then(|thumb| save_thumbnail(account_id, wa_id, thumb))
        });
        out.media_spec = make_spec(
            MediaKind::Sticker,
            stk.direct_path.as_ref(),
            stk.url.as_ref(),
            stk.media_key.as_ref(),
            stk.file_sha256.as_ref(),
            stk.file_enc_sha256.as_ref(),
            stk.file_length,
            stk.mimetype.as_ref(),
            None,
        );
        return out;
    }

    if let Some(vid) = base
        .video_message
        .as_option()
        .or_else(|| base.instant_video_message.as_option())
        .or_else(|| base.ptv_message.as_option())
    {
        let cap = vid
            .caption
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        out.body_override = Some(cap.clone().unwrap_or_default());
        out.media_caption = Some(cap.unwrap_or_else(|| "Video".to_owned()));
        out.media_path = existing_full_media_cache_path(
            account_id,
            wa_id,
            MediaKind::Video,
            vid.mimetype.as_deref().unwrap_or(""),
            None,
        )
        .or_else(|| {
            vid.jpeg_thumbnail
                .as_deref()
                .and_then(|thumb| save_thumbnail(account_id, wa_id, thumb))
        });
        out.media_spec = make_spec(
            MediaKind::Video,
            vid.direct_path.as_ref(),
            vid.url.as_ref(),
            vid.media_key.as_ref(),
            vid.file_sha256.as_ref(),
            vid.file_enc_sha256.as_ref(),
            vid.file_length,
            vid.mimetype.as_ref(),
            None,
        );
        return out;
    }

    if let Some(doc) = base.document_message.as_option() {
        let raw_fname = doc
            .file_name
            .as_deref()
            .or(doc.title.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Document");
        let fname = sanitize_download_filename(raw_fname, "bin");
        let size_bytes = doc.file_length.unwrap_or(0);
        let ext_label = std::path::Path::new(&fname)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "FILE".to_owned());
        let size_label = format_bytes_short(size_bytes);
        out.body_override = Some(
            doc.caption
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_owned(),
        );
        out.attachment = Some(DocAttachment {
            filename: fname.clone(),
            meta: format!("{ext_label} · {size_label}"),
            size_bytes,
        });
        out.media_spec = make_spec(
            MediaKind::Document,
            doc.direct_path.as_ref(),
            doc.url.as_ref(),
            doc.media_key.as_ref(),
            doc.file_sha256.as_ref(),
            doc.file_enc_sha256.as_ref(),
            doc.file_length,
            doc.mimetype.as_ref(),
            Some(fname),
        );
        return out;
    }

    if let Some(aud) = base.audio_message.as_option() {
        let dur = aud.seconds.unwrap_or(0);
        let bars = if let Some(wf) = aud.waveform.as_deref().filter(|w| !w.is_empty()) {
            let step = (wf.len() as f32 / 24.0).max(1.0);
            (0..24)
                .map(|i| {
                    let idx = ((i as f32 * step) as usize).min(wf.len() - 1);
                    let v = (wf[idx] as f32 / 100.0 * 10.0).round() as u8;
                    v.clamp(2, 10)
                })
                .collect()
        } else {
            vec![
                4, 7, 5, 9, 6, 8, 4, 10, 7, 5, 8, 9, 6, 4, 7, 9, 5, 6, 8, 4, 6, 5, 4, 3,
            ]
        };
        out.body_override = Some(String::new());
        out.voice_note = Some(VoiceNote {
            duration_secs: dur,
            bars,
        });
        out.media_spec = make_spec(
            MediaKind::Audio,
            aud.direct_path.as_ref(),
            aud.url.as_ref(),
            aud.media_key.as_ref(),
            aud.file_sha256.as_ref(),
            aud.file_enc_sha256.as_ref(),
            aud.file_length,
            aud.mimetype.as_ref(),
            None,
        );
        return out;
    }

    out
}

fn format_bytes_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", (bytes / 1024).max(1))
    } else if bytes > 0 {
        format!("{bytes} B")
    } else {
        "File".to_owned()
    }
}

fn build_image_thumbnail(bytes: &[u8]) -> (Option<(u32, u32)>, Option<Vec<u8>>) {
    let Ok(img) = image::load_from_memory(bytes) else {
        return (None, None);
    };
    let dims = (img.width(), img.height());
    let thumb = img.thumbnail(160, 160);
    let mut buf = std::io::Cursor::new(Vec::new());
    if thumb
        .to_rgb8()
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .is_ok()
    {
        (Some(dims), Some(buf.into_inner()))
    } else {
        (Some(dims), None)
    }
}

fn avatar_cache_path(account_id: u64, jid: &Jid) -> PathBuf {
    let sanitized: String = jid
        .to_string()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    crate::model::app_data_dir()
        .join("avatars")
        .join(format!("acc_{account_id}_{sanitized}.img"))
}

async fn fetch_and_cache_avatar(
    client: &Arc<Client>,
    account_id: u64,
    jid: &Jid,
    is_group: bool,
    force_refresh: bool,
) -> Option<PathBuf> {
    let path = avatar_cache_path(account_id, jid);
    if !force_refresh
        && std::fs::metadata(&path)
            .map(|m| m.len() > 64)
            .unwrap_or(false)
    {
        return Some(path);
    }
    let target = if is_group {
        ProfilePictureTarget::Group(jid)
    } else {
        ProfilePictureTarget::Contact(jid)
    };
    let request = ProfilePictureRequest::new(target, ProfilePictureType::Preview);
    let pic = client.pictures().lookup(request).await.ok()?.into_found()?;
    if pic.url.is_empty() {
        return None;
    }
    let resp = client
        .http_client()
        .execute(HttpRequest::get(pic.url))
        .await
        .ok()?;
    if resp.body.len() < 64 {
        return None;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, &resp.body).ok()?;
    Some(path)
}

/// Runs a short headless live handshake against WhatsApp servers to verify
/// real WebSocket + QR generation works on this machine, then cleans up.
pub fn self_test_live_qr() -> Result<String, String> {
    let temp_db =
        std::env::temp_dir().join(format!("obsidian_chat_qr_test_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&temp_db);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;

    let result = rt.block_on(async {
        let store = SqliteStore::open(&temp_db.to_string_lossy())
            .await
            .map_err(|e| e.to_string())?;
        let (tx, mut rx) = tokio_mpsc::unbounded_channel::<String>();
        struct TestHandler(tokio_mpsc::UnboundedSender<String>);
        impl EventHandler for TestHandler {
            fn handle_event(&self, event: Arc<Event>) {
                if let Event::PairingQrCode(qr) = event.as_ref() {
                    let _ = self.0.send(qr.code.clone());
                }
            }
        }
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(
                DevicePropsOverride::new()
                    .with_os("OnyxHub")
                    .with_platform_type(wa::device_props::PlatformType::DESKTOP),
            )
            .with_event_handler(TestHandler(tx))
            .build()
            .await
            .map_err(|e| e.to_string())?;

        let handle = bot.spawn();
        let res = match tokio::time::timeout(std::time::Duration::from_secs(18), rx.recv()).await {
            Ok(Some(code)) => Ok(code),
            Ok(None) => Err("Event channel closed before QR arrived".to_owned()),
            Err(_) => Err("Timed out waiting for live QR code from WhatsApp".to_owned()),
        };
        drop(handle);
        res
    });

    let _ = std::fs::remove_file(&temp_db);
    let _ = std::fs::remove_file(format!("{}-wal", temp_db.display()));
    let _ = std::fs::remove_file(format!("{}-shm", temp_db.display()));
    result
}

/// Resolves the alternate JID (`@lid` <-> `@s.whatsapp.net`) for a 1:1 DM event
/// without ever cross-falling back between `sender_alt` and `recipient_alt`
/// (which would attribute the user's own LID/PN to another contact).
pub(crate) fn resolve_dm_alt_jid(
    chat_jid: &str,
    is_group: bool,
    outgoing: bool,
    sender_alt: Option<&str>,
    recipient_alt: Option<&str>,
) -> Option<String> {
    if is_group || chat_jid.ends_with("@g.us") {
        return None;
    }
    let chosen = if outgoing { recipient_alt } else { sender_alt }?.trim();
    if chosen.is_empty() || chosen == chat_jid {
        return None;
    }
    let chat_is_lid = chat_jid.ends_with("@lid");
    let chat_is_pn = chat_jid.ends_with("@s.whatsapp.net");
    let chosen_is_lid = chosen.ends_with("@lid");
    let chosen_is_pn = chosen.ends_with("@s.whatsapp.net");
    if !((chat_is_lid && chosen_is_pn) || (chat_is_pn && chosen_is_lid)) {
        return None;
    }
    Some(chosen.to_owned())
}

#[cfg(test)]
mod bg_sync_tests {
    use super::*;

    #[test]
    fn app_settings_background_flags_default_false_on_legacy_json() {
        let s: AppSettings = serde_json::from_str("{}").expect("empty JSON should deserialize");
        assert!(!s.run_in_background);
        assert!(!s.bg_permission_dismissed);
    }

    #[test]
    fn bg_notification_filter_respects_mute_groups_and_quiet_hours() {
        let mut cfg = BgNotifyConfig {
            enabled: true,
            show_name: true,
            show_preview: true,
            hide_when_locked: false,
            global_mute: false,
            mute_groups_only: true,
            quiet_hours_enabled: true,
            quiet_hours_start: "23:00".to_owned(),
            quiet_hours_end: "07:30".to_owned(),
            account_names: HashMap::new(),
            muted_accounts: HashSet::from([9]),
            muted_chat_jids: HashSet::from([(1, "muted@s.whatsapp.net".to_owned())]),
            chat_ids_by_jid: HashMap::new(),
            chat_names_by_jid: HashMap::new(),
            contact_names_by_jid: HashMap::new(),
        };

        // Allowed DM at 14:00
        assert!(should_send_bg_notification(
            &cfg,
            1,
            "alice@s.whatsapp.net",
            None,
            false,
            14 * 60
        ));
        // Suppressed individually muted chat
        assert!(!should_send_bg_notification(
            &cfg,
            1,
            "muted@s.whatsapp.net",
            None,
            false,
            14 * 60
        ));
        // Suppressed group when mute_groups_only=true
        assert!(!should_send_bg_notification(
            &cfg,
            1,
            "grp@g.us",
            None,
            true,
            14 * 60
        ));
        // Suppressed muted account
        assert!(!should_send_bg_notification(
            &cfg,
            9,
            "alice@s.whatsapp.net",
            None,
            false,
            14 * 60
        ));
        // Suppressed during overnight quiet hours (23:30 and 06:00)
        assert!(!should_send_bg_notification(
            &cfg,
            1,
            "alice@s.whatsapp.net",
            None,
            false,
            23 * 60 + 30
        ));
        assert!(!should_send_bg_notification(
            &cfg,
            1,
            "alice@s.whatsapp.net",
            None,
            false,
            6 * 60
        ));
        // Allowed right at quiet-hours end boundary (07:30)
        assert!(should_send_bg_notification(
            &cfg,
            1,
            "alice@s.whatsapp.net",
            None,
            false,
            7 * 60 + 30
        ));
        // Suppressed when global_mute=true
        cfg.global_mute = true;
        assert!(!should_send_bg_notification(
            &cfg,
            1,
            "alice@s.whatsapp.net",
            None,
            false,
            14 * 60
        ));
    }

    #[test]
    fn bg_notified_wa_id_dedup_consumes_once() {
        let unique = format!("bg_dedup_test_{}", std::process::id());
        assert!(!take_bg_notified(&unique));
        record_bg_notified(&unique);
        assert!(take_bg_notified(&unique));
        assert!(!take_bg_notified(&unique));
    }

    #[test]
    fn bg_notification_resolves_group_name_nickname_and_sender() {
        use crate::model::Chat;
        let aid = 9901;
        let settings = AppSettings::default();
        let mut group_chat = Chat {
            id: 42,
            wa_jid: Some("120363000000123456@g.us".to_owned()),
            alt_jid: None,
            name: "Family Group".to_owned(),
            nickname: None,
            initials: "FG".to_owned(),
            phone: String::new(),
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
            avatar_seed: 1,
            last_timestamp_secs: 0,
            last_time: String::new(),
            messages: Vec::new(),
            draft: String::new(),
        };
        let mut raw_group = group_chat.clone();
        raw_group.id = 43;
        raw_group.wa_jid = Some("120363999999999999@g.us".to_owned());
        raw_group.name = "+120363999999999999".to_owned();

        let mut nick_group = group_chat.clone();
        nick_group.id = 44;
        nick_group.wa_jid = Some("120363111111111111@g.us".to_owned());
        nick_group.name = "Work Team".to_owned();
        nick_group.nickname = Some("Work".to_owned());
        group_chat.name = "Family".to_owned();

        let acc = Account {
            id: aid,
            name: "Personal".to_owned(),
            initials: "PE".to_owned(),
            provider: AccountProvider::WhatsApp,
            teams_url: String::new(),
            teams_auto_launch: false,
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            live_synced: true,
            phone: String::new(),
            notify_sound: crate::model::NotificationTone::Default,
            chats: vec![group_chat, raw_group, nick_group],
            active_chat_id: None,
            contact_names: HashMap::from([
                ("905551112233@s.whatsapp.net".to_owned(), "Alice".to_owned()),
            ]),
            lid_pn_map: HashMap::from([(
                "100000001@lid".to_owned(),
                "905551112233@s.whatsapp.net".to_owned(),
            )]),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
        };

        // Live-cached group subject should survive sync_bg_notify_config when persisted chat still has raw number.
        cache_bg_chat_name(aid, "120363999999999999@g.us", "Weekend Plan");
        sync_bg_notify_config(&settings, &[acc]);

        let cfg = BG_NOTIFY_CONFIG
            .get()
            .expect("config initialized")
            .lock()
            .expect("config lock")
            .clone();

        // Group subject resolved from synced chat + sender resolved via LID->PN contact_names map.
        let (gname, sname) = resolve_bg_notification_names(
            &cfg,
            aid,
            "120363000000123456@g.us",
            None,
            true,
            "100000001:4@lid",
            None,
            "+120363000000123456",
            "+100000001",
        );
        assert_eq!(gname.as_deref(), Some("Family"));
        assert_eq!(sname, "Alice");

        // Nickname preferred over original group subject.
        let (nick_name, _) = resolve_bg_notification_names(
            &cfg,
            aid,
            "120363111111111111@g.us",
            None,
            true,
            "100000001@lid",
            None,
            "+120363111111111111",
            "Alice",
        );
        assert_eq!(nick_name.as_deref(), Some("Work"));

        // Live-cached group name preserved even when persisted Chat.name is still a raw number.
        let (preserved, _) = resolve_bg_notification_names(
            &cfg,
            aid,
            "120363999999999999@g.us",
            None,
            true,
            "100000001@lid",
            None,
            "+120363999999999999",
            "Alice",
        );
        assert_eq!(preserved.as_deref(), Some("Weekend Plan"));

        // Unknown group with only raw numeric fallback returns None so caller fetches live metadata.
        let (unknown_group, _) = resolve_bg_notification_names(
            &cfg,
            aid,
            "120363777777777777@g.us",
            None,
            true,
            "905551112233@s.whatsapp.net",
            None,
            "+120363777777777777",
            "Bob",
        );
        assert_eq!(unknown_group, None);
    }

    #[test]
    fn resolve_dm_alt_jid_never_crosses_sender_and_recipient_alt() {
        // Outgoing DM must NEVER fall back to sender_alt (the sender's own LID).
        assert_eq!(
            resolve_dm_alt_jid(
                "905551112233@s.whatsapp.net",
                false,
                true,
                Some("999000111@lid"),
                None,
            ),
            None
        );
        // Incoming DM must NEVER fall back to recipient_alt (the recipient's own LID).
        assert_eq!(
            resolve_dm_alt_jid(
                "905551112233@s.whatsapp.net",
                false,
                false,
                None,
                Some("999000111@lid"),
            ),
            None
        );
        // Valid opposite-domain peer alt is preserved for outgoing (recipient_alt) and incoming (sender_alt).
        assert_eq!(
            resolve_dm_alt_jid(
                "905551112233@s.whatsapp.net",
                false,
                true,
                Some("999000111@lid"),
                Some("100000001@lid"),
            ),
            Some("100000001@lid".to_owned())
        );
        assert_eq!(
            resolve_dm_alt_jid(
                "100000001@lid",
                false,
                false,
                Some("905551112233@s.whatsapp.net"),
                Some("905559998877@s.whatsapp.net"),
            ),
            Some("905551112233@s.whatsapp.net".to_owned())
        );
        // Same-domain alt (LID<->LID or PN<->PN) or group DM returns None.
        assert_eq!(
            resolve_dm_alt_jid(
                "100000001@lid",
                false,
                true,
                None,
                Some("999000111@lid"),
            ),
            None
        );
        assert_eq!(
            resolve_dm_alt_jid(
                "120363000000123456@g.us",
                true,
                false,
                Some("905551112233@s.whatsapp.net"),
                None,
            ),
            None
        );
    }

    #[test]
    fn presence_policy_toggles_between_automatic_and_manual_for_stealth_status() {
        set_hide_my_online_status(false);
        assert_eq!(current_presence_policy(), PresencePolicy::Automatic);
        set_hide_my_online_status(true);
        assert_eq!(current_presence_policy(), PresencePolicy::Manual);
        set_hide_my_online_status(false);
        assert_eq!(current_presence_policy(), PresencePolicy::Automatic);
    }

    struct CleanupTestFile(PathBuf);
    impl Drop for CleanupTestFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn sample_encoded_image(fmt: image::ImageFormat) -> Vec<u8> {
        let mut img = image::RgbImage::new(16, 16);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 15) as u8, (y * 15) as u8, 128]);
        }
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut cursor, fmt)
            .expect("encode test image");
        cursor.into_inner()
    }

    #[test]
    fn save_thumbnail_rejects_corrupt_bytes_and_writes_valid_image_with_matching_ext() {
        let aid = 9_999_881;
        assert_eq!(save_thumbnail(aid, "TEST_CORRUPT_01", &[0u8; 64]), None);
        assert_eq!(save_thumbnail(aid, "TEST_TINY_01", &[0xFF, 0xD8, 0xFF]), None);

        let png_bytes = sample_encoded_image(image::ImageFormat::Png);
        assert!(png_bytes.len() >= 32);
        let expected_png = media_cache_path(aid, "TEST_VALID_PNG_01", "png", true);
        let _guard_png = CleanupTestFile(expected_png.clone());
        let saved_png = save_thumbnail(aid, "TEST_VALID_PNG_01", &png_bytes);
        assert_eq!(
            saved_png.as_deref(),
            Some(expected_png.to_string_lossy().as_ref())
        );
        assert!(expected_png.is_file());

        let jpg_bytes = sample_encoded_image(image::ImageFormat::Jpeg);
        assert!(jpg_bytes.len() >= 32);
        let expected_jpg = media_cache_path(aid, "TEST_VALID_JPG_01", "jpg", true);
        let _guard_jpg = CleanupTestFile(expected_jpg.clone());
        let saved_jpg = save_thumbnail(aid, "TEST_VALID_JPG_01", &jpg_bytes);
        assert_eq!(
            saved_jpg.as_deref(),
            Some(expected_jpg.to_string_lossy().as_ref())
        );
        assert!(expected_jpg.is_file());
    }

    #[test]
    fn extract_wa_media_prefers_valid_existing_full_cache_over_thumbnail() {
        let aid = 9_999_882;
        let wa_id = "TEST_FULL_PREF_01";
        let full_path = media_cache_path(aid, wa_id, "jpg", false);
        if let Some(parent) = full_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let jpg_bytes = sample_encoded_image(image::ImageFormat::Jpeg);
        std::fs::write(&full_path, &jpg_bytes).expect("write test full cache");
        let _guard_full = CleanupTestFile(full_path.clone());

        let thumb_bytes = sample_encoded_image(image::ImageFormat::Png);
        let thumb_path = media_cache_path(aid, "TEST_THUMB_FALLBACK_01", "png", true);
        let _guard_thumb = CleanupTestFile(thumb_path.clone());

        let mut im = wa::message::ImageMessage::default();
        im.mimetype = Some("image/jpeg".to_owned());
        im.direct_path = Some("/v/t62.7118-24/abc".to_owned());
        im.media_key = Some(vec![1u8; 32]);
        im.file_sha256 = Some(vec![2u8; 32]);
        im.file_enc_sha256 = Some(vec![3u8; 32]);
        im.file_length = Some(jpg_bytes.len() as u64);
        im.jpeg_thumbnail = Some(thumb_bytes);
        let mut msg = wa::Message::default();
        msg.image_message = MessageField::some(im);

        let extracted_full = extract_wa_media(aid, wa_id, &msg);
        assert_eq!(
            extracted_full.media_path.as_deref(),
            Some(full_path.to_string_lossy().as_ref())
        );
        assert!(matches!(
            extracted_full.media_spec.as_ref().map(|s| s.kind),
            Some(MediaKind::Image)
        ));

        let extracted_thumb = extract_wa_media(aid, "TEST_THUMB_FALLBACK_01", &msg);
        assert_eq!(
            extracted_thumb.media_path.as_deref(),
            Some(thumb_path.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn normalize_direct_path_extracts_path_from_direct_path_and_full_url() {
        let rel = "/v/t62.7118-24/12345_abc".to_owned();
        let no_slash = "v/t62.7118-24/12345_abc".to_owned();
        let empty = "   ".to_owned();
        let full_url = "https://mmg.whatsapp.net/v/t62.7118-24/98765_def?ccb=11-4&oh=xyz".to_owned();
        let bare_host = "https://mmg.whatsapp.net/".to_owned();

        assert_eq!(normalize_direct_path(Some(&rel), None).as_deref(), Some("/v/t62.7118-24/12345_abc"));
        assert_eq!(
            normalize_direct_path(Some(&no_slash), None).as_deref(),
            Some("/v/t62.7118-24/12345_abc")
        );
        assert_eq!(
            normalize_direct_path(Some(&empty), Some(&full_url)).as_deref(),
            Some("/v/t62.7118-24/98765_def?ccb=11-4&oh=xyz")
        );
        assert_eq!(
            normalize_direct_path(None, Some(&full_url)).as_deref(),
            Some("/v/t62.7118-24/98765_def?ccb=11-4&oh=xyz")
        );
        assert_eq!(normalize_direct_path(Some(&empty), Some(&bare_host)), None);
        assert_eq!(normalize_direct_path(None, None), None);
    }

    #[test]
    fn full_history_sync_config_and_message_retention_keep_entire_history() {
        let cfg = full_history_sync_config();
        assert_eq!(cfg.full_sync_days_limit, Some(3650));
        assert_eq!(cfg.on_demand_ready, Some(true));
        assert_eq!(cfg.complete_on_demand_ready, Some(true));
        assert_eq!(cfg.support_group_history, Some(true));

        let ov = DevicePropsOverride::new()
            .with_require_full_sync(true)
            .with_history_sync_config(cfg);
        assert_eq!(ov.require_full_sync, Some(true));
        assert!(ov.history_sync_config.is_some());

        // Ensure >80 messages delivered in a HistorySync batch are all retained in chronological order.
        let mut msgs: Vec<LiveMessageData> = (0..150_i64)
            .rev()
            .map(|i| LiveMessageData {
                wa_id: format!("WID_{i}"),
                sender: "Alice".to_owned(),
                sender_jid: None,
                sender_alt_jid: None,
                outgoing: i % 2 == 0,
                timestamp_secs: 1_700_000_000 + i * 60,
                time_label: "12:00".to_owned(),
                body: format!("msg {i}"),
                status: DeliveryStatus::Delivered,
                media_caption: None,
                media_path: None,
                media_spec: None,
                attachment: None,
                voice_note: None,
                reply_to: None,
                location: None,
                contact_card: None,
                poll: None,
                delivered_by: Vec::new(),
                read_by: Vec::new(),
                played_by: Vec::new(),
                delivered_at: HashMap::new(),
                read_at: HashMap::new(),
                played_at: HashMap::new(),
                reactions: Vec::new(),
            })
            .collect();
        finalize_history_sync_messages(&mut msgs);
        assert_eq!(msgs.len(), 150);
        assert_eq!(msgs.first().map(|m| m.wa_id.as_str()), Some("WID_0"));
        assert_eq!(msgs.last().map(|m| m.wa_id.as_str()), Some("WID_149"));
    }

    #[test]
    fn cached_media_validator_rejects_unsupported_image_formats_to_avoid_decode_loops() {
        let jpg = sample_encoded_image(image::ImageFormat::Jpeg);
        let png = sample_encoded_image(image::ImageFormat::Png);
        assert!(is_valid_cached_media_bytes(MediaKind::Image, &jpg));
        assert!(is_valid_cached_media_bytes(MediaKind::Image, &png));
        assert!(!is_valid_cached_media_bytes(MediaKind::Image, b"GIF89a\x01\x00\x01\x00"));
        assert!(!is_valid_cached_media_bytes(MediaKind::Image, b""));
        assert!(!is_valid_cached_media_bytes(MediaKind::Image, b"not-an-image"));
        assert!(is_valid_cached_media_bytes(MediaKind::Video, b"ftypmp42"));
        assert!(!is_valid_cached_media_bytes(MediaKind::Video, b""));
    }

    #[test]
    fn sanitize_download_filename_blocks_path_traversal_and_absolute_paths() {
        assert_eq!(sanitize_download_filename("report.pdf", "pdf"), "report.pdf");
        assert_eq!(
            sanitize_download_filename("../../.config/autostart/evil.desktop", "bin"),
            "evil.desktop"
        );
        assert_eq!(sanitize_download_filename("/etc/passwd", "bin"), "passwd");
        assert_eq!(
            sanitize_download_filename("..\\..\\Windows\\win.ini", "bin"),
            "win.ini"
        );
        assert_eq!(sanitize_download_filename("....", "pdf"), "media_download.pdf");
        assert_eq!(sanitize_download_filename("", "mp4"), "media_download.mp4");
    }
}
