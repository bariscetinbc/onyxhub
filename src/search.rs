use std::collections::HashMap;

use chrono::{Local, TimeZone, Timelike};
use serde::Serialize;

use crate::model::{Chat, MediaKind, Message};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchFilterKind {
    #[default]
    All,
    Media,
    Files,
    Links,
    Voice,
    Polls,
    Starred,
}

impl SearchFilterKind {
    pub fn all() -> &'static [Self] {
        &[
            Self::All,
            Self::Media,
            Self::Files,
            Self::Links,
            Self::Voice,
            Self::Polls,
            Self::Starred,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Media => "Media",
            Self::Files => "Files",
            Self::Links => "Links",
            Self::Voice => "Voice",
            Self::Polls => "Polls",
            Self::Starred => "Starred",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedSearchQuery {
    pub terms: Vec<String>,
    pub from_filter: Option<String>,
    pub has_photo: bool,
    pub has_video: bool,
    pub has_media: bool,
    pub has_file: bool,
    pub has_link: bool,
    pub has_voice: bool,
    pub has_poll: bool,
    pub has_location: bool,
    pub is_starred: bool,
}

/// Parses a search bar string with optional operators (`from:`, `has:`, `is:starred`)
/// into structured filters plus lowercased plain-text terms.
pub fn parse_query(raw: &str) -> ParsedSearchQuery {
    let mut parsed = ParsedSearchQuery::default();
    for tok in raw.split_whitespace() {
        let lower = tok.to_lowercase();
        if let Some(who) = lower.strip_prefix("from:") {
            let trimmed = who.trim_matches('"').trim();
            if !trimmed.is_empty() {
                parsed.from_filter = Some(trimmed.to_owned());
            }
            continue;
        }
        match lower.as_str() {
            "has:photo" | "has:image" | "has:pic" | "has:sticker" => {
                parsed.has_photo = true;
            }
            "has:video" => {
                parsed.has_video = true;
            }
            "has:media" => {
                parsed.has_media = true;
            }
            "has:file" | "has:doc" | "has:document" => {
                parsed.has_file = true;
            }
            "has:link" | "has:url" => {
                parsed.has_link = true;
            }
            "has:voice" | "has:audio" => {
                parsed.has_voice = true;
            }
            "has:poll" => {
                parsed.has_poll = true;
            }
            "has:location" | "has:map" => {
                parsed.has_location = true;
            }
            "is:starred" | "starred:true" | "has:star" => {
                parsed.is_starred = true;
            }
            _ => parsed.terms.push(lower),
        }
    }
    parsed
}

/// Returns `true` if a chat matches a lowercased search query across display name,
/// original name, local nickname override, phone number, chat notes, or last message preview.
pub fn chat_matches_query(chat: &Chat, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    chat.display_name().to_lowercase().contains(query_lower)
        || chat.name.to_lowercase().contains(query_lower)
        || chat
            .nickname
            .as_deref()
            .is_some_and(|n| n.to_lowercase().contains(query_lower))
        || chat.phone.to_lowercase().contains(query_lower)
        || chat.notes.to_lowercase().contains(query_lower)
        || chat.last_preview().to_lowercase().contains(query_lower)
}

/// Computes a cross-account contact deduplication key for Unified Chat merging.
/// Returns `None` if the chat has no reliable cross-account identifier and should never merge.
pub fn normalized_contact_key(chat: &Chat) -> Option<String> {
    if chat.is_group {
        if let Some(jid) = chat
            .wa_jid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("grp_jid:{}", jid.to_lowercase()));
        }
        return None;
    }

    let mut digits: String = chat.phone.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 7 {
        for jid in [chat.wa_jid.as_deref(), chat.alt_jid.as_deref()]
            .into_iter()
            .flatten()
        {
            let lower = jid.trim().to_ascii_lowercase();
            if lower.ends_with("@s.whatsapp.net") {
                let user = lower.split('@').next().unwrap_or("");
                let jid_digits: String = user.chars().filter(|c| c.is_ascii_digit()).collect();
                if jid_digits.len() >= 7 {
                    digits = jid_digits;
                    break;
                }
            }
        }
    }
    if digits.len() >= 7 {
        let start = digits.len().saturating_sub(10);
        return Some(format!("pn:{}", &digits[start..]));
    }

