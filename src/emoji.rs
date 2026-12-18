use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use egui::{
    Color32, ColorImage, Context, FontId, Galley, Painter, Pos2, Rect, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use ttf_parser::gsub::SubstitutionSubtable;
use ttf_parser::{Face, GlyphId, RasterImageFormat};

/// Transparent square placeholder placed in `LayoutJob` where each inline emoji sits,
/// then painted over with the crisp full-color emoji texture from the system emoji font.
pub const EMOJI_PLACEHOLDER: char = '\u{2003}';

type EmojiTextureMap = HashMap<String, (u64, Option<TextureHandle>)>;

static FONT_BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static TEXTURE_CACHE: OnceLock<Mutex<EmojiTextureMap>> = OnceLock::new();
static EMOJI_LRU_TICK: AtomicU64 = AtomicU64::new(0);
static READY_IMAGES: OnceLock<Mutex<HashMap<String, Option<ColorImage>>>> = OnceLock::new();
static INFLIGHT_EMOJIS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static DECODE_TX: OnceLock<mpsc::Sender<(String, Context)>> = OnceLock::new();

/// Clears cached OpenGL emoji texture handles (called when an Android Activity
/// tears down its GL context so the next Activity never reuses stale texture IDs).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn clear_texture_cache() {
    if let Some(m) = TEXTURE_CACHE.get() {
        m.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    if let Some(m) = READY_IMAGES.get() {
        m.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    if let Some(m) = INFLIGHT_EMOJIS.get() {
        m.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

fn load_system_color_emoji_font() -> Option<Vec<u8>> {
    let candidates: &[&str] = &[
        // Linux (Arch, Debian/Ubuntu, Fedora, Nix, Flatpak host)
        "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
        "/usr/share/fonts/NotoColorEmoji.ttf",
        "/run/host/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/run/host/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        // Android
        "/system/fonts/NotoColorEmoji.ttf",
        "/system/fonts/NotoColorEmojiLegacy.ttf",
        "/system/fonts/SamsungColorEmoji.ttf",
        // macOS
        "/System/Library/Fonts/Apple Color Emoji.ttc",
        // Windows (if user has Noto installed)
        "C:\\Windows\\Fonts\\NotoColorEmoji.ttf",
    ];
    for p in candidates {
        if Path::new(p).is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                if Face::parse(&bytes, 0).is_ok() {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn font_bytes() -> Option<&'static [u8]> {
    FONT_BYTES
        .get_or_init(load_system_color_emoji_font)
        .as_deref()
}

/// Resolves a single-codepoint or multi-codepoint emoji sequence (including flags, skin tones,
/// hearts with VS16, keycaps, and ZWJ sequences) to its `GlyphId` using `cmap` + `GSUB` ligatures.
fn resolve_emoji_glyph(face: &Face<'_>, cluster: &str) -> Option<GlyphId> {
    let mut gids: Vec<GlyphId> = Vec::with_capacity(8);
    for ch in cluster.chars() {
        if let Some(gid) = face.glyph_index(ch) {
            gids.push(gid);
        } else if ch != '\u{FE0F}' && ch != '\u{FE0E}' {
            // Try ignoring variation selector if not directly mapped
            return None;
        }
    }
    if gids.is_empty() {
        return None;
    }

    // Apply GSUB Single & Ligature lookups until no further substitution occurs
    if gids.len() > 1 {
        if let Some(gsub) = face.tables().gsub {
            for _pass in 0..8 {
                let mut changed = false;
                for lookup in gsub.lookups {
                    for subtable in lookup.subtables.into_iter::<SubstitutionSubtable<'_>>() {
                        if let SubstitutionSubtable::Ligature(lig_sub) = subtable {
                            let mut i = 0;
                            while i < gids.len() {
                                if let Some(cov_idx) = lig_sub.coverage.get(gids[i]) {
                                    if let Some(lig_set) = lig_sub.ligature_sets.get(cov_idx) {
                                        let mut matched = None;
                                        for lig in lig_set {
                                            let comp_len = lig.components.len() as usize;
                                            if i + 1 + comp_len <= gids.len()
                                                && lig
                                                    .components
                                                    .into_iter()
                                                    .zip(&gids[i + 1..i + 1 + comp_len])
                                                    .all(|(a, &b)| a == b)
                                            {
                                                matched = Some((comp_len, lig.glyph));
                                                break;
                                            }
                                        }
                                        if let Some((comp_len, out_gid)) = matched {
                                            gids.splice(i..=i + comp_len, [out_gid]);
                                            changed = true;
                                            continue;
                                        }
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                    if gids.len() == 1 {
                        break;
                    }
                }
                if !changed || gids.len() == 1 {
                    break;
                }
            }
        }
    }

    if gids.len() == 1 {
        return Some(gids[0]);
    }
    // Fallback: try dropping variation selector `\u{FE0F}` and re-checking single glyph
    let stripped: Vec<char> = cluster
        .chars()
        .filter(|&c| c != '\u{FE0F}' && c != '\u{FE0E}')
        .collect();
    if stripped.len() == 1 {
        return face.glyph_index(stripped[0]);
    }
    // Fallback: first glyph that actually has a raster bitmap
    gids.into_iter()
        .find(|&gid| face.glyph_raster_image(gid, 128).is_some())
}

fn decode_emoji_image(cluster: &str) -> Option<ColorImage> {
    let android_px = if cfg!(target_os = "android") { 64 } else { 96 };
    if let Some(img) = crate::android_bridge::render_emoji_rgba(cluster, android_px) {
        return Some(img);
    }
    let bytes = font_bytes()?;
    let face = Face::parse(bytes, 0).ok()?;
    let gid = resolve_emoji_glyph(&face, cluster)?;
    let raster = face.glyph_raster_image(gid, 128)?;
    if raster.format != RasterImageFormat::PNG {
        return None;
    }
    let dyn_img = image::load_from_memory(raster.data).ok()?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn ensure_emoji_worker() -> &'static mpsc::Sender<(String, Context)> {
    DECODE_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(String, Context)>();
        let _ = std::thread::Builder::new()
            .name("obsidian-emoji-worker".to_owned())
            .spawn(move || {
                while let Ok((cluster, ctx)) = rx.recv() {
                    let img = decode_emoji_image(&cluster);
                    if let Ok(mut ready) = READY_IMAGES
                        .get_or_init(|| Mutex::new(HashMap::new()))
                        .lock()
                    {
                        if ready.len() >= 512 {
                            let drop_keys: Vec<String> = ready.keys().take(64).cloned().collect();
                            for k in drop_keys {
                                ready.remove(&k);
                            }
                        }
                        ready.insert(cluster.clone(), img);
                    }
                    if let Ok(mut inflight) = INFLIGHT_EMOJIS
                        .get_or_init(|| Mutex::new(HashSet::new()))
                        .lock()
                    {
                        inflight.remove(&cluster);
                    }
                    ctx.request_repaint();
                }
            });
        tx
    })
}

pub fn emoji_texture(ctx: &Context, cluster: &str) -> Option<TextureHandle> {
    let cache = TEXTURE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        if let Some(entry) = guard.get_mut(cluster) {
            entry.0 = EMOJI_LRU_TICK.fetch_add(1, Ordering::Relaxed) + 1;
            return entry.1.clone();
        }
    }

    let ready_img = READY_IMAGES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|mut ready| ready.remove(cluster));
    if let Some(img_opt) = ready_img {
        let tex = img_opt
            .map(|img| ctx.load_texture(format!("emoji:{cluster}"), img, TextureOptions::LINEAR));
        let tick = EMOJI_LRU_TICK.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut guard) = cache.lock() {
            if guard.len() >= 768 {
                let mut ranked: Vec<(u64, String)> =
                    guard.iter().map(|(k, (ts, _))| (*ts, k.clone())).collect();
                ranked.sort_unstable_by_key(|(ts, _)| *ts);
                for (_, k) in ranked.into_iter().take(192) {
                    guard.remove(&k);
                }
            }
            guard.insert(cluster.to_owned(), (tick, tex.clone()));
        }
        return tex;
    }

    let should_queue = INFLIGHT_EMOJIS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|mut set| set.insert(cluster.to_owned()))
        .unwrap_or(false);
    if should_queue {
        let _ = ensure_emoji_worker().send((cluster.to_owned(), ctx.clone()));
    }
    None
}

pub fn paint_emoji_cluster(painter: &Painter, ctx: &Context, cluster: &str, rect: Rect) -> bool {
    if let Some(tex) = emoji_texture(ctx, cluster) {
        let ts = tex.size_vec2();
        let scale = (rect.width() / ts.x.max(1.0)).min(rect.height() / ts.y.max(1.0));
        let draw_r = Rect::from_center_size(rect.center(), ts * scale);
        painter.image(
            tex.id(),
            draw_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return true;
    }
    false
}

pub fn is_emoji_base(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x1F000..=0x1FAFF
            | 0x2600..=0x27BF
            | 0x2300..=0x23FF
            | 0x24C2
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x25AA..=0x25AB
            | 0x25B6
            | 0x25C0
            | 0x25FB..=0x25FE
            | 0x2934..=0x2935
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

fn is_skin_tone(c: char) -> bool {
    matches!(c as u32, 0x1F3FB..=0x1F3FF)
}

fn is_tag_char(c: char) -> bool {
    matches!(c as u32, 0xE0020..=0xE007F)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(&'a str),
    Emoji(&'a str),
}

/// Splits text into plain text spans and complete emoji clusters (including VS16,
/// skin tones, regional indicator flag pairs, keycaps, and ZWJ sequences).
pub fn split_emoji_segments(text: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut text_start = 0usize;
    let mut i = 0usize;

    while i < len {
        let (byte_pos, ch) = chars[i];
        let is_keycap_start = (ch.is_ascii_digit() || ch == '#' || ch == '*')
            && ((i + 1 < len && chars[i + 1].1 == '\u{20E3}')
                || (i + 2 < len && chars[i + 1].1 == '\u{FE0F}' && chars[i + 2].1 == '\u{20E3}'));

        if is_emoji_base(ch) || is_keycap_start {
            if byte_pos > text_start {
                out.push(Segment::Text(&text[text_start..byte_pos]));
            }
            let start_byte = byte_pos;
            let mut j = i + 1;

            if is_keycap_start {
                if j < len && chars[j].1 == '\u{FE0F}' {
                    j += 1;
                }
                if j < len && chars[j].1 == '\u{20E3}' {
                    j += 1;
                }
            } else if is_regional_indicator(ch) && j < len && is_regional_indicator(chars[j].1) {
                j += 1;
            } else {
                // Consume VS16, skin tone modifiers, tag sequences, and ZWJ chains
                loop {
                    let prev_j = j;
                    while j < len
                        && (chars[j].1 == '\u{FE0F}'
                            || is_skin_tone(chars[j].1)
                            || is_tag_char(chars[j].1))
                    {
                        j += 1;
                    }
                    if j + 1 < len && chars[j].1 == '\u{200D}' {
                        j += 2; // consume ZWJ + joined emoji base
                        continue;
                    }
                    if j == prev_j {
                        break;
                    }
                }
            }

            let end_byte = if j < len { chars[j].0 } else { text.len() };
            out.push(Segment::Emoji(&text[start_byte..end_byte]));
            text_start = end_byte;
            i = j;
        } else {
            i += 1;
        }
    }

    if text_start < text.len() {
        out.push(Segment::Text(&text[text_start..]));
    }
    out
}

pub fn contains_emoji(text: &str) -> bool {
    if text.is_ascii() {
        return false;
    }
    text.chars().any(|c| is_emoji_base(c) || c == '\u{20E3}')
}

/// Returns `Some(emojis)` when a message consists purely of 1..=3 emojis (and optional whitespace),
/// so chat bubbles can render jumbo full-color emojis just like WhatsApp.
pub fn emoji_only_clusters(text: &str) -> Option<Vec<String>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let segs = split_emoji_segments(trimmed);
    let mut emojis = Vec::new();
    for seg in segs {
        match seg {
            Segment::Emoji(e) => emojis.push(e.to_owned()),
            Segment::Text(t) if t.trim().is_empty() => {}
            Segment::Text(_) => return None,
        }
    }
    if (1..=3).contains(&emojis.len()) {
        Some(emojis)
    } else {
        None
    }
}

/// Appends text to a `LayoutJob`, substituting each emoji cluster with a transparent
/// square placeholder and pushing the cluster into `placements` in order.
pub fn append_job_with_emoji(
    job: &mut egui::text::LayoutJob,
    placements: &mut Vec<String>,
    text: &str,
    format: egui::TextFormat,
) {
    for seg in split_emoji_segments(text) {
        match seg {
            Segment::Text(t) => {
                if !t.is_empty() {
                    if t.contains(EMOJI_PLACEHOLDER) {
                        let cleaned = t.replace(EMOJI_PLACEHOLDER, " ");
                        job.append(&cleaned, 0.0, format.clone());
                    } else {
                        job.append(t, 0.0, format.clone());
                    }
                }
            }
            Segment::Emoji(e) => {
                placements.push(e.to_owned());
                let mut ph_fmt = format.clone();
                ph_fmt.color = Color32::TRANSPARENT;
                ph_fmt.underline = egui::Stroke::NONE;
                let mut buf = [0u8; 4];
                let s = EMOJI_PLACEHOLDER.encode_utf8(&mut buf);
                job.append(s, 0.0, ph_fmt);
            }
        }
    }
}

/// Paints every recorded emoji cluster directly over its corresponding `EMOJI_PLACEHOLDER`
/// glyph in a laid-out `Galley`.
pub fn paint_galley_emojis(
    painter: &Painter,
    ctx: &Context,
    galley: &Galley,
    origin: Pos2,
    placements: &[String],
    fallback_color: Color32,
) {
    if placements.is_empty() {
        return;
    }
    let mut idx = 0usize;
    for row in &galley.rows {
        let row_top = origin.y + row.rect().top();
        let row_h = row.rect().height();
        for glyph in &row.glyphs {
            if glyph.chr == EMOJI_PLACEHOLDER {
                if let Some(cluster) = placements.get(idx) {
                    let gx = origin.x + glyph.pos.x;
                    let gw = glyph.advance_width.max(row_h * 0.9);
                    let side = row_h.clamp(12.0, 24.0);
                    let rect = Rect::from_center_size(
                        pos2(gx + gw * 0.5, row_top + row_h * 0.5),
                        vec2(side, side),
                    );
                    if !paint_emoji_cluster(painter, ctx, cluster, rect) {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            cluster,
                            FontId::proportional(side * 0.85),
                            fallback_color,
                        );
                    }
                    idx += 1;
                    if idx >= placements.len() {
                        return;
                    }
                }
            }
        }
    }
}

/// Renders a single-line truncated label with inline full-color emojis (for chat list
/// previews, quoted replies, etc.).
pub fn paint_singleline_with_emoji(
    painter: &Painter,
    ctx: &Context,
    pos: Pos2,
    max_width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let single_line: std::borrow::Cow<'_, str> = if text.contains(['\n', '\r']) {
        std::borrow::Cow::Owned(text.replace(['\r', '\n'], " "))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    if !contains_emoji(&single_line) {
        let mut job = egui::text::LayoutJob::single_section(
            single_line.into_owned(),
            egui::TextFormat::simple(font, color),
        );
        job.wrap.max_width = max_width;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(pos, galley, color);
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let mut placements = Vec::new();
    append_job_with_emoji(
        &mut job,
        &mut placements,
        &single_line,
        egui::TextFormat::simple(font, color),
    );
    let galley = painter.layout_job(job);
    painter.galley(pos, galley.clone(), color);
    paint_galley_emojis(painter, ctx, &galley, pos, &placements, color);
}

/// Renders multi-line wrapped text with inline full-color emojis inside any `Ui` layout.
pub fn paint_multiline_with_emoji(
    ui: &mut Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width.max(40.0);
    let fmt = egui::TextFormat::simple(font, color);
    let mut placements = Vec::new();
    if contains_emoji(text) {
        append_job_with_emoji(&mut job, &mut placements, text, fmt);
    } else {
        job.append(text, 0.0, fmt);
    }
    let galley = ui.painter().layout_job(job);
    let (r, resp) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(r.min, galley.clone(), color);
    if !placements.is_empty() {
        paint_galley_emojis(ui.painter(), ui.ctx(), &galley, r.min, &placements, color);
    }
    resp
}

/// Renders a clickable full-color emoji button (used in the composer picker & quick-reaction bar).
pub fn emoji_button(
    ui: &mut Ui,
    cluster: &str,
    size: f32,
    bg: Color32,
    hover_bg: Color32,
    border: Color32,
    tooltip: &str,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(
        r,
        egui::CornerRadius::same(7),
        if resp.hovered() { hover_bg } else { bg },
    );
    if border != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            r,
            egui::CornerRadius::same(7),
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    let icon_r = r.shrink(size * 0.16);
    if !paint_emoji_cluster(ui.painter(), ui.ctx(), cluster, icon_r) {
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            cluster,
            FontId::proportional(size * 0.55),
            Color32::WHITE,
        );
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Standard curated WhatsApp-style emoji picker palette (all rendered in full color).
pub const PICKER_EMOJIS: &[(&str, &str)] = &[
    ("👍", "Thumbs up"),
    ("❤️", "Red heart"),
    ("😂", "Tears of joy"),
    ("😊", "Smiling"),
    ("😍", "Heart eyes"),
    ("🙏", "Thank you / Please"),
    ("🔥", "Fire"),
    ("🎉", "Party"),
    ("✨", "Sparkles"),
    ("👏", "Clap"),
    ("🤝", "Handshake"),
    ("👌", "OK"),
    ("😁", "Grinning"),
    ("😅", "Sweat smile"),
    ("😉", "Wink"),
    ("😎", "Cool"),
    ("🤔", "Thinking"),
    ("😮", "Surprised"),
    ("😢", "Sad"),
    ("😭", "Crying"),
    ("😡", "Angry"),
    ("🥳", "Celebrating"),
    ("🤩", "Star-struck"),
    ("🤗", "Hugging"),
    ("✅", "Check mark"),
    ("❌", "Cross mark"),
    ("💯", "100"),
    ("💪", "Strong"),
    ("👀", "Eyes"),
    ("🫶", "Heart hands"),
    ("🚀", "Rocket"),
    ("☕", "Coffee"),
    ("📌", "Pin"),
    ("📎", "Paperclip"),
    ("📞", "Phone"),
    ("🇹🇷", "Turkiye"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiCategory {
    Smileys,
    Gestures,
    Hearts,
    Food,
    Travel,
    Objects,
    Flags,
}

impl EmojiCategory {
    pub const ALL: &'static [Self] = &[
        Self::Smileys,
        Self::Gestures,
        Self::Hearts,
        Self::Food,
        Self::Travel,
        Self::Objects,
        Self::Flags,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Smileys => "Smileys",
            Self::Gestures => "People & Hands",
            Self::Hearts => "Hearts & Symbols",
            Self::Food => "Food & Drink",
            Self::Travel => "Travel & Nature",
            Self::Objects => "Objects & Work",
            Self::Flags => "Flags",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Smileys => "😀",
            Self::Gestures => "👍",
            Self::Hearts => "❤️",
            Self::Food => "☕",
            Self::Travel => "🚀",
            Self::Objects => "📌",
            Self::Flags => "🇹🇷",
        }
    }
}

pub struct EmojiEntry {
    pub emoji: &'static str,
    pub name: &'static str,
    pub keywords: &'static str,
    pub category: EmojiCategory,
}

const fn e(
    emoji: &'static str,
    name: &'static str,
    keywords: &'static str,
    category: EmojiCategory,
) -> EmojiEntry {
    EmojiEntry {
        emoji,
        name,
        keywords,
        category,
    }
}

pub const EMOJI_CATALOG: &[EmojiEntry] = &[
    // Smileys
    e(
        "😀",
        "Grinning face",
        "grin happy smile mutlu gulumse",
        EmojiCategory::Smileys,
    ),
    e(
        "😃",
        "Smiley",
        "smile happy joy neseli",
        EmojiCategory::Smileys,
    ),
    e(
        "😄",
        "Grinning eyes",
        "smile laugh mutlu",
        EmojiCategory::Smileys,
    ),
    e(
        "😁",
        "Beaming grin",
        "grin teeth sirit",
        EmojiCategory::Smileys,
    ),
    e(
        "😆",
        "Laughing",
        "haha lol xD gul kahkaha",
        EmojiCategory::Smileys,
    ),
    e(
        "😅",
        "Sweat smile",
        "relief haha neredeyse",
        EmojiCategory::Smileys,
    ),
    e(
        "🤣",
        "Rolling laugh",
        "rofl lmao haha kahkaha",
        EmojiCategory::Smileys,
    ),
    e(
        "😂",
        "Tears of joy",
        "joy laugh cry haha lmao gul",
        EmojiCategory::Smileys,
    ),
    e(
        "🙂",
        "Slightly smiling",
        "smile ok tamam",
        EmojiCategory::Smileys,
    ),
    e(
        "🙃",
        "Upside down",
        "silly sarcasm ters",
        EmojiCategory::Smileys,
    ),
    e("😉", "Wink", "wink flirt goz kirp", EmojiCategory::Smileys),
    e(
        "😊",
        "Blushing smile",
        "blush happy warm mutlu",
        EmojiCategory::Smileys,
    ),
    e(
        "😇",
        "Halo smile",
        "angel innocent melek",
        EmojiCategory::Smileys,
    ),
    e(
        "🥰",
        "Smiling hearts",
        "love adore ask sevgi",
        EmojiCategory::Smileys,
    ),
    e(
        "😍",
        "Heart eyes",
        "love crush ask hayran",
        EmojiCategory::Smileys,
    ),
    e(
        "🤩",
        "Star-struck",
        "wow amazed star harika",
        EmojiCategory::Smileys,
    ),
    e(
        "😘",
        "Blowing kiss",
        "kiss love opucuk ask",
        EmojiCategory::Smileys,
    ),
    e("😗", "Kissing", "kiss opucuk", EmojiCategory::Smileys),
    e(
        "😋",
        "Yum",
        "delicious tasty lezzetli",
        EmojiCategory::Smileys,
    ),
    e("😛", "Tongue out", "playful dil", EmojiCategory::Smileys),
    e(
        "😜",
        "Winking tongue",
        "crazy playful saka",
        EmojiCategory::Smileys,
    ),
    e("🤪", "Zany", "goofy wild cilgin", EmojiCategory::Smileys),
    e("🤗", "Hugging", "hug care saril", EmojiCategory::Smileys),
    e(
        "🤭",
        "Hand over mouth",
        "oops giggle utanc",
        EmojiCategory::Smileys,
    ),
    e(
        "🤫",
        "Shushing",
        "quiet secret sessiz sus",
        EmojiCategory::Smileys,
    ),
    e(
        "🤔",
        "Thinking",
        "think hmm wonder dusun",
        EmojiCategory::Smileys,
    ),
    e(
        "🫡",
        "Salute",
        "salute respect asker tamam",
        EmojiCategory::Smileys,
    ),
    e(
        "🤐",
        "Zipper mouth",
        "secret quiet sir",
        EmojiCategory::Smileys,
    ),
    e(
        "🤨",
        "Raised eyebrow",
        "skeptic suphe",
        EmojiCategory::Smileys,
    ),
    e("😐", "Neutral face", "meh notr", EmojiCategory::Smileys),
    e(
        "😑",
        "Expressionless",
        "blank ifadesiz",
        EmojiCategory::Smileys,
    ),
    e(
        "😶",
        "No mouth",
        "speechless sessiz",
        EmojiCategory::Smileys,
    ),
    e("😏", "Smirk", "smug sirit", EmojiCategory::Smileys),
    e("😒", "Unamused", "annoyed bıkkın", EmojiCategory::Smileys),
    e("🙄", "Rolling eyes", "eyeroll uff", EmojiCategory::Smileys),
    e("😬", "Grimace", "awkward eyvah", EmojiCategory::Smileys),
    e("😌", "Relieved", "calm peace rahat", EmojiCategory::Smileys),
    e("😔", "Pensive", "sad sorry uzgun", EmojiCategory::Smileys),
    e("😪", "Sleepy", "tired uykulu", EmojiCategory::Smileys),
    e(
        "😴",
        "Sleeping",
        "sleep zzz uyku iyi geceler",
        EmojiCategory::Smileys,
    ),
    e("😷", "Mask", "sick maske hasta", EmojiCategory::Smileys),
    e(
        "🤒",
        "Thermometer",
        "fever sick atesli hasta",
        EmojiCategory::Smileys,
    ),
    e("🤕", "Bandage", "hurt yarali", EmojiCategory::Smileys),
    e("🤢", "Nauseated", "sick gross mide", EmojiCategory::Smileys),
    e("🥵", "Hot face", "heat sweat sicak", EmojiCategory::Smileys),
    e(
        "🥶",
        "Cold face",
        "freezing cold soguk",
        EmojiCategory::Smileys,
    ),
    e("😵", "Dizzy", "stunned bas donmesi", EmojiCategory::Smileys),
    e(
        "🤯",
        "Mind blown",
        "shocked wow sasirma",
        EmojiCategory::Smileys,
    ),
    e(
        "🥳",
        "Party face",
        "party celebrate kutlama dogum gunu",
        EmojiCategory::Smileys,
    ),
    e(
        "😎",
        "Sunglasses cool",
        "cool chill havali",
        EmojiCategory::Smileys,
    ),
    e("🤓", "Nerd", "glasses smart gozluk", EmojiCategory::Smileys),
    e("😕", "Confused", "hmm kararsiz", EmojiCategory::Smileys),
    e("😟", "Worried", "concern endiseli", EmojiCategory::Smileys),
    e(
        "😮",
        "Surprised",
        "wow omg sasirmis",
        EmojiCategory::Smileys,
    ),
    e("😯", "Hushed", "surprised saskin", EmojiCategory::Smileys),
    e("😲", "Astonished", "shock sok", EmojiCategory::Smileys),
    e(
        "😳",
        "Flushed",
        "embarrassed kizarmis",
        EmojiCategory::Smileys,
    ),
    e(
        "🥺",
        "Pleading eyes",
        "please puppy lutfen",
        EmojiCategory::Smileys,
    ),
    e(
        "😢",
        "Crying sad",
        "sad tear uzgun agla",
        EmojiCategory::Smileys,
    ),
    e(
        "😭",
        "Loudly crying",
        "sob cry sad agla huzun",
        EmojiCategory::Smileys,
    ),
    e(
        "😤",
        "Triumph huff",
        "angry steam ofke",
        EmojiCategory::Smileys,
    ),
    e("😠", "Angry", "mad kizgin sinirli", EmojiCategory::Smileys),
    e(
        "😡",
        "Furious red angry",
        "rage mad kizgin ofke",
        EmojiCategory::Smileys,
    ),
    e("🤬", "Swearing", "curse mad kufur", EmojiCategory::Smileys),
    e(
        "😱",
        "Screaming fear",
        "scared omg korku",
        EmojiCategory::Smileys,
    ),
    e("😨", "Fearful", "scared korkmus", EmojiCategory::Smileys),
    e(
        "😰",
        "Anxious sweat",
        "nervous stres",
        EmojiCategory::Smileys,
    ),
    e("🫠", "Melting face", "melt erimek", EmojiCategory::Smileys),
    e("😈", "Smiling imp", "devil yaramaz", EmojiCategory::Smileys),
    e("💀", "Skull", "dead lol kurukafa", EmojiCategory::Smileys),
    e("🤡", "Clown", "palyaco", EmojiCategory::Smileys),
    e("👻", "Ghost", "boo hayalet", EmojiCategory::Smileys),
    e("🤖", "Robot", "bot ai robot", EmojiCategory::Smileys),
    // Gestures & People
    e(
        "👍",
        "Thumbs up",
        "thumbsup like ok yes begen tamam",
        EmojiCategory::Gestures,
    ),
    e(
        "👎",
        "Thumbs down",
        "dislike no begenme",
        EmojiCategory::Gestures,
    ),
    e(
        "👌",
        "OK hand",
        "ok perfect super tamam",
        EmojiCategory::Gestures,
    ),
    e(
        "🤌",
        "Pinched fingers",
        "italian harika",
        EmojiCategory::Gestures,
    ),
    e(
        "✌️",
        "Victory peace",
        "peace two zafer",
        EmojiCategory::Gestures,
    ),
    e(
        "🤞",
        "Crossed fingers",
        "luck sans",
        EmojiCategory::Gestures,
    ),
    e(
        "🫶",
        "Heart hands",
        "love heart hands kalp",
        EmojiCategory::Gestures,
    ),
    e("🤘", "Rock on", "rock metal", EmojiCategory::Gestures),
    e("🤙", "Call me", "shaka ara beni", EmojiCategory::Gestures),
    e("👈", "Point left", "left sol", EmojiCategory::Gestures),
    e("👉", "Point right", "right sag", EmojiCategory::Gestures),
    e("👆", "Point up", "up yukari", EmojiCategory::Gestures),
    e("👇", "Point down", "down asagi", EmojiCategory::Gestures),
    e(
        "👋",
        "Waving hand",
        "hi hello bye merhaba selam",
        EmojiCategory::Gestures,
    ),
    e(
        "🤚",
        "Raised back hand",
        "stop dur",
        EmojiCategory::Gestures,
    ),
    e(
        "✋",
        "Raised hand",
        "high five dur",
        EmojiCategory::Gestures,
    ),
    e(
        "👏",
        "Clapping hands",
        "clap bravo alkis tebrik",
        EmojiCategory::Gestures,
    ),
    e(
        "🙌",
        "Raising hands",
        "hooray yay harika",
        EmojiCategory::Gestures,
    ),
    e(
        "🤝",
        "Handshake",
        "deal agree anlasma",
        EmojiCategory::Gestures,
    ),
    e(
        "🙏",
        "Folded hands pray",
        "pray please thanks tesekkur lutfen dua",
        EmojiCategory::Gestures,
    ),
    e(
        "💪",
        "Flexed bicep",
        "strong power gym guclu kas",
        EmojiCategory::Gestures,
    ),
    e(
        "✍️",
        "Writing hand",
        "write note yaz",
        EmojiCategory::Gestures,
    ),
    e("👀", "Eyes", "look see goz bak", EmojiCategory::Gestures),
    e(
        "🧠",
        "Brain",
        "smart think beyin akil",
        EmojiCategory::Gestures,
    ),
    e(
        "🙋",
        "Raising hand person",
        "me question ben",
        EmojiCategory::Gestures,
    ),
    e(
        "🤷",
        "Shrug",
        "idk dunno bilmem omuz",
        EmojiCategory::Gestures,
    ),
    e("🤦", "Facepalm", "doh eyvah", EmojiCategory::Gestures),
    // Hearts & Symbols
    e(
        "❤️",
        "Red heart",
        "heart love kalp ask sevgi",
        EmojiCategory::Hearts,
    ),
    e(
        "🩷",
        "Pink heart",
        "pink love pembe kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "🧡",
        "Orange heart",
        "orange heart turuncu kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💛",
        "Yellow heart",
        "yellow heart sari kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💚",
        "Green heart",
        "green heart yesil kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💙",
        "Blue heart",
        "blue heart mavi kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💜",
        "Purple heart",
        "purple heart mor kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "🖤",
        "Black heart",
        "black heart siyah kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "🤍",
        "White heart",
        "white heart beyaz kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💔",
        "Broken heart",
        "heartbreak kirik kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "❤️‍🔥",
        "Heart on fire",
        "passion love atesli kalp",
        EmojiCategory::Hearts,
    ),
    e("💕", "Two hearts", "love cift kalp", EmojiCategory::Hearts),
    e(
        "💖",
        "Sparkling heart",
        "love parlayan kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "💘",
        "Cupid heart",
        "arrow love ok kalp",
        EmojiCategory::Hearts,
    ),
    e(
        "🔥",
        "Fire",
        "fire lit hot flame ates alev",
        EmojiCategory::Hearts,
    ),
    e(
        "✨",
        "Sparkles",
        "sparkle magic star parilti",
        EmojiCategory::Hearts,
    ),
    e("⭐", "Star", "star favorite yildiz", EmojiCategory::Hearts),
    e(
        "🌟",
        "Glowing star",
        "star shine parlak yildiz",
        EmojiCategory::Hearts,
    ),
    e(
        "⚡",
        "Lightning",
        "zap fast energy simsek hizli",
        EmojiCategory::Hearts,
    ),
    e(
        "💥",
        "Collision boom",
        "boom bang patlama",
        EmojiCategory::Hearts,
    ),
    e(
        "💯",
        "Hundred points",
        "100 perfect tam puan yuz",
        EmojiCategory::Hearts,
    ),
    e(
        "✅",
        "Check mark",
        "done yes check onay tamam",
        EmojiCategory::Hearts,
    ),
    e(
        "❌",
        "Cross mark",
        "no cancel error x iptal hayir",
        EmojiCategory::Hearts,
    ),
    e("⚠️", "Warning", "alert uyari dikkat", EmojiCategory::Hearts),
    e(
        "❓",
        "Question mark",
        "question what soru",
        EmojiCategory::Hearts,
    ),
    e(
        "❗",
        "Exclamation",
        "important alert unlem",
        EmojiCategory::Hearts,
    ),
    e(
        "💬",
        "Speech balloon",
        "chat message mesaj",
        EmojiCategory::Hearts,
    ),
    e(
        "🔔",
        "Bell",
        "notify alert bildirim zil",
        EmojiCategory::Hearts,
    ),
    e(
        "🔕",
        "Muted bell",
        "mute quiet sessiz",
        EmojiCategory::Hearts,
    ),
    e(
        "🎉",
        "Party popper",
        "party congrats kutlama parti",
        EmojiCategory::Hearts,
    ),
    e(
        "🎊",
        "Confetti ball",
        "celebrate konfeti",
        EmojiCategory::Hearts,
    ),
    e("🎈", "Balloon", "party balon", EmojiCategory::Hearts),
    e(
        "🎁",
        "Wrapped gift",
        "present birthday hediye",
        EmojiCategory::Hearts,
    ),
    e(
        "🏆",
        "Trophy",
        "win winner kupa basari",
        EmojiCategory::Hearts,
    ),
    e(
        "🥇",
        "First place medal",
        "gold birinci",
        EmojiCategory::Hearts,
    ),
    e(
        "🎯",
        "Bullseye target",
        "goal target hedef",
        EmojiCategory::Hearts,
    ),
    // Food & Drink
    e(
        "☕",
        "Coffee",
        "coffee tea cafe morning kahve cay sabah",
        EmojiCategory::Food,
    ),
    e("🍵", "Teacup", "tea matcha yesil cay", EmojiCategory::Food),
    e("🍺", "Beer", "drink bira", EmojiCategory::Food),
    e(
        "🥂",
        "Clinking glasses",
        "cheers kutlama serefe",
        EmojiCategory::Food,
    ),
    e("🍕", "Pizza", "food pizza yemek", EmojiCategory::Food),
    e("🍔", "Burger", "food burger hamburger", EmojiCategory::Food),
    e("🍟", "Fries", "patates", EmojiCategory::Food),
    e("🌮", "Taco", "food taco", EmojiCategory::Food),
    e("🍣", "Sushi", "sushi", EmojiCategory::Food),
    e(
        "🍰",
        "Cake slice",
        "birthday dessert pasta tatli",
        EmojiCategory::Food,
    ),
    e(
        "🎂",
        "Birthday cake",
        "birthday dogum gunu pasta",
        EmojiCategory::Food,
    ),
    e("🍫", "Chocolate", "sweet cikolata", EmojiCategory::Food),
    e("🍦", "Ice cream", "dondurma", EmojiCategory::Food),
    e("🍎", "Red apple", "apple elma", EmojiCategory::Food),
    e("🍓", "Strawberry", "cilek", EmojiCategory::Food),
    e("🥑", "Avocado", "avokado", EmojiCategory::Food),
    // Travel, Weather & Nature
    e(
        "🚀",
        "Rocket",
        "launch ship fast roket uzay",
        EmojiCategory::Travel,
    ),
    e(
        "✈️",
        "Airplane",
        "flight travel ucak yolculuk",
        EmojiCategory::Travel,
    ),
    e("🚗", "Car", "drive car araba", EmojiCategory::Travel),
    e("🚆", "Train", "tren", EmojiCategory::Travel),
    e("🚲", "Bicycle", "bike bisiklet", EmojiCategory::Travel),
    e("🏠", "House", "home ev", EmojiCategory::Travel),
    e("🏢", "Office", "work ofis is", EmojiCategory::Travel),
    e("🌍", "Earth globe", "world dunya", EmojiCategory::Travel),
    e("☀️", "Sun", "sunny weather gunes", EmojiCategory::Travel),
    e(
        "🌙",
        "Crescent moon",
        "night ay gece",
        EmojiCategory::Travel,
    ),
    e("☁️", "Cloud", "weather bulut", EmojiCategory::Travel),
    e("🌧️", "Rain", "rain yagmur", EmojiCategory::Travel),
    e(
        "❄️",
        "Snowflake",
        "winter snow kar kis",
        EmojiCategory::Travel,
    ),
    e("🌈", "Rainbow", "gokkusagi", EmojiCategory::Travel),
    e("🌊", "Ocean wave", "sea dalga deniz", EmojiCategory::Travel),
    e(
        "🌸",
        "Cherry blossom",
        "flower cicek",
        EmojiCategory::Travel,
    ),
    e("🌹", "Rose", "flower gul", EmojiCategory::Travel),
    e("🐱", "Cat", "cat kedi", EmojiCategory::Travel),
    e("🐶", "Dog", "dog kopek", EmojiCategory::Travel),
    // Objects & Work
    e("📌", "Pushpin", "pin sabitle igne", EmojiCategory::Objects),
    e(
        "📍",
        "Location pin",
        "map location konum yer",
        EmojiCategory::Objects,
    ),
    e("📎", "Paperclip", "attach dosya ek", EmojiCategory::Objects),
    e(
        "📞",
        "Telephone",
        "call phone ara telefon",
        EmojiCategory::Objects,
    ),
    e(
        "📱",
        "Smartphone",
        "phone mobile telefon",
        EmojiCategory::Objects,
    ),
    e(
        "💻",
        "Laptop",
        "computer code pc bilgisayar",
        EmojiCategory::Objects,
    ),
    e(
        "📷",
        "Camera",
        "photo kamera fotograf",
        EmojiCategory::Objects,
    ),
    e("🎥", "Video camera", "video film", EmojiCategory::Objects),
    e(
        "🎤",
        "Microphone",
        "voice audio ses mikrofon",
        EmojiCategory::Objects,
    ),
    e(
        "🎧",
        "Headphones",
        "music audio kulaklik",
        EmojiCategory::Objects,
    ),
    e(
        "🎵",
        "Musical note",
        "music song muzik sarki",
        EmojiCategory::Objects,
    ),
    e("📚", "Books", "read study kitap", EmojiCategory::Objects),
    e("📝", "Memo note", "note write not", EmojiCategory::Objects),
    e(
        "📅",
        "Calendar",
        "date schedule takvim tarih",
        EmojiCategory::Objects,
    ),
    e(
        "⏰",
        "Alarm clock",
        "time remind saat hatirlat",
        EmojiCategory::Objects,
    ),
    e(
        "🔒",
        "Locked",
        "security privacy kilit gizlilik",
        EmojiCategory::Objects,
    ),
    e(
        "🔑",
        "Key",
        "password anahtar sifre",
        EmojiCategory::Objects,
    ),
    e(
        "💡",
        "Light bulb",
        "idea tip fikir ampul",
        EmojiCategory::Objects,
    ),
    e("💰", "Money bag", "money cash para", EmojiCategory::Objects),
    e(
        "🛒",
        "Shopping cart",
        "shop alisveris",
        EmojiCategory::Objects,
    ),
    // Flags
    e(
        "🇹🇷",
        "Turkiye",
        "turkey tr turkiye bayrak flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇺🇸",
        "United States",
        "usa us america flag bayrak",
        EmojiCategory::Flags,
    ),
    e(
        "🇬🇧",
        "United Kingdom",
        "uk gb britain flag bayrak",
        EmojiCategory::Flags,
    ),
    e(
        "🇩🇪",
        "Germany",
        "de germany almanya flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇫🇷",
        "France",
        "fr france fransa flag",
        EmojiCategory::Flags,
    ),
    e("🇮🇹", "Italy", "it italy italya flag", EmojiCategory::Flags),
    e("🇪🇸", "Spain", "es spain ispanya flag", EmojiCategory::Flags),
    e(
        "🇳🇱",
        "Netherlands",
        "nl holland hollanda flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇦🇿",
        "Azerbaijan",
        "az azerbaijan azerbaycan flag",
        EmojiCategory::Flags,
    ),
    e("🇯🇵", "Japan", "jp japan japonya flag", EmojiCategory::Flags),
    e(
        "🇰🇷",
        "South Korea",
        "kr korea kore flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇨🇦",
        "Canada",
        "ca canada kanada flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇧🇷",
        "Brazil",
        "br brazil brezilya flag",
        EmojiCategory::Flags,
    ),
    e(
        "🇺🇦",
        "Ukraine",
        "ua ukraine ukrayna flag",
        EmojiCategory::Flags,
    ),
];

fn starts_with_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let nb = needle_lower.as_bytes();
    haystack.as_bytes().get(..nb.len()).is_some_and(|prefix| {
        prefix
            .iter()
            .zip(nb)
            .all(|(&a, &b)| a.to_ascii_lowercase() == b)
    })
}

fn contains_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len())
        .any(|w| w.iter().zip(nb).all(|(&a, &b)| a.to_ascii_lowercase() == b))
}

/// Searches `EMOJI_CATALOG` by emoji name or keywords (case-insensitive, prefix matches first).
pub fn search_emojis(query: &str, limit: usize) -> Vec<&'static EmojiEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut exact_or_prefix = Vec::new();
    let mut contains = Vec::new();
    if q.is_ascii() {
        for entry in EMOJI_CATALOG {
            let is_prefix = starts_with_ascii_ci(entry.name, &q)
                || entry
                    .keywords
                    .split_whitespace()
                    .any(|w| starts_with_ascii_ci(w, &q));
            if is_prefix {
                exact_or_prefix.push(entry);
            } else if contains_ascii_ci(entry.name, &q) || contains_ascii_ci(entry.keywords, &q) {
                contains.push(entry);
            }
        }
    } else {
        for entry in EMOJI_CATALOG {
            let name_l = entry.name.to_lowercase();
            let kw_l = entry.keywords.to_lowercase();
            let is_prefix =
                name_l.starts_with(&q) || kw_l.split_whitespace().any(|w| w.starts_with(&q));
            if is_prefix {
                exact_or_prefix.push(entry);
            } else if name_l.contains(&q) || kw_l.contains(&q) {
                contains.push(entry);
            }
        }
    }
    exact_or_prefix.extend(contains);
    exact_or_prefix.truncate(limit);
    exact_or_prefix
}

/// Extracts a trailing `:shortcode` query (minimum 2 ASCII alphanumeric/`_`/`-` chars, preceded by
/// start of string or whitespace) for inline emoji autocomplete while typing.
pub fn extract_colon_shortcode(text: &str) -> Option<(usize, &str)> {
    let colon_idx = text.rfind(':')?;
    if let Some(prev) = text[..colon_idx].chars().next_back() {
        if !prev.is_whitespace() {
            return None;
        }
    }
    let query = &text[colon_idx + 1..];
    if query.len() < 2
        || !query
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some((colon_idx, query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_segmentation_and_clusters() {
        assert_eq!(emoji_only_clusters("👍"), Some(vec!["👍".to_owned()]));
        assert_eq!(
            emoji_only_clusters("😂 🙏 ❤️"),
            Some(vec!["😂".to_owned(), "🙏".to_owned(), "❤️".to_owned()])
        );
        assert_eq!(emoji_only_clusters("hello 👍"), None);
        assert!(contains_emoji("Thanks 🙏!"));
        assert!(!contains_emoji("Plain text 123"));
    }

    #[test]
    fn decodes_system_color_emoji_pngs() {
        if font_bytes().is_none() {
            return;
        }
        for &(sample, name) in PICKER_EMOJIS {
            let img = decode_emoji_image(sample)
                .unwrap_or_else(|| panic!("failed to decode picker emoji {sample} ({name})"));
            assert!(
                img.size[0] >= 16 && img.size[1] >= 16,
                "bad size for {sample}"
            );
            assert!(
                img.pixels.iter().any(|p| p.a() > 0),
                "blank image for {sample}"
            );
        }
        for sample in ["👍🏽", "1️⃣", "❤️", "👨‍👩‍👧"] {
            let img = decode_emoji_image(sample)
                .unwrap_or_else(|| panic!("failed to decode complex emoji {sample}"));
            assert!(img.size[0] >= 16 && img.size[1] >= 16);
        }
    }

    #[test]
    fn emoji_search_and_shortcodes_work() {
        let hearts = search_emojis("kalp", 10);
        assert!(hearts.iter().any(|e| e.emoji == "❤️"));
        let fires = search_emojis("fire", 5);
        assert_eq!(fires.first().map(|e| e.emoji), Some("🔥"));

        assert_eq!(extract_colon_shortcode(":kalp"), Some((0, "kalp")));
        assert_eq!(extract_colon_shortcode("hi :fire"), Some((3, "fire")));
        assert_eq!(extract_colon_shortcode("https://example.com"), None);
        assert_eq!(extract_colon_shortcode("12:30"), None);
        assert_eq!(extract_colon_shortcode(":a"), None);
    }
}