    let name = chat.display_name().trim().to_lowercase();
    if name.is_empty() {
        None
    } else {
        Some(format!("dm:{name}"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnifiedChatRow {
    pub acc_idx: usize,
    pub chat_idx: usize,
    pub pinned: bool,
    pub last_ts: i64,
    pub merged_count: usize,
    pub total_unread: usize,
    /// All `(account_id, chat_id)` pairs merged into this row (representative first or sorted by recency).
    pub merged_targets: Vec<(u64, u64)>,
}

/// Deduplicates `(acc_idx, chat_idx, pinned, last_ts)` Unified Chat rows across distinct accounts
/// by `normalized_contact_key`, aggregating unread badges, preserving pinned status, selecting
/// the freshest representative chat, and keeping every merged `(account_id, chat_id)` reachable.
pub fn merge_unified_chat_rows(
    accounts: &[crate::model::Account],
    rows: Vec<(usize, usize, bool, i64)>,
) -> Vec<UnifiedChatRow> {
    struct Bucket {
        row: UnifiedChatRow,
        seen_accounts: Vec<usize>,
        rep_unread: usize,
    }

    let mut buckets: Vec<Bucket> = Vec::with_capacity(rows.len());
    let mut index_by_key: HashMap<String, Vec<usize>> = HashMap::new();

    for (acc_idx, chat_idx, pinned, last_ts) in rows {
        let Some(acc) = accounts.get(acc_idx) else {
            continue;
        };
        let Some(chat) = acc.chats.get(chat_idx) else {
            continue;
        };
        let target = (acc.id, chat.id);
        let key_opt = normalized_contact_key(chat);

        let matched_pos = key_opt.as_ref().and_then(|key| {
            index_by_key.get(key).and_then(|positions| {
                positions
                    .iter()
                    .copied()
                    .find(|&pos| !buckets[pos].seen_accounts.contains(&acc_idx))
            })
        });

        if let Some(pos) = matched_pos {
            let b = &mut buckets[pos];
            b.seen_accounts.push(acc_idx);
            b.row.merged_count += 1;
            b.row.total_unread += chat.unread_count;
            b.row.pinned |= pinned;
            b.row.merged_targets.push(target);
            let better = (last_ts, chat.unread_count > 0) > (b.row.last_ts, b.rep_unread > 0);
            if better {
                b.row.acc_idx = acc_idx;
                b.row.chat_idx = chat_idx;
                b.row.last_ts = last_ts;
                b.rep_unread = chat.unread_count;
            }
        } else {
            let pos = buckets.len();
            if let Some(key) = key_opt {
                index_by_key.entry(key).or_default().push(pos);
            }
            buckets.push(Bucket {
                row: UnifiedChatRow {
                    acc_idx,
                    chat_idx,
                    pinned,
                    last_ts,
                    merged_count: 1,
                    total_unread: chat.unread_count,
                    merged_targets: vec![target],
                },
                seen_accounts: vec![acc_idx],
                rep_unread: chat.unread_count,
            });
        }
    }

    let mut out: Vec<UnifiedChatRow> = buckets.into_iter().map(|b| b.row).collect();
    out.sort_by_key(|r| (std::cmp::Reverse(r.pinned), std::cmp::Reverse(r.last_ts)));
    out
}

/// Returns `true` if any text terms, operators, or non-`All` filter chips are active.
pub fn is_active(parsed: &ParsedSearchQuery, kind: SearchFilterKind) -> bool {
    kind != SearchFilterKind::All
        || !parsed.terms.is_empty()
        || parsed.from_filter.is_some()
        || parsed.has_photo
        || parsed.has_video
        || parsed.has_media
        || parsed.has_file
        || parsed.has_link
        || parsed.has_voice
        || parsed.has_poll
        || parsed.has_location
        || parsed.is_starred
}

fn msg_is_photo(m: &Message) -> bool {
    m.voice_note.is_none()
        && m.attachment.is_none()
        && (m
            .media_spec
            .as_ref()
            .is_some_and(|s| matches!(s.kind, MediaKind::Image | MediaKind::Sticker))
            || (m.media_path.is_some()
                && !m
                    .media_caption
                    .as_deref()
                    .is_some_and(|c| c.starts_with("Video"))))
}

fn msg_is_video(m: &Message) -> bool {
    m.media_spec
        .as_ref()
        .is_some_and(|s| matches!(s.kind, MediaKind::Video))
        || m.media_caption
            .as_deref()
            .is_some_and(|c| c.starts_with("Video"))
}

fn msg_has_link(m: &Message) -> bool {
    m.body.contains("https://") || m.body.contains("http://")
}

/// Returns `true` if `msg` satisfies all parsed search operators, filter chips, and search terms.
pub fn message_matches(msg: &Message, parsed: &ParsedSearchQuery, kind: SearchFilterKind) -> bool {
    let matches_kind = match kind {
        SearchFilterKind::All => true,
        SearchFilterKind::Media => msg_is_photo(msg) || msg_is_video(msg),
        SearchFilterKind::Files => msg.attachment.is_some(),
        SearchFilterKind::Links => msg_has_link(msg),
        SearchFilterKind::Voice => msg.voice_note.is_some(),
        SearchFilterKind::Polls => msg.poll.is_some(),
        SearchFilterKind::Starred => msg.starred,
    };
    if !matches_kind {
        return false;
    }

    if parsed.has_photo && !msg_is_photo(msg) {
        return false;
    }
    if parsed.has_video && !msg_is_video(msg) {
        return false;
    }
    if parsed.has_media && !(msg_is_photo(msg) || msg_is_video(msg)) {
        return false;
    }
    if parsed.has_file && msg.attachment.is_none() {
        return false;
    }
    if parsed.has_link && !msg_has_link(msg) {
        return false;
    }
    if parsed.has_voice && msg.voice_note.is_none() {
        return false;
    }
    if parsed.has_poll && msg.poll.is_none() {
        return false;
    }
    if parsed.has_location && msg.location.is_none() {
        return false;
    }
    if parsed.is_starred && !msg.starred {
        return false;
    }

    if let Some(ref who) = parsed.from_filter {
        let sender_match = msg.sender.to_lowercase().contains(who)
            || (msg.outgoing && (who == "me" || who == "you"));
        if !sender_match {
            return false;
        }
    }

    if parsed.terms.is_empty() {
        return true;
    }

    // Build lazily lowercased searchable haystack fields without extra work if body hits early.
    let body_l = msg.body.to_lowercase();
    let sender_l = msg.sender.to_lowercase();
    let caption_l = msg
        .media_caption
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_default();
    let file_l = msg
        .attachment
        .as_ref()
        .map(|a| a.filename.to_lowercase())
        .unwrap_or_default();
    let transcript_l = msg
        .voice_transcript
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_default();
    let translated_l = msg
        .translated_body
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_default();
    let poll_l = msg
        .poll
        .as_ref()
        .map(|p| {
            let mut s = p.question.to_lowercase();
            for opt in &p.options {
                s.push(' ');
                s.push_str(&opt.to_lowercase());
            }
            s
        })
        .unwrap_or_default();
    let loc_l = msg
        .location
        .as_ref()
        .map(|l| {
            format!(
                "{} {}",
                l.name.as_deref().unwrap_or(""),
                l.address.as_deref().unwrap_or("")
            )
            .to_lowercase()
        })
        .unwrap_or_default();

    parsed.terms.iter().all(|term| {
        body_l.contains(term)
            || sender_l.contains(term)
            || caption_l.contains(term)
            || file_l.contains(term)
            || transcript_l.contains(term)
            || translated_l.contains(term)
            || poll_l.contains(term)
            || loc_l.contains(term)
    })
}

/// Extracts a trailing `@mention` query from a composer draft (ignoring emails like `a@b`).
pub fn extract_at_mention(draft: &str) -> Option<(usize, &str)> {
    let at_idx = draft.rfind('@')?;
    if at_idx > 0 {
        let prev = draft[..at_idx].chars().next_back()?;
        if !prev.is_whitespace() && !matches!(prev, '(' | '[' | '{' | '"' | '\'') {
            return None;
        }
    }
    let after = &draft[at_idx + 1..];
    if after.chars().any(char::is_whitespace) {
        return None;
    }
    Some((at_idx, after))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextSegment {
    Text(String),
    Code { lang: String, code: String },
}

/// Splits a message into normal text segments and fenced ```` ```...``` ```` code blocks.
pub fn split_code_blocks(text: &str) -> Vec<TextSegment> {
    if !text.contains("```") {
        return vec![TextSegment::Text(text.to_owned())];
    }
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open_idx) = rest.find("```") {
        let before = &rest[..open_idx];
        let after_open = &rest[open_idx + 3..];
        if let Some(close_rel) = after_open.find("```") {
            let trimmed_before = before.trim_end_matches('\n');
            if !trimmed_before.is_empty() {
                out.push(TextSegment::Text(trimmed_before.to_owned()));
            }
            let block_raw = &after_open[..close_rel];
            let (lang, code) = if let Some(nl) = block_raw.find('\n') {
                (
                    block_raw[..nl].trim().to_owned(),
                    block_raw[nl + 1..].trim_end_matches('\n').to_owned(),
                )
            } else {
                (String::new(), block_raw.trim().to_owned())
            };
            out.push(TextSegment::Code { lang, code });
            rest = after_open[close_rel + 3..].trim_start_matches('\n');
        } else {
            break;
        }
    }
    if !rest.is_empty() || out.is_empty() {
        out.push(TextSegment::Text(rest.to_owned()));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineEntityKind {
    Url,
    Email,
    Phone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineEntity {
    pub kind: InlineEntityKind,
    pub display: String,
    pub action_url: String,
}

fn clean_trailing_punct(tok: &str) -> &str {
    tok.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '>'])
}

fn find_first_email(s: &str) -> Option<(usize, usize, String)> {
    let mut search_from = 0usize;
    while let Some(rel_at) = s[search_from..].find('@') {
        let at_idx = search_from + rel_at;
        let local_start = s[..at_idx]
            .char_indices()
            .rfind(|&(_, c)| {
                !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'))
            })
            .map_or(0, |(i, c)| i + c.len_utf8());
        let dom_end_rel = s[at_idx + 1..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-')))
            .unwrap_or(s.len() - at_idx - 1);
        let raw_end = at_idx + 1 + dom_end_rel;
        let candidate = clean_trailing_punct(&s[local_start..raw_end]);
        if let Some((local, dom)) = candidate.split_once('@') {
            if !local.is_empty() && dom.contains('.') && dom.len() >= 4 && !dom.ends_with('.') {
                let end = local_start + candidate.len();
                return Some((local_start, end, candidate.to_owned()));
            }
        }
        search_from = at_idx + 1;
    }
    None
}

fn find_first_phone(s: &str) -> Option<(usize, usize, String, String)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            let valid_prefix = i == 0
                || s[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| !c.is_ascii_alphanumeric());
            if valid_prefix {
                let mut end = i + 1;
                let mut digit_count = 0usize;
                let mut digits = String::new();
                while end < bytes.len() {
                    let b = bytes[end];
                    if b.is_ascii_digit() {
                        digit_count += 1;
                        digits.push(b as char);
                        end += 1;
                    } else if matches!(b, b' ' | b'-' | b'(' | b')') {
                        // Look ahead to make sure separator is followed by a digit eventually.
                        if end + 1 < bytes.len()
                            && (bytes[end + 1].is_ascii_digit()
                                || matches!(bytes[end + 1], b' ' | b'-' | b'('))
                        {
                            end += 1;
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                while end > i + 1 && !bytes[end - 1].is_ascii_digit() {
                    end -= 1;
                }
                if (8..=15).contains(&digit_count) {
                    let next_ok = end >= bytes.len()
                        || !s[end..]
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphanumeric());
                    if next_ok {
                        let disp = s[i..end].to_owned();
                        return Some((i, end, disp, format!("phone:+{digits}")));
                    }
                }
            }
        }
        i += s[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Finds the earliest URL, email address, or `+...` international phone number in `line`.
pub fn find_next_entity(line: &str) -> Option<(usize, usize, InlineEntity)> {
    let url_hit = {
        let mut cursor = 0usize;
        let mut found = None;
        while cursor < line.len() {
            let slice = &line[cursor..];
            let next_https = slice.find("https://").map(|o| cursor + o);
            let next_http = slice.find("http://").map(|o| cursor + o);
            let Some(start) = (match (next_https, next_http) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            }) else {
                break;
            };
            let after = &line[start..];
            let end_rel = after.find(char::is_whitespace).unwrap_or(after.len());
            let raw = &after[..end_rel];
            let cleaned = clean_trailing_punct(raw);
            if cleaned.len() > 10 {
                found = Some((
                    start,
                    start + cleaned.len(),
                    InlineEntity {
                        kind: InlineEntityKind::Url,
                        display: cleaned.to_owned(),
                        action_url: cleaned.to_owned(),
                    },
                ));
                break;
            }
            cursor = start + end_rel.max(1);
        }
        found
    };

    let email_hit = find_first_email(line).map(|(start, end, email)| {
        (
            start,
            end,
            InlineEntity {
                kind: InlineEntityKind::Email,
                action_url: format!("mailto:{email}"),
                display: email,
            },
        )
    });

    let phone_hit = find_first_phone(line).map(|(start, end, disp, action)| {
        (
            start,
            end,
            InlineEntity {
                kind: InlineEntityKind::Phone,
                display: disp,
                action_url: action,
            },
        )
    });

    [url_hit, email_hit, phone_hit]
        .into_iter()
        .flatten()
        .min_by_key(|(start, _, _)| *start)
}

/// Counts `(words, chars)` for composer character/word counters.
pub fn count_words_and_chars(text: &str) -> (usize, usize) {
    (text.split_whitespace().count(), text.chars().count())
}

fn msg_plain_content(m: &Message) -> String {
    if let Some(p) = &m.poll {
        if p.options.is_empty() {
            format!("[Poll: {}]", p.question)
        } else {
            format!("[Poll: {}] ({})", p.question, p.options.join(" / "))
        }
    } else if !m.body.trim().is_empty() {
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
    } else if let Some(loc) = &m.location {
        format!(
            "[Location: {} ({:.5}, {:.5})]",
            loc.name.as_deref().unwrap_or("Pinned Place"),
            loc.lat,
            loc.lon
        )
    } else {
        "[Media]".to_owned()
    }
}

fn format_msg_time(m: &Message) -> String {
    if m.timestamp_secs > 0 {
        Local
            .timestamp_opt(m.timestamp_secs, 0)
            .single()
            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| m.timestamp.clone())
    } else {
        m.timestamp.clone()
    }
}

/// Formats a conversation into a clean Markdown document.
pub fn format_chat_markdown(chat: &Chat) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# OnyxHub Chat Export — {}\n\n",
        chat.display_name()
    ));
    if !chat.phone.is_empty() {
        out.push_str(&format!("- **Contact / Target:** `{}`\n", chat.phone));
    }
    out.push_str(&format!(
        "- **Messages:** {}\n\n---\n\n",
        chat.messages.len()
    ));
    for m in &chat.messages {
        let sender = if m.outgoing { "You" } else { m.sender.as_str() };
        let ts = format_msg_time(m);
        let star = if m.starred { " ★" } else { "" };
        out.push_str(&format!("**{sender}** · `{ts}`{star}\n\n"));
        out.push_str(&msg_plain_content(m));
        if !m.reactions.is_empty() {
            out.push_str(&format!("\n> Reactions: {}", m.reactions.join(" ")));
        }
        out.push_str("\n\n");
    }
    out
}

#[derive(Serialize)]
struct JsonChatExport<'a> {
    app: &'static str,
    chat_name: &'a str,
    original_name: &'a str,
    phone: &'a str,
    is_group: bool,
    message_count: usize,
    messages: &'a [Message],
}

/// Serializes a conversation into pretty-printed JSON.
pub fn format_chat_json(chat: &Chat) -> Result<String, serde_json::Error> {
    let payload = JsonChatExport {
        app: "OnyxHub",
        chat_name: chat.display_name(),
        original_name: &chat.name,
        phone: &chat.phone,
        is_group: chat.is_group,
        message_count: chat.messages.len(),
        messages: &chat.messages,
    };
    serde_json::to_string_pretty(&payload)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatAnalytics {
    pub total: usize,
    pub sent: usize,
    pub received: usize,
    pub media: usize,
    pub voice: usize,
    pub files: usize,
    pub links: usize,
    pub peak_hour: Option<u32>,
    pub top_emojis: Vec<(String, usize)>,
}

/// Computes message breakdown, peak activity hour, and top emojis for a conversation.
pub fn compute_chat_analytics(chat: &Chat) -> ChatAnalytics {
    let mut a = ChatAnalytics {
        total: chat.messages.len(),
        ..Default::default()
    };
    let mut hours = [0usize; 24];
    let mut any_hour = false;
    let mut emoji_counts: HashMap<String, usize> = HashMap::new();

    for m in &chat.messages {
        if m.outgoing {
            a.sent += 1;
        } else {
            a.received += 1;
        }
        if msg_is_photo(m) || msg_is_video(m) {
            a.media += 1;
        }
        if m.voice_note.is_some() {
            a.voice += 1;
        }
        if m.attachment.is_some() {
            a.files += 1;
        }
        if msg_has_link(m) {
            a.links += 1;
        }
        if m.timestamp_secs > 0 {
            if let Some(dt) = Local.timestamp_opt(m.timestamp_secs, 0).single() {
                hours[dt.hour() as usize] += 1;
                any_hour = true;
            }
        }
        if crate::emoji::contains_emoji(&m.body) {
            for seg in crate::emoji::split_emoji_segments(&m.body) {
                if let crate::emoji::Segment::Emoji(cluster) = seg {
                    *emoji_counts.entry(cluster.to_owned()).or_insert(0) += 1;
                }
            }
        }
        for r in &m.reactions {
            if !r.trim().is_empty() {
                *emoji_counts.entry(r.clone()).or_insert(0) += 1;
            }
        }
    }

    if any_hour {
        a.peak_hour = hours
            .iter()
            .enumerate()
            .max_by_key(|&(_, count)| count)
            .filter(|&(_, &count)| count > 0)
            .map(|(h, _)| h as u32);
    }

    let mut sorted: Vec<(String, usize)> = emoji_counts.into_iter().collect();
    sorted.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
    sorted.truncate(5);
    a.top_emojis = sorted;
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DeliveryStatus, DocAttachment, SharedLocation, SharedPoll, VoiceNote};

    fn base_msg(id: u64, sender: &str, outgoing: bool, body: &str) -> Message {
        Message {
            id,
            wa_id: None,
            sender: sender.to_owned(),
            sender_jid: None,
            outgoing,
            timestamp_secs: 1_700_000_000,
            timestamp: "12:00".to_owned(),
            date_header: None,
            body: body.to_owned(),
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
            voice_transcript: None,
            translated_body: None,
        }
    }

    fn base_chat(messages: Vec<Message>) -> Chat {
        Chat {
            id: 1,
            wa_jid: None,
            alt_jid: None,
            name: "Alice".to_owned(),
            nickname: None,
            initials: "A".to_owned(),
            phone: "+15551234567".to_owned(),
            subtitle: "Online".to_owned(),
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
            avatar_seed: 0,
            last_timestamp_secs: 0,
            last_time: "12:00".to_owned(),
            messages,
            draft: String::new(),
        }
    }

    #[test]
    fn parses_search_operators_and_terms() {
        let q = parse_query("from:Alice has:link is:starred quarterly report");
        assert_eq!(q.from_filter.as_deref(), Some("alice"));
        assert!(q.has_link);
        assert!(q.is_starred);
        assert_eq!(q.terms, vec!["quarterly", "report"]);
    }

    #[test]
    fn matches_operators_and_transcripts_and_files() {
        let mut m1 = base_msg(1, "Alice", false, "Check https://onyxhub.app");
        m1.starred = true;
        let q = parse_query("from:alice has:link is:starred onyxhub");
        assert!(message_matches(&m1, &q, SearchFilterKind::All));
        assert!(message_matches(&m1, &q, SearchFilterKind::Links));
        assert!(!message_matches(&m1, &q, SearchFilterKind::Files));

        let mut m2 = base_msg(2, "You", true, "");
        m2.voice_note = Some(VoiceNote {
            duration_secs: 9,
            bars: vec![4, 8, 5],
        });
        m2.voice_transcript = Some("Meet at Ankara office".to_owned());
        let q2 = parse_query("from:me has:voice ankara");
        assert!(message_matches(&m2, &q2, SearchFilterKind::Voice));

        let mut m3 = base_msg(3, "Bob", false, "");
        m3.attachment = Some(DocAttachment {
            filename: "budget_q4.pdf".to_owned(),
            meta: "PDF".to_owned(),
            size_bytes: 1024,
        });
        let q3 = parse_query("has:file budget_q4");
        assert!(message_matches(&m3, &q3, SearchFilterKind::Files));
    }

    #[test]
    fn extracts_at_mentions_without_triggering_on_emails() {
        assert_eq!(extract_at_mention("hello @ali"), Some((6, "ali")));
        assert_eq!(extract_at_mention("@"), Some((0, "")));
        assert_eq!(extract_at_mention("test@example.com"), None);
        assert_eq!(extract_at_mention("@alice hey"), None);
    }

    #[test]
    fn splits_fenced_code_blocks_cleanly() {
        let input = "Look:\n```rust\nfn main() {}\n```\nNice!";
        let segs = split_code_blocks(input);
        assert_eq!(
            segs,
            vec![
                TextSegment::Text("Look:".to_owned()),
                TextSegment::Code {
                    lang: "rust".to_owned(),
                    code: "fn main() {}".to_owned(),
                },
                TextSegment::Text("Nice!".to_owned()),
            ]
        );
    }

    #[test]
    fn detects_urls_emails_and_international_phones() {
        let e1 = find_next_entity("mail me at support@onyxhub.app please").unwrap();
        assert_eq!(e1.2.kind, InlineEntityKind::Email);
        assert_eq!(e1.2.action_url, "mailto:support@onyxhub.app");

        let e2 = find_next_entity("call +90 532 123 4567 today").unwrap();
        assert_eq!(e2.2.kind, InlineEntityKind::Phone);
        assert_eq!(e2.2.action_url, "phone:+905321234567");

        let e3 = find_next_entity("see https://github.com/bariscetinbc/onyxhub.").unwrap();
        assert_eq!(e3.2.kind, InlineEntityKind::Url);
        assert_eq!(e3.2.display, "https://github.com/bariscetinbc/onyxhub");

        assert!(find_next_entity("yazı@example.com").is_none());
        let e4 = find_next_entity("Merhaba barış@test.com veya destek@onyxhub.app 🔥").unwrap();
        assert_eq!(e4.2.kind, InlineEntityKind::Email);
        assert_eq!(e4.2.action_url, "mailto:destek@onyxhub.app");
        let e5 = find_next_entity("yazıdestek@onyxhub.app").unwrap();
        assert_eq!(e5.2.display, "destek@onyxhub.app");
    }

    #[test]
    fn counts_words_and_chars_and_display_nickname() {
        assert_eq!(count_words_and_chars("hello world   from onyx"), (4, 23));
        let mut c = base_chat(Vec::new());
        assert_eq!(c.display_name(), "Alice");
        c.nickname = Some("Alice (Design)".to_owned());
        assert_eq!(c.display_name(), "Alice (Design)");
    }

    #[test]
    fn computes_analytics_and_exports_markdown_and_json() {
        let mut m1 = base_msg(1, "Alice", false, "Hi 🔥 https://onyxhub.app");
        m1.reactions = vec!["❤️".to_owned(), "🔥".to_owned()];
        let mut m2 = base_msg(2, "You", true, "Lunch vote");
        m2.poll = Some(SharedPoll {
            question: "Where?".to_owned(),
            options: vec!["Cafe".to_owned(), "Pizza".to_owned()],
            selectable_count: 1,
            secret: Vec::new(),
            creator_jid: None,
            votes: HashMap::new(),
            my_votes: Vec::new(),
        });
        let mut m3 = base_msg(3, "Alice", false, "");
        m3.location = Some(SharedLocation {
            lat: 41.0,
            lon: 29.0,
            name: Some("Istanbul".to_owned()),
            address: None,
        });
        let chat = base_chat(vec![m1, m2, m3]);
        let a = compute_chat_analytics(&chat);
        assert_eq!(a.total, 3);
        assert_eq!(a.sent, 1);
        assert_eq!(a.received, 2);
        assert_eq!(a.links, 1);
        assert_eq!(a.top_emojis[0], ("🔥".to_owned(), 2));

        let md = format_chat_markdown(&chat);
        assert!(md.contains("# OnyxHub Chat Export — Alice"));
        assert!(md.contains("[Poll: Where?]"));
        assert!(md.contains("[Location: Istanbul"));

        let js = format_chat_json(&chat).unwrap();
        assert!(js.contains("\"app\": \"OnyxHub\""));
        assert!(js.contains("\"message_count\": 3"));
    }

    #[test]
    fn unified_chat_setting_defaults_true_and_deserializes_legacy() {
        assert!(crate::model::AppSettings::default().unified_chat);
        let parsed: crate::model::AppSettings = serde_json::from_str("{}").unwrap();
        assert!(parsed.unified_chat);
        assert!(!parsed.biometric_unlock_enabled);
        assert!(!parsed.away_reply_enabled);
        assert!(parsed.away_reply_only_quiet_hours);
        assert!(parsed.merge_unified_contacts);
        let disabled: crate::model::AppSettings =
            serde_json::from_str(r#"{"unified_chat": false}"#).unwrap();
        assert!(!disabled.unified_chat);
    }

    #[test]
    fn chat_search_matches_nicknames_notes_and_merges_unified_contacts() {
        use crate::model::{Account, AccountProvider, NotificationTone};

        let mut c1 = base_chat(Vec::new());
        c1.id = 10;
        c1.phone = "+90 555 111 2233".to_owned();
        c1.nickname = Some("Plumber".to_owned());
        c1.notes = "Fixed kitchen sink".to_owned();
        c1.unread_count = 1;
        c1.pinned = true;
        assert!(chat_matches_query(&c1, "plumber"));
        assert!(chat_matches_query(&c1, "kitchen"));
        assert!(!chat_matches_query(&c1, "nonexistent"));

        // Account 2 has a fresher unpinned chat for the same phone number via @s.whatsapp.net alt_jid,
        // plus an unnamed/LID-only chat and another group sharing display name.
        let mut c2 = c1.clone();
        c2.id = 20;
        c2.phone = String::new();
        c2.wa_jid = Some("12345678901234@lid".to_owned());
        c2.alt_jid = Some("905551112233@s.whatsapp.net".to_owned());
        c2.unread_count = 4;
        c2.pinned = false;

        let mut c3 = base_chat(Vec::new());
        c3.id = 30;
        c3.name = "Bob".to_owned();
        c3.phone = "+1 555 999 0000".to_owned();
        c3.unread_count = 2;

        // Same-account phone duplicate must not merge with c2.
        let mut c4 = c2.clone();
        c4.id = 40;
        c4.unread_count = 1;

        // Distinct groups with identical name must not merge.
        let mut g1 = base_chat(Vec::new());
        g1.id = 50;
        g1.name = "Family".to_owned();
        g1.is_group = true;
        g1.wa_jid = Some("111@g.us".to_owned());
        let mut g2 = g1.clone();
        g2.id = 51;
        g2.wa_jid = Some("222@g.us".to_owned());

        let mk_acc = |id: u64, chats: Vec<Chat>| Account {
            id,
            provider: AccountProvider::WhatsApp,
            name: format!("Acc{id}"),
            initials: "A".to_owned(),
            phone: String::new(),
            teams_url: String::new(),
            teams_auto_launch: false,
            color_rgb: [0, 168, 132],
            enabled: true,
            muted: false,
            notify_sound: NotificationTone::Default,
            live_synced: true,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            saved_stickers: Vec::new(),
            status_updates: Vec::new(),
            chats,
            active_chat_id: None,
        };
        let accounts = vec![mk_acc(1, vec![c1, g1]), mk_acc(2, vec![c2, c3, c4, g2])];
        let merged = merge_unified_chat_rows(
            &accounts,
            vec![
                (0, 0, true, 100),
                (1, 0, false, 500),
                (1, 1, false, 200),
                (1, 2, false, 150),
                (0, 1, false, 90),
                (1, 3, false, 80),
            ],
        );
        assert_eq!(merged.len(), 5);
        // Merged Alice keeps pinned=true, picks fresher (1, 0) ts=500, sums 1+4=5 unreads, holds both targets.
        assert_eq!(merged[0].acc_idx, 1);
        assert_eq!(merged[0].chat_idx, 0);
        assert!(merged[0].pinned);
        assert_eq!(merged[0].last_ts, 500);
        assert_eq!(merged[0].merged_count, 2);
        assert_eq!(merged[0].total_unread, 5);
        assert_eq!(merged[0].merged_targets, vec![(1, 10), (2, 20)]);
        // Groups stay separate.
        assert!(merged.iter().any(|r| r.acc_idx == 0 && r.chat_idx == 1));
        assert!(merged.iter().any(|r| r.acc_idx == 1 && r.chat_idx == 3));
    }
}
