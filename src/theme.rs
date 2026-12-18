use egui::{
    Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2, Visuals, pos2, vec2,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    /// Deeper, obsidian-dark evolution of ZapFast's interface.
    #[default]
    Obsidian,
    /// True black OLED canvas with ultra-dark panels.
    PitchOled,
    /// Classic slate-dark palette inspired by ZapFast's default dark theme.
    SlateDark,
    /// Crisp daylight theme.
    Light,
    /// Follow desktop theme (falls back to Obsidian Dark).
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian Dark",
            Self::PitchOled => "Pitch Black (OLED)",
            Self::SlateDark => "Midnight Slate",
            Self::Light => "Daylight",
            Self::System => "Follow System",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Obsidian,
            Self::PitchOled,
            Self::SlateDark,
            Self::Light,
            Self::System,
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentPreset {
    #[default]
    Emerald,
    OceanBlue,
    Violet,
    Amber,
    Rose,
    CyberCyan,
    SunsetCoral,
    Monochrome,
}

impl AccentPreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::Emerald,
            Self::OceanBlue,
            Self::Violet,
            Self::Amber,
            Self::Rose,
            Self::CyberCyan,
            Self::SunsetCoral,
            Self::Monochrome,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Emerald => "Emerald",
            Self::OceanBlue => "Ocean Blue",
            Self::Violet => "Violet",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
            Self::CyberCyan => "Cyber Cyan",
            Self::SunsetCoral => "Sunset Coral",
            Self::Monochrome => "Monochrome",
        }
    }

    pub fn swatch(self) -> Color32 {
        match self {
            Self::Emerald => Color32::from_rgb(0x00, 0xa8, 0x84),
            Self::OceanBlue => Color32::from_rgb(0x2b, 0x95, 0xf6),
            Self::Violet => Color32::from_rgb(0x9b, 0x6b, 0xff),
            Self::Amber => Color32::from_rgb(0xf5, 0xa6, 0x23),
            Self::Rose => Color32::from_rgb(0xf4, 0x5d, 0x85),
            Self::CyberCyan => Color32::from_rgb(0x00, 0xd4, 0xff),
            Self::SunsetCoral => Color32::from_rgb(0xff, 0x6b, 0x4a),
            Self::Monochrome => Color32::from_rgb(0xd0, 0xd7, 0xde),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BubbleStyle {
    #[default]
    Classic,
    Modern,
}

impl BubbleStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic (tailed)",
            Self::Modern => "Modern (rounded)",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub rail: Color32,
    pub window: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub outline: Color32,
    pub outline_strong: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub overlay: Color32,
    pub chat: Color32,
    pub doodle: Color32,
    pub bubble_in: Color32,
    pub bubble_in_border: Color32,
    pub bubble_out: Color32,
    pub bubble_out_border: Color32,
    pub link: Color32,
    pub read: Color32,
}

impl Palette {
    pub fn for_theme(mode: ThemeMode, depth: f32, system_dark: bool) -> Self {
        let resolved = match mode {
            ThemeMode::System => {
                if system_dark {
                    ThemeMode::Obsidian
                } else {
                    ThemeMode::Light
                }
            }
            other => other,
        };
        let mut p = match resolved {
            ThemeMode::Obsidian => Self::obsidian(),
            ThemeMode::PitchOled => Self::pitch_oled(),
            ThemeMode::SlateDark => Self::slate_dark(),
            ThemeMode::Light => Self::light(),
            ThemeMode::System => Self::obsidian(),
        };

        // Darkness depth subtly scales dark background surfaces deeper when requested.
        if p.dark && matches!(resolved, ThemeMode::Obsidian | ThemeMode::SlateDark) {
            let factor = 1.0 - ((depth.clamp(0.0, 1.0) - 0.5) * 0.45);
            p.rail = scale_rgb(p.rail, factor);
            p.window = scale_rgb(p.window, factor);
            p.panel = scale_rgb(p.panel, factor);
            p.chat = scale_rgb(p.chat, factor);
            p.surface = scale_rgb(p.surface, factor.clamp(0.78, 1.15));
            p.bubble_in = scale_rgb(p.bubble_in, factor.clamp(0.78, 1.15));
            p.bubble_out = scale_rgb(p.bubble_out, factor.clamp(0.82, 1.12));
        }

        p
    }

    pub fn with_accent(mut self, preset: AccentPreset) -> Self {
        if preset == AccentPreset::Emerald {
            return self;
        }
        let accent = preset.swatch();
        self.accent = accent;
        if self.dark {
            self.accent_dim = Color32::from_rgb(
                (accent.r() as f32 * 0.16) as u8,
                (accent.g() as f32 * 0.16) as u8,
                (accent.b() as f32 * 0.16) as u8,
            );
            self.bubble_out = Color32::from_rgb(
                (accent.r() as f32 * 0.24) as u8,
                (accent.g() as f32 * 0.24) as u8,
                (accent.b() as f32 * 0.24) as u8,
            );
            self.bubble_out_border = Color32::from_rgb(
                (accent.r() as f32 * 0.36) as u8,
                (accent.g() as f32 * 0.36) as u8,
                (accent.b() as f32 * 0.36) as u8,
            );
            self.on_accent = Color32::from_rgb(0x05, 0x09, 0x0d);
        } else {
            self.accent_dim = Color32::from_rgb(
                255 - ((255 - accent.r()) as f32 * 0.18) as u8,
                255 - ((255 - accent.g()) as f32 * 0.18) as u8,
                255 - ((255 - accent.b()) as f32 * 0.18) as u8,
            );
            self.bubble_out = Color32::from_rgb(
                255 - ((255 - accent.r()) as f32 * 0.22) as u8,
                255 - ((255 - accent.g()) as f32 * 0.22) as u8,
                255 - ((255 - accent.b()) as f32 * 0.22) as u8,
            );
            self.bubble_out_border = Color32::from_rgb(
                255 - ((255 - accent.r()) as f32 * 0.32) as u8,
                255 - ((255 - accent.g()) as f32 * 0.32) as u8,
                255 - ((255 - accent.b()) as f32 * 0.32) as u8,
            );
            let luma = 0.2126 * (accent.r() as f32 / 255.0)
                + 0.7152 * (accent.g() as f32 / 255.0)
                + 0.0722 * (accent.b() as f32 / 255.0);
            self.on_accent = if luma > 0.55 {
                Color32::from_rgb(0x0b, 0x10, 0x15)
            } else {
                Color32::WHITE
            };
        }
        self
    }

    pub fn obsidian() -> Self {
        Self {
            dark: true,
            rail: Color32::from_rgb(0x06, 0x0a, 0x0d),
            window: Color32::from_rgb(0x06, 0x0a, 0x0d),
            panel: Color32::from_rgb(0x09, 0x0f, 0x13),
            surface: Color32::from_rgb(0x12, 0x1a, 0x20),
            surface_hover: Color32::from_rgb(0x18, 0x22, 0x2a),
            surface_active: Color32::from_rgb(0x1b, 0x25, 0x2d),
            outline: Color32::from_rgb(0x16, 0x20, 0x27),
            outline_strong: Color32::from_rgb(0x23, 0x31, 0x3b),
            text: Color32::from_rgb(0xe8, 0xed, 0xf0),
            secondary: Color32::from_rgb(0x8c, 0x9b, 0xa5),
            dim: Color32::from_rgb(0x66, 0x76, 0x82),
            accent: Color32::from_rgb(0x00, 0xa8, 0x84),
            accent_dim: Color32::from_rgb(0x06, 0x31, 0x28),
            on_accent: Color32::from_rgb(0x04, 0x0a, 0x0d),
            danger: Color32::from_rgb(0xf1, 0x5c, 0x6d),
            warning: Color32::from_rgb(0xf5, 0xc3, 0x67),
            overlay: Color32::from_rgb(0x0d, 0x14, 0x1a),
            chat: Color32::from_rgb(0x06, 0x0b, 0x0e),
            doodle: Color32::from_rgba_unmultiplied(0x2a, 0x3f, 0x4d, 48),
            bubble_in: Color32::from_rgb(0x14, 0x1d, 0x23),
            bubble_in_border: Color32::from_rgb(0x1a, 0x25, 0x2d),
            bubble_out: Color32::from_rgb(0x00, 0x42, 0x36),
            bubble_out_border: Color32::from_rgb(0x04, 0x55, 0x46),
            link: Color32::from_rgb(0x53, 0xbd, 0xeb),
            read: Color32::from_rgb(0x53, 0xbd, 0xeb),
        }
    }

    pub fn pitch_oled() -> Self {
        Self {
            dark: true,
            rail: Color32::from_rgb(0x00, 0x00, 0x00),
            window: Color32::from_rgb(0x00, 0x00, 0x00),
            panel: Color32::from_rgb(0x04, 0x06, 0x08),
            surface: Color32::from_rgb(0x0b, 0x0f, 0x14),
            surface_hover: Color32::from_rgb(0x12, 0x19, 0x20),
            surface_active: Color32::from_rgb(0x18, 0x22, 0x2b),
            outline: Color32::from_rgb(0x12, 0x1a, 0x21),
            outline_strong: Color32::from_rgb(0x1d, 0x2a, 0x34),
            text: Color32::from_rgb(0xea, 0xef, 0xf2),
            secondary: Color32::from_rgb(0x88, 0x98, 0xa3),
            dim: Color32::from_rgb(0x5b, 0x6b, 0x76),
            accent: Color32::from_rgb(0x00, 0xb0, 0x8a),
            accent_dim: Color32::from_rgb(0x03, 0x26, 0x1f),
            on_accent: Color32::from_rgb(0x02, 0x06, 0x08),
            danger: Color32::from_rgb(0xf1, 0x5c, 0x6d),
            warning: Color32::from_rgb(0xf5, 0xc3, 0x67),
            overlay: Color32::from_rgb(0x08, 0x0c, 0x10),
            chat: Color32::from_rgb(0x00, 0x00, 0x00),
            doodle: Color32::from_rgba_unmultiplied(0x1e, 0x2d, 0x38, 34),
            bubble_in: Color32::from_rgb(0x0c, 0x11, 0x16),
            bubble_in_border: Color32::from_rgb(0x16, 0x20, 0x28),
            bubble_out: Color32::from_rgb(0x00, 0x2e, 0x25),
            bubble_out_border: Color32::from_rgb(0x04, 0x45, 0x38),
            link: Color32::from_rgb(0x53, 0xbd, 0xeb),
            read: Color32::from_rgb(0x53, 0xbd, 0xeb),
        }
    }

    pub fn slate_dark() -> Self {
        Self {
            dark: true,
            rail: Color32::from_rgb(0x0b, 0x14, 0x1a),
            window: Color32::from_rgb(0x0b, 0x14, 0x1a),
            panel: Color32::from_rgb(0x11, 0x1b, 0x21),
            surface: Color32::from_rgb(0x20, 0x2c, 0x33),
            surface_hover: Color32::from_rgb(0x2a, 0x39, 0x42),
            surface_active: Color32::from_rgb(0x35, 0x44, 0x4d),
            outline: Color32::from_rgb(0x22, 0x2d, 0x34),
            outline_strong: Color32::from_rgb(0x31, 0x42, 0x4c),
            text: Color32::from_rgb(0xe9, 0xed, 0xef),
            secondary: Color32::from_rgb(0x97, 0xa5, 0xae),
            dim: Color32::from_rgb(0x8a, 0x98, 0x9f),
            accent: Color32::from_rgb(0x00, 0xa8, 0x84),
            accent_dim: Color32::from_rgb(0x0a, 0x3b, 0x31),
            on_accent: Color32::from_rgb(0x0b, 0x14, 0x1a),
            danger: Color32::from_rgb(0xf1, 0x5c, 0x6d),
            warning: Color32::from_rgb(0xff, 0xd2, 0x79),
            overlay: Color32::from_rgb(0x23, 0x31, 0x38),
            chat: Color32::from_rgb(0x0b, 0x14, 0x1a),
            doodle: Color32::from_rgba_unmultiplied(0x32, 0x47, 0x54, 48),
            bubble_in: Color32::from_rgb(0x20, 0x2c, 0x33),
            bubble_in_border: Color32::from_rgb(0x29, 0x38, 0x41),
            bubble_out: Color32::from_rgb(0x00, 0x5c, 0x4b),
            bubble_out_border: Color32::from_rgb(0x08, 0x72, 0x5e),
            link: Color32::from_rgb(0x53, 0xbd, 0xeb),
            read: Color32::from_rgb(0x53, 0xbd, 0xeb),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            rail: Color32::from_rgb(0xe8, 0xec, 0xef),
            window: Color32::from_rgb(0xf0, 0xf2, 0xf5),
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            surface: Color32::from_rgb(0xf0, 0xf2, 0xf5),
            surface_hover: Color32::from_rgb(0xe5, 0xe9, 0xed),
            surface_active: Color32::from_rgb(0xd8, 0xdd, 0xe2),
            outline: Color32::from_rgb(0xdf, 0xe4, 0xe8),
            outline_strong: Color32::from_rgb(0xc6, 0xcf, 0xd6),
            text: Color32::from_rgb(0x11, 0x1b, 0x21),
            secondary: Color32::from_rgb(0x51, 0x5f, 0x67),
            dim: Color32::from_rgb(0x6b, 0x78, 0x80),
            accent: Color32::from_rgb(0x00, 0x80, 0x69),
            accent_dim: Color32::from_rgb(0xd8, 0xf2, 0xec),
            on_accent: Color32::WHITE,
            danger: Color32::from_rgb(0xd9, 0x23, 0x44),
            warning: Color32::from_rgb(0x9a, 0x62, 0x00),
            overlay: Color32::from_rgb(0xff, 0xff, 0xff),
            chat: Color32::from_rgb(0xef, 0xea, 0xe2),
            doodle: Color32::from_rgba_unmultiplied(0xb4, 0xa8, 0x98, 56),
            bubble_in: Color32::from_rgb(0xff, 0xff, 0xff),
            bubble_in_border: Color32::from_rgb(0xe2, 0xde, 0xd7),
            bubble_out: Color32::from_rgb(0xd9, 0xfd, 0xd3),
            bubble_out_border: Color32::from_rgb(0xc3, 0xec, 0xbc),
            link: Color32::from_rgb(0x02, 0x7e, 0xb5),
            read: Color32::from_rgb(0x02, 0x7e, 0xb5),
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context, is_mobile: bool) {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let widget_r = CornerRadius::same(if is_mobile { 12 } else { 8 });
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.overlay;
        visuals.window_stroke = Stroke::new(1.0, self.outline_strong);
        visuals.window_corner_radius = CornerRadius::same(if is_mobile { 20 } else { 12 });
        visuals.faint_bg_color = self.surface;
        visuals.extreme_bg_color = self.window;
        visuals.override_text_color = Some(self.text);
        visuals.hyperlink_color = self.link;
        visuals.selection.bg_fill = self.accent_dim;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);

        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.weak_bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.outline);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.secondary);
        visuals.widgets.noninteractive.corner_radius = widget_r;

        visuals.widgets.inactive.bg_fill = self.surface;
        visuals.widgets.inactive.weak_bg_fill = self.surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.outline);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.inactive.corner_radius = widget_r;

        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.weak_bg_fill = self.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.outline_strong);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.hovered.corner_radius = widget_r;

        visuals.widgets.active.bg_fill = self.surface_active;
        visuals.widgets.active.weak_bg_fill = self.surface_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.active.corner_radius = widget_r;

        visuals.widgets.open.bg_fill = self.surface_active;
        visuals.widgets.open.weak_bg_fill = self.surface_active;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.open.corner_radius = widget_r;

        ctx.set_visuals(visuals);
        ctx.global_style_mut(|style| {
            style.animation_time = 0.14;
            style.scroll_animation =
                egui::style::ScrollAnimation::new(1400.0, egui::Rangef::new(0.08, 0.22));
            style.spacing.scroll = egui::style::ScrollStyle::floating();
            if is_mobile {
                style.spacing.interact_size = vec2(44.0, 44.0);
                style.spacing.button_padding = vec2(12.0, 8.0);
                style.spacing.item_spacing = vec2(8.0, 8.0);
                style.spacing.slider_width = 120.0;
                style.spacing.menu_margin = egui::Margin::same(12);
                style.spacing.scroll.bar_width = 4.0;
                style.spacing.scroll.floating_width = 2.0;
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, FontId::proportional(14.5));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Small, FontId::proportional(12.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Monospace, FontId::monospace(13.0));
            } else {
                style.spacing.interact_size = vec2(40.0, 18.0);
                style.spacing.button_padding = vec2(4.0, 1.0);
                style.spacing.item_spacing = vec2(8.0, 3.0);
                style.spacing.slider_width = 100.0;
                style.spacing.scroll.bar_width = 7.0;
                style.spacing.scroll.floating_width = 3.0;
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Small, FontId::proportional(10.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Monospace, FontId::monospace(14.0));
            }
            style.spacing.scroll.kinetic.decay_time = if cfg!(target_os = "android") {
                0.85
            } else {
                0.42
            };
            style.spacing.scroll.kinetic.stop_distance = 1.0;
            style.spacing.scroll.kinetic.rubber_band = !cfg!(target_os = "android");
        });
    }
}

fn scale_rgb(c: Color32, f: f32) -> Color32 {
    let clamp_u8 = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        clamp_u8(c.r() as f32 * f),
        clamp_u8(c.g() as f32 * f),
        clamp_u8(c.b() as f32 * f),
        c.a(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Chats,
    Grid,
    Plus,
    PhoneNumber,
    Monitor,
    Lock,
    Unlock,
    Bell,
    BellOff,
    Download,
    Settings,
    Search,
    SidebarToggle,
    Compose,
    MoreDots,
    Pin,
    Clock,
    CheckDouble,
    CheckSingle,
    FileDoc,
    Play,
    Pause,
    Smiley,
    Mic,
    Send,
    Close,
    Star,
    Shield,
    Sliders,
    Info,
    Users,
    UserPlus,
    PhoneCall,
    VideoCall,
    Refresh,
    ArrowLeft,
    ArrowRight,
    Home,
}

pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.095).clamp(1.25, 2.0), color);
    let thin = Stroke::new((s * 0.075).clamp(1.1, 1.6), color);

    match icon {
        Icon::Chats => {
            let r = Rect::from_center_size(c + vec2(0.0, -s * 0.04), vec2(s * 0.72, s * 0.58));
            painter.rect_stroke(
                r,
                CornerRadius::same((s * 0.16) as u8),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment(
                [
                    pos2(r.left() + s * 0.14, r.bottom()),
                    pos2(r.left() + s * 0.04, r.bottom() + s * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(r.left() + s * 0.04, r.bottom() + s * 0.16),
                    pos2(r.left() + s * 0.28, r.bottom()),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.16, c.y - s * 0.1),
                    pos2(c.x + s * 0.16, c.y - s * 0.1),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.16, c.y + s * 0.05),
                    pos2(c.x + s * 0.06, c.y + s * 0.05),
                ],
                thin,
            );
        }
        Icon::Grid => {
            let cell = s * 0.28;
            let gap = s * 0.12;
            for dx in [-1.0_f32, 1.0] {
                for dy in [-1.0_f32, 1.0] {
                    let center =
                        c + vec2(dx * (cell * 0.5 + gap * 0.5), dy * (cell * 0.5 + gap * 0.5));
                    painter.rect_stroke(
                        Rect::from_center_size(center, vec2(cell, cell)),
                        CornerRadius::same(2),
                        stroke,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        Icon::Plus => {
            let r = s * 0.30;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
        }
        Icon::PhoneNumber => {
            // Minimal keypad / phone-hash glyph
            let r = s * 0.28;
            painter.line_segment(
                [pos2(c.x - r * 0.45, c.y - r), pos2(c.x - r * 0.65, c.y + r)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + r * 0.65, c.y - r), pos2(c.x + r * 0.45, c.y + r)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - r, c.y - r * 0.35), pos2(c.x + r, c.y - r * 0.35)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - r, c.y + r * 0.35), pos2(c.x + r, c.y + r * 0.35)],
                stroke,
            );
        }
        Icon::Monitor => {
            let screen = Rect::from_center_size(c + vec2(0.0, -s * 0.08), vec2(s * 0.76, s * 0.52));
            painter.rect_stroke(screen, CornerRadius::same(3), stroke, StrokeKind::Middle);
            painter.line_segment(
                [pos2(c.x, screen.bottom()), pos2(c.x, c.y + s * 0.34)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.20, c.y + s * 0.34),
                    pos2(c.x + s * 0.20, c.y + s * 0.34),
                ],
                stroke,
            );
            // Small floating indicator dot inside monitor
            painter.circle_filled(screen.center() + vec2(s * 0.16, -s * 0.04), s * 0.08, color);
        }
        Icon::Lock => {
            let body = Rect::from_center_size(c + vec2(0.0, s * 0.14), vec2(s * 0.58, s * 0.44));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Middle);
            let arc_r = s * 0.17;
            let arc_c = pos2(c.x, body.top() - s * 0.02);
            let pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 8.0) * std::f32::consts::PI;
                    pos2(arc_c.x + a.cos() * arc_r, arc_c.y + a.sin() * arc_r)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_filled(body.center(), s * 0.06, color);
        }
        Icon::Unlock => {
            let body = Rect::from_center_size(c + vec2(0.0, s * 0.14), vec2(s * 0.58, s * 0.44));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Middle);
            let arc_r = s * 0.17;
            let arc_c = pos2(c.x, body.top() - s * 0.06);
            let pts: Vec<Pos2> = (0..=6)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 8.0) * std::f32::consts::PI;
                    pos2(arc_c.x + a.cos() * arc_r, arc_c.y + a.sin() * arc_r)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::Bell | Icon::BellOff => {
            let pts = vec![
                pos2(c.x - s * 0.28, c.y + s * 0.18),
                pos2(c.x - s * 0.22, c.y - s * 0.10),
                pos2(c.x - s * 0.12, c.y - s * 0.26),
                pos2(c.x, c.y - s * 0.30),
                pos2(c.x + s * 0.12, c.y - s * 0.26),
                pos2(c.x + s * 0.22, c.y - s * 0.10),
                pos2(c.x + s * 0.28, c.y + s * 0.18),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [
                    pos2(c.x - s * 0.32, c.y + s * 0.18),
                    pos2(c.x + s * 0.32, c.y + s * 0.18),
                ],
                stroke,
            );
            painter.circle_filled(pos2(c.x, c.y + s * 0.30), s * 0.07, color);
            if icon == Icon::BellOff {
                painter.line_segment(
                    [
                        pos2(c.x - s * 0.34, c.y - s * 0.30),
                        pos2(c.x + s * 0.34, c.y + s * 0.32),
                    ],
                    stroke,
                );
            }
        }
        Icon::Download => {
            painter.line_segment(
                [pos2(c.x, c.y - s * 0.30), pos2(c.x, c.y + s * 0.14)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.18, c.y - s * 0.02),
                    pos2(c.x, c.y + s * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.18, c.y - s * 0.02),
                    pos2(c.x, c.y + s * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.30, c.y + s * 0.24),
                    pos2(c.x - s * 0.30, c.y + s * 0.32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.30, c.y + s * 0.32),
                    pos2(c.x + s * 0.30, c.y + s * 0.32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.30, c.y + s * 0.32),
                    pos2(c.x + s * 0.30, c.y + s * 0.24),
                ],
                stroke,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.15, stroke);
            painter.circle_stroke(c, s * 0.29, thin);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = pos2(c.x + a.cos() * s * 0.29, c.y + a.sin() * s * 0.29);
                let p2 = pos2(c.x + a.cos() * s * 0.38, c.y + a.sin() * s * 0.38);
                painter.line_segment([p1, p2], stroke);
            }
        }
        Icon::Search => {
            let lens = c + vec2(-s * 0.07, -s * 0.07);
            let r = s * 0.24;
            painter.circle_stroke(lens, r, stroke);
            painter.line_segment(
                [
                    lens + vec2(r * 0.72, r * 0.72),
                    c + vec2(s * 0.34, s * 0.34),
                ],
                stroke,
            );
        }
        Icon::SidebarToggle => {
            let r = Rect::from_center_size(c, vec2(s * 0.72, s * 0.62));
            painter.rect_stroke(r, CornerRadius::same(3), stroke, StrokeKind::Middle);
            let split = r.left() + r.width() * 0.36;
            painter.line_segment([pos2(split, r.top()), pos2(split, r.bottom())], stroke);
        }
        Icon::Compose => {
            let r = Rect::from_center_size(c + vec2(-s * 0.04, s * 0.04), vec2(s * 0.60, s * 0.60));
            painter.line_segment(
                [pos2(r.left(), r.top()), pos2(r.left(), r.bottom())],
                stroke,
            );
            painter.line_segment(
                [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
                stroke,
            );
            painter.line_segment(
                [pos2(r.right(), r.bottom()), pos2(r.right(), r.center().y)],
                stroke,
            );
            painter.line_segment(
                [pos2(r.left(), r.top()), pos2(r.center().x, r.top())],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.04, c.y + s * 0.04),
                    pos2(c.x + s * 0.32, c.y - s * 0.32),
                ],
                stroke,
            );
        }
        Icon::MoreDots => {
            let r = (s * 0.075).max(1.6);
            painter.circle_filled(c + vec2(-s * 0.24, 0.0), r, color);
            painter.circle_filled(c, r, color);
            painter.circle_filled(c + vec2(s * 0.24, 0.0), r, color);
        }
        Icon::Pin => {
            painter.line_segment(
                [
                    pos2(c.x - s * 0.16, c.y - s * 0.26),
                    pos2(c.x + s * 0.16, c.y - s * 0.26),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.12, c.y - s * 0.26),
                    pos2(c.x - s * 0.20, c.y + s * 0.04),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.12, c.y - s * 0.26),
                    pos2(c.x + s * 0.20, c.y + s * 0.04),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.24, c.y + s * 0.04),
                    pos2(c.x + s * 0.24, c.y + s * 0.04),
                ],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x, c.y + s * 0.04), pos2(c.x, c.y + s * 0.32)],
                stroke,
            );
        }
        Icon::Clock => {
            let r = s * 0.36;
            let clock_stroke = Stroke::new((s * 0.11).clamp(1.1, 1.6), color);
            painter.circle_stroke(c, r, clock_stroke);
            painter.line_segment([c, c + vec2(0.0, -r * 0.56)], clock_stroke);
            painter.line_segment([c, c + vec2(r * 0.44, r * 0.24)], clock_stroke);
        }
        Icon::CheckSingle => {
            let w = rect.width();
            let h = rect.height();
            let tick_stroke = Stroke::new(1.45, color);
            let pts = vec![
                pos2(c.x - w * 0.24, c.y + h * 0.04),
                pos2(c.x - w * 0.05, c.y + h * 0.26),
                pos2(c.x + w * 0.28, c.y - h * 0.24),
            ];
            painter.add(egui::Shape::line(pts, tick_stroke));
        }
        Icon::CheckDouble => {
            let w = rect.width();
            let h = rect.height();
            let tick_stroke = Stroke::new(1.45, color);
            // First checkmark (left)
            let pts1 = vec![
                pos2(c.x - w * 0.44, c.y + h * 0.04),
                pos2(c.x - w * 0.24, c.y + h * 0.28),
                pos2(c.x + w * 0.10, c.y - h * 0.26),
            ];
            painter.add(egui::Shape::line(pts1, tick_stroke));
            // Second checkmark (right, parallel and non-colliding WhatsApp double-tick)
            let pts2 = vec![
                pos2(c.x - w * 0.06, c.y + h * 0.16),
                pos2(c.x + w * 0.06, c.y + h * 0.28),
                pos2(c.x + w * 0.44, c.y - h * 0.26),
            ];
            painter.add(egui::Shape::line(pts2, tick_stroke));
        }
        Icon::FileDoc => {
            let r = Rect::from_center_size(c, vec2(s * 0.56, s * 0.70));
            painter.rect_stroke(r, CornerRadius::same(3), stroke, StrokeKind::Middle);
            painter.line_segment(
                [
                    pos2(r.left() + s * 0.10, c.y - s * 0.10),
                    pos2(r.right() - s * 0.10, c.y - s * 0.10),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(r.left() + s * 0.10, c.y + s * 0.04),
                    pos2(r.right() - s * 0.10, c.y + s * 0.04),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(r.left() + s * 0.10, c.y + s * 0.18),
                    pos2(r.center().x + s * 0.04, c.y + s * 0.18),
                ],
                thin,
            );
        }
        Icon::Play => {
            let pts = vec![
                pos2(c.x - s * 0.18, c.y - s * 0.24),
                pos2(c.x + s * 0.26, c.y),
                pos2(c.x - s * 0.18, c.y + s * 0.24),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let w = s * 0.14;
            let h = s * 0.46;
            painter.rect_filled(
                Rect::from_center_size(c + vec2(-s * 0.14, 0.0), vec2(w, h)),
                CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(c + vec2(s * 0.14, 0.0), vec2(w, h)),
                CornerRadius::same(1),
                color,
            );
        }
        Icon::Smiley => {
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.circle_filled(c + vec2(-s * 0.12, -s * 0.08), s * 0.05, color);
            painter.circle_filled(c + vec2(s * 0.12, -s * 0.08), s * 0.05, color);
            let pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = 0.2 + (i as f32 / 8.0) * (std::f32::consts::PI - 0.4);
                    pos2(
                        c.x + a.cos() * s * 0.16,
                        c.y + s * 0.02 + a.sin() * s * 0.14,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(pts, thin));
        }
        Icon::Mic => {
            let capsule =
                Rect::from_center_size(c + vec2(0.0, -s * 0.10), vec2(s * 0.26, s * 0.40));
            painter.rect_stroke(
                capsule,
                CornerRadius::same((s * 0.13) as u8),
                stroke,
                StrokeKind::Middle,
            );
            let pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = (i as f32 / 8.0) * std::f32::consts::PI;
                    pos2(
                        c.x + a.cos() * s * 0.24,
                        c.y - s * 0.02 + a.sin() * s * 0.24,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [pos2(c.x, c.y + s * 0.22), pos2(c.x, c.y + s * 0.36)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.16, c.y + s * 0.36),
                    pos2(c.x + s * 0.16, c.y + s * 0.36),
                ],
                stroke,
            );
        }
        Icon::Send => {
            let pts = vec![
                pos2(c.x - s * 0.30, c.y - s * 0.26),
                pos2(c.x + s * 0.34, c.y),
                pos2(c.x - s * 0.30, c.y + s * 0.26),
                pos2(c.x - s * 0.16, c.y),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Close => {
            let r = s * 0.24;
            painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([pos2(c.x + r, c.y - r), pos2(c.x - r, c.y + r)], stroke);
        }
        Icon::Star => {
            let mut pts = Vec::with_capacity(11);
            for i in 0..=10 {
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                let rad = if i % 2 == 0 { s * 0.34 } else { s * 0.15 };
                pts.push(pos2(c.x + a.cos() * rad, c.y + a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::Shield => {
            let pts = vec![
                pos2(c.x, c.y - s * 0.34),
                pos2(c.x + s * 0.28, c.y - s * 0.20),
                pos2(c.x + s * 0.24, c.y + s * 0.10),
                pos2(c.x, c.y + s * 0.34),
                pos2(c.x - s * 0.24, c.y + s * 0.10),
                pos2(c.x - s * 0.28, c.y - s * 0.20),
                pos2(c.x, c.y - s * 0.34),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::Sliders => {
            for (dy, knob) in [(-0.22_f32, -0.10_f32), (0.0, 0.14), (0.22, -0.04)] {
                let y = c.y + dy * s;
                painter.line_segment([pos2(c.x - s * 0.32, y), pos2(c.x + s * 0.32, y)], thin);
                painter.circle_filled(pos2(c.x + knob * s, y), s * 0.08, color);
            }
        }
        Icon::Info => {
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.circle_filled(c + vec2(0.0, -s * 0.14), s * 0.055, color);
            painter.line_segment(
                [pos2(c.x, c.y - s * 0.02), pos2(c.x, c.y + s * 0.18)],
                stroke,
            );
        }
        Icon::Users => {
            painter.circle_stroke(c + vec2(-s * 0.10, -s * 0.14), s * 0.14, stroke);
            let pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 8.0) * std::f32::consts::PI;
                    pos2(
                        c.x - s * 0.10 + a.cos() * s * 0.24,
                        c.y + s * 0.28 + a.sin() * s * 0.18,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_stroke(c + vec2(s * 0.18, -s * 0.12), s * 0.10, thin);
        }
        Icon::UserPlus => {
            // ZapZap's "add account" user+ icon (below account icons in picture-1)
            painter.circle_stroke(c + vec2(-s * 0.12, -s * 0.15), s * 0.14, stroke);
            let pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 8.0) * std::f32::consts::PI;
                    pos2(
                        c.x - s * 0.12 + a.cos() * s * 0.24,
                        c.y + s * 0.28 + a.sin() * s * 0.17,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            let px = c.x + s * 0.24;
            let py = c.y + s * 0.04;
            painter.line_segment([pos2(px - s * 0.11, py), pos2(px + s * 0.11, py)], stroke);
            painter.line_segment([pos2(px, py - s * 0.11), pos2(px, py + s * 0.11)], stroke);
        }
        Icon::PhoneCall => {
            // ZapFast's crisp phone handset outline
            let pts = vec![
                pos2(c.x - s * 0.26, c.y - s * 0.24),
                pos2(c.x - s * 0.10, c.y - s * 0.28),
                pos2(c.x - s * 0.04, c.y - s * 0.10),
                pos2(c.x - s * 0.12, c.y - s * 0.02),
                pos2(c.x + s * 0.02, c.y + s * 0.12),
                pos2(c.x + s * 0.10, c.y + s * 0.04),
                pos2(c.x + s * 0.28, c.y + s * 0.10),
                pos2(c.x + s * 0.24, c.y + s * 0.26),
                pos2(c.x + s * 0.08, c.y + s * 0.28),
                pos2(c.x - s * 0.14, c.y + s * 0.14),
                pos2(c.x - s * 0.28, c.y - s * 0.08),
                pos2(c.x - s * 0.26, c.y - s * 0.24),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::VideoCall => {
            // ZapFast's crisp video camera outline
            let body = Rect::from_center_size(c + vec2(-s * 0.10, 0.0), vec2(s * 0.48, s * 0.40));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Middle);
            let lens = vec![
                pos2(body.right(), c.y - s * 0.08),
                pos2(c.x + s * 0.34, c.y - s * 0.18),
                pos2(c.x + s * 0.34, c.y + s * 0.18),
                pos2(body.right(), c.y + s * 0.08),
            ];
            painter.add(egui::Shape::line(lens, stroke));
        }
        Icon::Refresh => {
            let r = s * 0.28;
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = 0.4 + (i as f32 / 12.0) * (std::f32::consts::TAU - 1.1);
                    pos2(c.x + a.cos() * r, c.y + a.sin() * r)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [
                    pos2(c.x + r * 0.9, c.y - r * 0.55),
                    pos2(c.x + r * 0.9, c.y - r * 0.05),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + r * 0.9, c.y - r * 0.05),
                    pos2(c.x + r * 0.42, c.y - r * 0.05),
                ],
                stroke,
            );
        }
        Icon::ArrowLeft => {
            painter.line_segment(
                [pos2(c.x + s * 0.24, c.y), pos2(c.x - s * 0.22, c.y)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.02, c.y - s * 0.22),
                    pos2(c.x - s * 0.24, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.02, c.y + s * 0.22),
                    pos2(c.x - s * 0.24, c.y),
                ],
                stroke,
            );
        }
        Icon::ArrowRight => {
            painter.line_segment(
                [pos2(c.x - s * 0.24, c.y), pos2(c.x + s * 0.22, c.y)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.02, c.y - s * 0.22),
                    pos2(c.x + s * 0.24, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.02, c.y + s * 0.22),
                    pos2(c.x + s * 0.24, c.y),
                ],
                stroke,
            );
        }
        Icon::Home => {
            let roof = vec![
                pos2(c.x - s * 0.30, c.y - s * 0.02),
                pos2(c.x, c.y - s * 0.30),
                pos2(c.x + s * 0.30, c.y - s * 0.02),
            ];
            painter.add(egui::Shape::line(roof, stroke));
            let walls = vec![
                pos2(c.x - s * 0.22, c.y - s * 0.04),
                pos2(c.x - s * 0.22, c.y + s * 0.26),
                pos2(c.x + s * 0.22, c.y + s * 0.26),
                pos2(c.x + s * 0.22, c.y - s * 0.04),
            ];
            painter.add(egui::Shape::line(walls, stroke));
        }
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Records a click timestamp in egui temp memory and returns `(0.0..=1.0)` progress
/// for a crisp 240ms click ripple animation, or `None` when idle.
pub fn click_ripple(ctx: &egui::Context, id: egui::Id, clicked: bool) -> Option<f32> {
    let now = ctx.input(|i| i.time);
    let key = id.with("click-ripple-ts");
    if clicked {
        ctx.data_mut(|d| d.insert_temp(key, now));
    }
    let started: f64 = ctx.data(|d| d.get_temp(key))?;
    let elapsed = (now - started) as f32;
    const DUR: f32 = 0.24;
    if (0.0..DUR).contains(&elapsed) {
        ctx.request_repaint();
        Some((elapsed / DUR).clamp(0.0, 1.0))
    } else {
        ctx.data_mut(|d| d.remove_temp::<f64>(key));
        None
    }
}

pub fn icon_button(
    ui: &mut Ui,
    palette: &Palette,
    icon: Icon,
    size: f32,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let hover_t =
            ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.13);
        let active_t = ctx.animate_bool_with_time(response.id.with("active"), active, 0.16);
        let press_t = ctx.animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let ripple = click_ripple(ctx, response.id, response.clicked());

        let base_bg = lerp_color(Color32::TRANSPARENT, palette.surface_hover, hover_t);
        let bg = lerp_color(base_bg, palette.surface_active, active_t);
        let draw_rect = rect.shrink(press_t * 1.8);
        if bg.a() > 0 {
            ui.painter()
                .rect_filled(draw_rect, CornerRadius::same(9), bg);
        }

        // Expanding emerald click ripple ring
        if let Some(rt) = ripple {
            let ease = 1.0 - (1.0 - rt).powi(3);
            let alpha = ((1.0 - ease) * 140.0) as u8;
            let ring_col = Color32::from_rgba_unmultiplied(
                palette.accent.r(),
                palette.accent.g(),
                palette.accent.b(),
                alpha,
            );
            let ring_r = rect.shrink((1.0 - ease) * 4.0);
            ui.painter().rect_stroke(
                ring_r,
                CornerRadius::same(9),
                Stroke::new(1.5, ring_col),
                StrokeKind::Inside,
            );
        }

        let base_fg = lerp_color(palette.secondary, palette.text, hover_t);
        let fg = lerp_color(base_fg, palette.accent, active_t);
        paint_icon(ui.painter(), draw_rect.shrink(size * 0.24), icon, fg);
    }
    if cfg!(target_os = "android") {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// Paints a tasteful geometric avatar circle (inspired by ZapFast's crisp round avatars)
/// using neutral procedural art + initials.
pub fn paint_avatar(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    seed: u32,
    initials: &str,
    grayscale: bool,
) {
    let palettes: &[(Color32, Color32, Color32)] = &[
        (
            Color32::from_rgb(0x88, 0x4d, 0x9b),
            Color32::from_rgb(0xc6, 0x79, 0xd4),
            Color32::from_rgb(0x3a, 0x1c, 0x4a),
        ),
        (
            Color32::from_rgb(0x1f, 0x73, 0x80),
            Color32::from_rgb(0x52, 0xb7, 0xc4),
            Color32::from_rgb(0x0f, 0x3a, 0x45),
        ),
        (
            Color32::from_rgb(0xb8, 0x6b, 0x3d),
            Color32::from_rgb(0xe8, 0xa8, 0x6b),
            Color32::from_rgb(0x5a, 0x2e, 0x1c),
        ),
        (
            Color32::from_rgb(0x2d, 0x7a, 0x57),
            Color32::from_rgb(0x63, 0xc4, 0x93),
            Color32::from_rgb(0x14, 0x3e, 0x2b),
        ),
        (
            Color32::from_rgb(0x3b, 0x5c, 0x9e),
            Color32::from_rgb(0x78, 0x9e, 0xe0),
            Color32::from_rgb(0x1c, 0x2e, 0x54),
        ),
        (
            Color32::from_rgb(0x96, 0x41, 0x5c),
            Color32::from_rgb(0xd4, 0x77, 0x94),
            Color32::from_rgb(0x4a, 0x1b, 0x2c),
        ),
        (
            Color32::from_rgb(0x5e, 0x7d, 0x3b),
            Color32::from_rgb(0x9a, 0xc2, 0x6b),
            Color32::from_rgb(0x2c, 0x40, 0x1a),
        ),
    ];
    let (mut bg, mut accent, mut dark_shape) = palettes[(seed as usize) % palettes.len()];
    if grayscale {
        bg = Color32::from_rgb(0x30, 0x38, 0x3e);
        accent = Color32::from_rgb(0x4c, 0x56, 0x5e);
        dark_shape = Color32::from_rgb(0x1d, 0x23, 0x28);
    }

    painter.circle_filled(center, radius, bg);
    // Subtle decorative geometric accent inside the circle
    match seed % 3 {
        0 => {
            painter.circle_filled(
                center + vec2(radius * 0.25, -radius * 0.26),
                radius * 0.36,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150),
            );
            painter.circle_filled(
                center + vec2(-radius * 0.20, radius * 0.42),
                radius * 0.45,
                Color32::from_rgba_unmultiplied(
                    dark_shape.r(),
                    dark_shape.g(),
                    dark_shape.b(),
                    165,
                ),
            );
        }
        1 => {
            painter.circle_filled(
                center + vec2(-radius * 0.28, -radius * 0.24),
                radius * 0.42,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 140),
            );
            painter.circle_filled(
                center + vec2(radius * 0.30, radius * 0.32),
                radius * 0.36,
                Color32::from_rgba_unmultiplied(
                    dark_shape.r(),
                    dark_shape.g(),
                    dark_shape.b(),
                    160,
                ),
            );
        }
        _ => {
            painter.circle_stroke(
                center + vec2(0.0, radius * 0.12),
                radius * 0.52,
                Stroke::new(
                    radius * 0.16,
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 120),
                ),
            );
        }
    }

    // Crisp dark scrim ring + clean monogram
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 75)),
    );
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initials,
        FontId::proportional(radius * 0.78),
        Color32::from_rgb(0xf4, 0xf8, 0xfa),
    );
}

/// Paints the signature faceted **Obsidian Chat** volcanic crystal chat-gem badge.
/// Tinted subtly by each account's accent color so Personal, Work, etc. stay unmistakable.
pub fn paint_zap_account_badge(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    enabled: bool,
) {
    let accent = if enabled {
        color
    } else {
        Color32::from_rgb(0x45, 0x4f, 0x56)
    };
    let rim_col = if enabled {
        lerp_color(accent, Color32::from_rgb(0xff, 0xc2, 0xc8), 0.35)
    } else {
        Color32::from_rgb(0x70, 0x76, 0x7d)
    };
    let dark_obsidian = Color32::from_rgb(0x09, 0x09, 0x0b);
    let facet_top_l = lerp_color(Color32::from_rgb(0x22, 0x19, 0x1d), accent, 0.14);
    let facet_top_r = lerp_color(Color32::from_rgb(0x16, 0x11, 0x14), accent, 0.10);
    let facet_bot_r = lerp_color(Color32::from_rgb(0x1c, 0x0b, 0x0e), accent, 0.22);
    let core_hi = lerp_color(accent, Color32::WHITE, 0.42);
    let core_dark = lerp_color(accent, Color32::from_rgb(0x14, 0x03, 0x06), 0.55);

    // Outer hexagonal obsidian crystal vertices (chat gem silhouette)
    let p_top = center + vec2(0.0, -radius * 1.00);
    let p_tr = center + vec2(radius * 0.86, -radius * 0.48);
    let p_br = center + vec2(radius * 0.86, radius * 0.44);
    let p_bot = center + vec2(0.0, radius * 0.92);
    let p_bl_in = center + vec2(-radius * 0.40, radius * 0.72);
    let p_tail = center + vec2(-radius * 0.88, radius * 0.96);
    let p_bl = center + vec2(-radius * 0.86, radius * 0.44);
    let p_tl = center + vec2(-radius * 0.86, -radius * 0.48);

    // Chat tail crystal shard (bottom-left)
    painter.add(egui::Shape::convex_polygon(
        vec![p_tail, p_bl, p_bl_in],
        accent,
        Stroke::new((radius * 0.08).clamp(1.0, 1.8), rim_col),
    ));

    // Main obsidian hex crystal body
    painter.add(egui::Shape::convex_polygon(
        vec![p_top, p_tr, p_br, p_bot, p_bl, p_tl],
        dark_obsidian,
        Stroke::new((radius * 0.11).clamp(1.2, 2.4), rim_col),
    ));

    // Faceted obsidian planes
    painter.add(egui::Shape::convex_polygon(
        vec![p_top, center, p_tl],
        facet_top_l,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![p_top, p_tr, center],
        facet_top_r,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![p_tr, p_br, p_bot, center],
        facet_bot_r,
        Stroke::NONE,
    ));

    // Luminous inner obsidian crystal core
    let c_top = center + vec2(0.0, -radius * 0.56);
    let c_tr = center + vec2(radius * 0.44, -radius * 0.22);
    let c_br = center + vec2(radius * 0.30, radius * 0.34);
    let c_bot = center + vec2(0.0, radius * 0.52);
    let c_bl = center + vec2(-radius * 0.30, radius * 0.34);
    let c_tl = center + vec2(-radius * 0.44, -radius * 0.22);

    painter.add(egui::Shape::convex_polygon(
        vec![c_top, c_tr, c_br, c_bot, c_bl, c_tl],
        accent,
        Stroke::new((radius * 0.06).clamp(0.8, 1.4), core_hi),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![c_top, c_tr, center],
        core_hi,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![center, c_br, c_bot],
        core_dark,
        Stroke::NONE,
    ));

    let ridge = Stroke::new((radius * 0.05).clamp(0.7, 1.2), rim_col);
    painter.line_segment([p_top, c_top], ridge);

    // Three crisp luminous message dots inside the crystal core ("Obsidian Messages")
    let dot_r = (radius * 0.105).clamp(1.25, 4.4);
    let dot_dx = radius * 0.24;
    let dot_y = center.y - radius * 0.02;
    let dot_col = if enabled {
        Color32::from_rgb(0xee, 0xff, 0xfa)
    } else {
        Color32::from_rgb(0xb8, 0xc2, 0xca)
    };
    let dot_shadow = Color32::from_rgba_unmultiplied(0x04, 0x16, 0x18, 130);
    for dx in [-dot_dx, 0.0, dot_dx] {
        let p = pos2(center.x + dx, dot_y);
        painter.circle_filled(p + vec2(0.0, dot_r * 0.22), dot_r * 1.08, dot_shadow);
        painter.circle_filled(p, dot_r, dot_col);
    }
}

/// Builds a crisp 128×128 RGBA faceted Obsidian Messages crystal gem icon for OS windows/taskbars.
pub fn window_icon_data() -> egui::IconData {
    let size = 128u32;
    let rgba = render_obsidian_gem_rgba(size, false);
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Renders the faceted **Obsidian Messages** crystal chat-gem icon into a 4×4 supersampled
/// anti-aliased RGBA buffer — shared identically by the OS taskbar/window icon, the Linux
/// desktop icon, and the desktop status-bar system tray icon.
pub fn render_obsidian_gem_rgba(size: u32, has_unread: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s * 0.50;
    let cy = s * 0.48;
    let r = s * 0.45;

    let point_in_poly = |px: f32, py: f32, poly: &[(f32, f32)]| -> bool {
        let mut inside = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi + 1e-6) + xi) {
                inside = !inside;
            }
            j = i;
        }
        inside
    };

    // Frameless faceted hexagonal obsidian crystal with unmistakable bottom-left speech-bubble tail
    let outer = [
        (cx, cy - r * 0.98),
        (cx + r * 0.86, cy - r * 0.46),
        (cx + r * 0.86, cy + r * 0.44),
        (cx, cy + r * 0.90),
        (cx - r * 0.42, cy + r * 0.70),
        (cx - r * 0.90, cy + r * 0.98),
        (cx - r * 0.74, cy + r * 0.48),
        (cx - r * 0.86, cy + r * 0.40),
        (cx - r * 0.86, cy - r * 0.46),
    ];
    let inner_body = [
        (cx, cy - r * 0.85),
        (cx + r * 0.74, cy - r * 0.39),
        (cx + r * 0.74, cy + r * 0.37),
        (cx, cy + r * 0.77),
        (cx - r * 0.74, cy + r * 0.37),
        (cx - r * 0.74, cy - r * 0.39),
    ];
    let tail_shard = [
        (cx - r * 0.44, cy + r * 0.62),
        (cx - r * 0.80, cy + r * 0.88),
        (cx - r * 0.67, cy + r * 0.44),
    ];
    let core = [
        (cx, cy - r * 0.56),
        (cx + r * 0.46, cy - r * 0.20),
        (cx + r * 0.34, cy + r * 0.34),
        (cx, cy + r * 0.52),
        (cx - r * 0.34, cy + r * 0.34),
        (cx - r * 0.46, cy - r * 0.20),
    ];
    let core_inner = [
        (cx, cy - r * 0.49),
        (cx + r * 0.40, cy - r * 0.17),
        (cx + r * 0.29, cy + r * 0.29),
        (cx, cy + r * 0.45),
        (cx - r * 0.29, cy + r * 0.29),
        (cx - r * 0.40, cy - r * 0.17),
    ];

    let dot_r = r * 0.102;
    let dot_dx = r * 0.225;
    let dot_y = cy - r * 0.02;
    let dots = [(cx - dot_dx, dot_y), (cx, dot_y), (cx + dot_dx, dot_y)];

    // Unread notification pip (top-right, with dark obsidian separation ring)
    let ux = s * 0.80;
    let uy = s * 0.20;
    let ur_ring = s * 0.21;
    let ur_fill = s * 0.155;

    // 4×4 supersampling for silky anti-aliased crystal edges at all sizes (32px, 64px, 128px)
    const SS: usize = 4;
    let inv_ss = 1.0 / (SS as f32);
    let sample_at = |px: f32, py: f32| -> [f32; 4] {
        if has_unread {
            let d = ((px - ux).powi(2) + (py - uy).powi(2)).sqrt();
            if d <= ur_fill {
                return [0xff as f32, 0x3b as f32, 0x4e as f32, 255.0];
            } else if d <= ur_ring {
                return [0x09 as f32, 0x09 as f32, 0x0b as f32, 255.0];
            }
        }
        if !point_in_poly(px, py, &outer) {
            return [0.0, 0.0, 0.0, 0.0];
        }
        // Check 3 luminous message dots inside the crimson core
        for &(dx, dy) in &dots {
            let d2 = (px - dx).powi(2) + (py - dy).powi(2);
            if d2 <= dot_r * dot_r {
                return [0xff as f32, 0xf5 as f32, 0xf6 as f32, 255.0];
            }
            // Subtle shadow under each dot for crisp pop
            let ds2 = (px - dx).powi(2) + (py - (dy + dot_r * 0.28)).powi(2);
            if ds2 <= (dot_r * 1.12).powi(2) {
                return [0x45 as f32, 0x05 as f32, 0x0d as f32, 255.0];
            }
        }
        if point_in_poly(px, py, &core) {
            if !point_in_poly(px, py, &core_inner) {
                // Bright crimson crystal core rim
                return [0xff as f32, 0x8a as f32, 0x95 as f32, 255.0];
            }
            if py < cy && px >= cx {
                return [0xff as f32, 0x4b as f32, 0x5c as f32, 255.0];
            } else if py >= cy && px >= cx {
                return [0x7a as f32, 0x08 as f32, 0x14 as f32, 255.0];
            } else if py < cy {
                return [0xe5 as f32, 0x19 as f32, 0x2b as f32, 255.0];
            } else {
                return [0xb8 as f32, 0x0e as f32, 0x1f as f32, 255.0];
            }
        }
        if point_in_poly(px, py, &inner_body) {
            // Subtle vertical top crystal ridge line
            if py < cy - r * 0.54 && (px - cx).abs() < (r * 0.035).max(0.55) {
                return [0xff as f32, 0x7a as f32, 0x86 as f32, 255.0];
            }
            if py < cy && px < cx {
                return [0x22 as f32, 0x19 as f32, 0x1d as f32, 255.0];
            } else if py < cy {
                return [0x16 as f32, 0x11 as f32, 0x14 as f32, 255.0];
            } else if px >= cx {
                return [0x20 as f32, 0x0b as f32, 0x0e as f32, 255.0];
            } else {
                return [0x09 as f32, 0x09 as f32, 0x0b as f32, 255.0];
            }
        }
        if point_in_poly(px, py, &tail_shard) {
            return [0xe5 as f32, 0x19 as f32, 0x2b as f32, 255.0];
        }
        // Luminous outer crystal rim gradient (bright crimson-rose top -> deep ruby bottom)
        let t = ((py - (cy - r)) / (2.0 * r)).clamp(0.0, 1.0);
        let rr = 0xff as f32 * (1.0 - t) + 0x9e as f32 * t;
        let gg = 0x66 as f32 * (1.0 - t) + 0x0b as f32 * t;
        let bb = 0x75 as f32 * (1.0 - t) + 0x1a as f32 * t;
        [rr, gg, bb, 255.0]
    };

    for y in 0..size {
        for x in 0..size {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;
            for sy in 0..SS {
                let py = y as f32 + (sy as f32 + 0.5) * inv_ss;
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) * inv_ss;
                    let c = sample_at(px, py);
                    let a = c[3] / 255.0;
                    acc_r += c[0] * a;
                    acc_g += c[1] * a;
                    acc_b += c[2] * a;
                    acc_a += c[3];
                }
            }
            let samples = (SS * SS) as f32;
            let avg_a = acc_a / samples;
            let idx = ((y * size + x) * 4) as usize;
            if avg_a > 0.5 {
                let norm = avg_a / 255.0 * samples;
                rgba[idx] = (acc_r / norm).clamp(0.0, 255.0).round() as u8;
                rgba[idx + 1] = (acc_g / norm).clamp(0.0, 255.0).round() as u8;
                rgba[idx + 2] = (acc_b / norm).clamp(0.0, 255.0).round() as u8;
                rgba[idx + 3] = avg_a.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    rgba
}

/// Paints a crisp vector Microsoft Teams account badge for the left rail and Teams workspace.
pub fn paint_teams_account_badge(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    enabled: bool,
) {
    let base_col = if enabled {
        color
    } else {
        Color32::from_rgb(0x45, 0x4f, 0x56)
    };
    let lighter_col = if enabled {
        lerp_color(base_col, Color32::from_rgb(0x9b, 0x9e, 0xff), 0.34)
    } else {
        Color32::from_rgb(0x63, 0x6d, 0x76)
    };
    let fg_col = if enabled {
        Color32::from_rgb(0xf4, 0xf6, 0xfa)
    } else {
        Color32::from_rgb(0xa2, 0xab, 0xb4)
    };

    // Secondary person silhouette tucked to the right
    let head_r = radius * 0.28;
    let head_c = center + vec2(radius * 0.44, -radius * 0.34);
    painter.circle_filled(head_c, head_r, lighter_col);
    let body_rect = Rect::from_min_max(
        center + vec2(radius * 0.10, -radius * 0.02),
        center + vec2(radius * 0.88, radius * 0.72),
    );
    painter.rect_filled(
        body_rect,
        CornerRadius::same((radius * 0.32).round() as u8),
        lighter_col,
    );

    // Primary rounded square 'T' tile shifted slightly left
    let tile_rect = Rect::from_center_size(
        center + vec2(-radius * 0.14, 0.0),
        vec2(radius * 1.42, radius * 1.42),
    );
    let tile_r = (radius * 0.30).round() as u8;
    painter.rect_filled(tile_rect, CornerRadius::same(tile_r), base_col);
    painter.rect_stroke(
        tile_rect,
        CornerRadius::same(tile_r),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
        StrokeKind::Inside,
    );

    // Bold vector 'T' glyph inside the tile
    let stroke_w = (radius * 0.22).clamp(1.8, 4.2);
    let top_y = tile_rect.center().y - radius * 0.26;
    let bot_y = tile_rect.center().y + radius * 0.38;
    let half_bar = radius * 0.36;
    painter.line_segment(
        [
            pos2(tile_rect.center().x - half_bar, top_y),
            pos2(tile_rect.center().x + half_bar, top_y),
        ],
        Stroke::new(stroke_w, fg_col),
    );
    painter.line_segment(
        [
            pos2(tile_rect.center().x, top_y),
            pos2(tile_rect.center().x, bot_y),
        ],
        Stroke::new(stroke_w, fg_col),
    );
}

/// Paints a crisp custom vector badge for any supported messaging service.
pub fn paint_provider_badge(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    provider: crate::model::AccountProvider,
    color: Color32,
    enabled: bool,
) {
    use crate::model::AccountProvider;
    match provider {
        AccountProvider::WhatsApp => {
            paint_zap_account_badge(painter, center, radius, color, enabled);
        }
        AccountProvider::Teams => {
            paint_teams_account_badge(painter, center, radius, color, enabled);
        }
        _ => {
            let main_col = if enabled {
                color
            } else {
                Color32::from_rgb(0x45, 0x4f, 0x56)
            };
            let fg = if enabled {
                Color32::from_rgb(0xf6, 0xf8, 0xfb)
            } else {
                Color32::from_rgb(0xa4, 0xad, 0xb5)
            };
            let sw = (radius * 0.14).clamp(1.3, 2.4);

            match provider {
                AccountProvider::Telegram => {
                    painter.circle_filled(center, radius, main_col);
                    // Crisp paper-plane silhouette
                    let plane = vec![
                        center + vec2(-radius * 0.54, radius * 0.02),
                        center + vec2(radius * 0.48, -radius * 0.44),
                        center + vec2(radius * 0.24, radius * 0.46),
                        center + vec2(-radius * 0.08, radius * 0.16),
                    ];
                    painter.add(egui::Shape::convex_polygon(plane, fg, Stroke::NONE));
                    painter.line_segment(
                        [
                            center + vec2(-radius * 0.10, radius * 0.15),
                            center + vec2(radius * 0.36, -radius * 0.30),
                        ],
                        Stroke::new((radius * 0.10).max(1.1), main_col),
                    );
                }
                AccountProvider::Discord => {
                    let tile = Rect::from_center_size(center, vec2(radius * 1.9, radius * 1.9));
                    painter.rect_filled(
                        tile,
                        CornerRadius::same((radius * 0.52).round() as u8),
                        main_col,
                    );
                    // Stylized visor silhouette + twin eyes
                    let visor = Rect::from_center_size(
                        center + vec2(0.0, radius * 0.04),
                        vec2(radius * 1.24, radius * 0.84),
                    );
                    painter.rect_filled(
                        visor,
                        CornerRadius::same((radius * 0.34).round() as u8),
                        fg,
                    );
                    painter.circle_filled(
                        center + vec2(-radius * 0.26, radius * 0.06),
                        radius * 0.16,
                        main_col,
                    );
                    painter.circle_filled(
                        center + vec2(radius * 0.26, radius * 0.06),
                        radius * 0.16,
                        main_col,
                    );
                }
                AccountProvider::Slack => {
                    let tile = Rect::from_center_size(center, vec2(radius * 1.9, radius * 1.9));
                    painter.rect_filled(
                        tile,
                        CornerRadius::same((radius * 0.48).round() as u8),
                        main_col,
                    );
                    // Clean '#' grid mark in crisp white
                    let off = radius * 0.22;
                    let span = radius * 0.48;
                    let stroke = Stroke::new((radius * 0.16).clamp(1.4, 2.8), fg);
                    painter.line_segment(
                        [center + vec2(-off, -span), center + vec2(-off, span)],
                        stroke,
                    );
                    painter.line_segment(
                        [center + vec2(off, -span), center + vec2(off, span)],
                        stroke,
                    );
                    painter.line_segment(
                        [center + vec2(-span, -off), center + vec2(span, -off)],
                        stroke,
                    );
                    painter.line_segment(
                        [center + vec2(-span, off), center + vec2(span, off)],
                        stroke,
                    );
                }
                AccountProvider::Messenger => {
                    painter.circle_filled(center, radius, main_col);
                    let tail = vec![
                        center + vec2(-radius * 0.72, radius * 0.88),
                        center + vec2(-radius * 0.56, radius * 0.34),
                        center + vec2(-radius * 0.16, radius * 0.72),
                    ];
                    painter.add(egui::Shape::convex_polygon(tail, main_col, Stroke::NONE));
                    let bolt = vec![
                        center + vec2(-radius * 0.46, radius * 0.16),
                        center + vec2(-radius * 0.04, -radius * 0.28),
                        center + vec2(radius * 0.10, radius * 0.02),
                        center + vec2(radius * 0.46, -radius * 0.18),
                    ];
                    painter.add(egui::Shape::line(
                        bolt,
                        Stroke::new((radius * 0.19).clamp(1.6, 3.0), fg),
                    ));
                }
                AccountProvider::Instagram => {
                    let tile = Rect::from_center_size(center, vec2(radius * 1.9, radius * 1.9));
                    painter.rect_filled(
                        tile,
                        CornerRadius::same((radius * 0.52).round() as u8),
                        main_col,
                    );
                    let inner = Rect::from_center_size(center, vec2(radius * 1.16, radius * 1.16));
                    painter.rect_stroke(
                        inner,
                        CornerRadius::same((radius * 0.30).round() as u8),
                        Stroke::new(sw, fg),
                        StrokeKind::Inside,
                    );
                    painter.circle_stroke(center, radius * 0.28, Stroke::new(sw, fg));
                    painter.circle_filled(
                        center + vec2(radius * 0.34, -radius * 0.34),
                        (radius * 0.09).max(1.2),
                        fg,
                    );
                }
                AccountProvider::GoogleMessages => {
                    painter.circle_filled(center, radius, main_col);
                    let bubble = Rect::from_center_size(
                        center + vec2(0.0, -radius * 0.04),
                        vec2(radius * 1.12, radius * 0.82),
                    );
                    painter.rect_filled(
                        bubble,
                        CornerRadius::same((radius * 0.26).round() as u8),
                        fg,
                    );
                    let line_s = Stroke::new((radius * 0.10).max(1.1), main_col);
                    painter.line_segment(
                        [
                            center + vec2(-radius * 0.32, -radius * 0.14),
                            center + vec2(radius * 0.32, -radius * 0.14),
                        ],
                        line_s,
                    );
                    painter.line_segment(
                        [
                            center + vec2(-radius * 0.32, radius * 0.08),
                            center + vec2(radius * 0.16, radius * 0.08),
                        ],
                        line_s,
                    );
                }
                AccountProvider::AppleMessages => {
                    let tile = Rect::from_center_size(center, vec2(radius * 1.9, radius * 1.9));
                    painter.rect_filled(
                        tile,
                        CornerRadius::same((radius * 0.52).round() as u8),
                        main_col,
                    );
                    // Classic rounded iMessage speech bubble with bottom-left tail
                    let bubble = Rect::from_center_size(
                        center + vec2(0.0, -radius * 0.06),
                        vec2(radius * 1.24, radius * 0.94),
                    );
                    painter.rect_filled(
                        bubble,
                        CornerRadius::same((radius * 0.44).round() as u8),
                        fg,
                    );
                    let tail = vec![
                        center + vec2(-radius * 0.48, radius * 0.52),
                        center + vec2(-radius * 0.34, radius * 0.14),
                        center + vec2(-radius * 0.04, radius * 0.34),
                    ];
                    painter.add(egui::Shape::convex_polygon(tail, fg, Stroke::NONE));
                }
                AccountProvider::GoogleChat => {
                    painter.circle_filled(center, radius, main_col);
                    let back_r = Rect::from_center_size(
                        center + vec2(-radius * 0.10, -radius * 0.14),
                        vec2(radius * 0.88, radius * 0.62),
                    );
                    let front_r = Rect::from_center_size(
                        center + vec2(radius * 0.10, radius * 0.12),
                        vec2(radius * 0.88, radius * 0.62),
                    );
                    painter.rect_filled(
                        back_r,
                        CornerRadius::same((radius * 0.18).round() as u8),
                        fg,
                    );
                    painter.rect_stroke(
                        front_r,
                        CornerRadius::same((radius * 0.18).round() as u8),
                        Stroke::new(sw, main_col),
                        StrokeKind::Outside,
                    );
                    painter.rect_filled(
                        front_r,
                        CornerRadius::same((radius * 0.18).round() as u8),
                        fg,
                    );
                }
                AccountProvider::Element => {
                    painter.circle_filled(center, radius, main_col);
                    let arc_s = Stroke::new((sw * 1.1).max(1.4), fg);
                    painter.circle_stroke(center, radius * 0.44, arc_s);
                    painter.circle_filled(center, (radius * 0.16).max(1.6), fg);
                }
                AccountProvider::CustomWeb => {
                    let tile = Rect::from_center_size(center, vec2(radius * 1.9, radius * 1.9));
                    painter.rect_filled(
                        tile,
                        CornerRadius::same((radius * 0.48).round() as u8),
                        main_col,
                    );
                    let gr = radius * 0.56;
                    painter.circle_stroke(center, gr, Stroke::new(sw, fg));
                    painter.line_segment(
                        [center + vec2(-gr, 0.0), center + vec2(gr, 0.0)],
                        Stroke::new(sw * 0.85, fg),
                    );
                    painter.line_segment(
                        [center + vec2(0.0, -gr), center + vec2(0.0, gr)],
                        Stroke::new(sw * 0.85, fg),
                    );
                }
                AccountProvider::WhatsApp | AccountProvider::Teams => {}
            }
        }
    }
}

/// Paints a crisp ZapFast-like low-contrast doodle wallpaper across the obsidian chat canvas.
/// Uses a cached 256×256 repeating GPU texture so the entire canvas renders in ONE single quad
/// instead of tessellating thousands of stroked vector shapes on the CPU every frame.
pub fn paint_doodle_wallpaper(painter: &Painter, rect: Rect, color: Color32) {
    let ctx = painter.ctx();
    let cache_id = egui::Id::unique("obsidian-doodle-tile-tex");
    let cached: Option<(Color32, egui::TextureHandle)> = ctx.data(|d| d.get_temp(cache_id));
    let tex = match cached {
        Some((c, handle)) if c == color => handle,
        _ => {
            let tile = build_doodle_tile_image(color);
            let opts = egui::TextureOptions {
                magnification: egui::TextureFilter::Linear,
                minification: egui::TextureFilter::Linear,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            };
            let handle = ctx.load_texture("obsidian-doodle-tile", tile, opts);
            ctx.data_mut(|d| d.insert_temp(cache_id, (color, handle.clone())));
            handle
        }
    };
    let tile_size = 256.0_f32;
    let uv = Rect::from_min_max(
        pos2(0.0, 0.0),
        pos2(rect.width() / tile_size, rect.height() / tile_size),
    );
    painter.image(tex.id(), rect, uv, Color32::WHITE);
}

fn build_doodle_tile_image(color: Color32) -> egui::ColorImage {
    const S: usize = 256;
    let mut pixels = vec![Color32::TRANSPARENT; S * S];
    let plot = |pixels: &mut [Color32], x: i32, y: i32, c: Color32| {
        let wx = x.rem_euclid(S as i32) as usize;
        let wy = y.rem_euclid(S as i32) as usize;
        pixels[wy * S + wx] = c;
    };
    let draw_line = |pixels: &mut [Color32], x0: i32, y0: i32, x1: i32, y1: i32, c: Color32| {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            plot(pixels, x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    };
    let draw_rect = |pixels: &mut [Color32], x: i32, y: i32, w: i32, h: i32, c: Color32| {
        draw_line(pixels, x, y, x + w, y, c);
        draw_line(pixels, x + w, y, x + w, y + h, c);
        draw_line(pixels, x + w, y + h, x, y + h, c);
        draw_line(pixels, x, y + h, x, y, c);
    };
    let draw_circle = |pixels: &mut [Color32], cx: i32, cy: i32, r: i32, c: Color32| {
        let mut x = r;
        let mut y = 0;
        let mut err = 1 - r;
        while x >= y {
            for (px, py) in [
                (cx + x, cy + y),
                (cx + y, cy + x),
                (cx - y, cy + x),
                (cx - x, cy + y),
                (cx - x, cy - y),
                (cx - y, cy - x),
                (cx + y, cy - x),
                (cx + x, cy - y),
            ] {
                plot(pixels, px, py, c);
            }
            y += 1;
            if err < 0 {
                err += 2 * y + 1;
            } else {
                x -= 1;
                err += 2 * (y - x) + 1;
            }
        }
    };

    let cell = 64_i32;
    for row in 0..4_i32 {
        for col in 0..4_i32 {
            let offset_x = if row % 2 == 0 { 0 } else { cell / 2 };
            let jx = ((row * 17 + col * 31).rem_euclid(9) - 4) * 2;
            let jy = ((row * 23 + col * 11).rem_euclid(9) - 4) * 2;
            let cx = col * cell + offset_x + 18 + jx;
            let cy = row * cell + 18 + jy;
            match (row * 5 + col * 3).rem_euclid(8) {
                0 => {
                    // Chat bubble
                    draw_rect(&mut pixels, cx - 8, cy - 6, 16, 11, color);
                    draw_line(&mut pixels, cx - 5, cy + 5, cx - 8, cy + 9, color);
                }
                1 => {
                    // Sparkle star + dot
                    draw_line(&mut pixels, cx - 6, cy, cx + 6, cy, color);
                    draw_line(&mut pixels, cx, cy - 6, cx, cy + 6, color);
                    draw_circle(&mut pixels, cx + 10, cy - 8, 2, color);
                }
                2 => {
                    // Envelope
                    draw_rect(&mut pixels, cx - 8, cy - 5, 16, 11, color);
                    draw_line(&mut pixels, cx - 8, cy - 5, cx, cy + 1, color);
                    draw_line(&mut pixels, cx + 8, cy - 5, cx, cy + 1, color);
                }
                3 => {
                    // Camera
                    draw_rect(&mut pixels, cx - 8, cy - 5, 16, 11, color);
                    draw_circle(&mut pixels, cx, cy, 3, color);
                }
                4 => {
                    // Paper plane
                    draw_line(&mut pixels, cx - 8, cy + 2, cx + 8, cy - 6, color);
                    draw_line(&mut pixels, cx + 8, cy - 6, cx + 2, cy + 7, color);
                    draw_line(&mut pixels, cx - 8, cy + 2, cx + 2, cy + 7, color);
                }
                5 => {
                    // Music note
                    draw_circle(&mut pixels, cx - 4, cy + 5, 3, color);
                    draw_line(&mut pixels, cx - 1, cy + 5, cx - 1, cy - 7, color);
                    draw_line(&mut pixels, cx - 1, cy - 7, cx + 6, cy - 4, color);
                }
                6 => {
                    // Diamond
                    draw_line(&mut pixels, cx, cy - 7, cx + 6, cy, color);
                    draw_line(&mut pixels, cx + 6, cy, cx, cy + 7, color);
                    draw_line(&mut pixels, cx, cy + 7, cx - 6, cy, color);
                    draw_line(&mut pixels, cx - 6, cy, cx, cy - 7, color);
                }
                _ => {
                    // Sound wave bars
                    for (i, h) in [3_i32, 8, 5, 9, 4].iter().enumerate() {
                        let x = cx - 8 + i as i32 * 4;
                        draw_line(&mut pixels, x, cy - h / 2, x, cy + h / 2, color);
                    }
                }
            }
        }
    }

    egui::ColorImage {
        size: [S, S],
        source_size: vec2(S as f32, S as f32),
        pixels,
    }
}

/// Sleek toggle switch (Material 3 50x30 sizing on Android/mobile, compact 40x22 on desktop).
pub fn toggle_switch(ui: &mut Ui, palette: &Palette, on: &mut bool) -> Response {
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    let desired_size = if is_mobile {
        vec2(50.0, 30.0)
    } else {
        vec2(40.0, 22.0)
    };
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
        crate::android_bridge::android_haptic(2);
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() * 0.5;
        let bg = if *on {
            palette.accent
        } else if response.hovered() {
            palette.surface_active
        } else {
            palette.surface_hover
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius as u8), bg);
        if !*on {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(radius as u8),
                Stroke::new(1.0, palette.outline_strong),
                StrokeKind::Inside,
            );
        }
        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_color = if *on { palette.on_accent } else { palette.text };
        ui.painter()
            .circle_filled(pos2(knob_x, rect.center().y), radius - 3.5, knob_color);
    }
    response
}

pub fn pill_chip(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    count: Option<usize>,
    selected: bool,
) -> Response {
    let text = match count {
        Some(n) if n > 0 => format!("{label}  {n}"),
        _ => label.to_owned(),
    };
    let tmp_galley =
        ui.painter()
            .layout_no_wrap(text.clone(), FontId::proportional(12.5), palette.secondary);
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    let size = Vec2::new(
        tmp_galley.size().x + if is_mobile { 26.0 } else { 22.0 },
        if is_mobile { 34.0 } else { 28.0 },
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let hover_t =
            ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
        let sel_t = ctx.animate_bool_with_time(response.id.with("sel"), selected, 0.16);
        let press_t = ctx.animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let ripple = click_ripple(ctx, response.id, response.clicked());

        let base_fill = lerp_color(palette.surface, palette.surface_hover, hover_t);
        let fill = lerp_color(base_fill, palette.accent_dim, sel_t);
        let border_col = lerp_color(palette.outline, palette.accent, sel_t);
        let text_col = lerp_color(
            lerp_color(palette.secondary, palette.text, hover_t),
            palette.accent,
            sel_t,
        );

        let draw_rect = rect.shrink(press_t * 1.2);
        ui.painter()
            .rect_filled(draw_rect, CornerRadius::same(14), fill);
        ui.painter().rect_stroke(
            draw_rect,
            CornerRadius::same(14),
            Stroke::new(1.0, border_col),
            StrokeKind::Inside,
        );
        if let Some(rt) = ripple {
            let ease = 1.0 - (1.0 - rt).powi(3);
            let alpha = ((1.0 - ease) * 130.0) as u8;
            let ring = Color32::from_rgba_unmultiplied(
                palette.accent.r(),
                palette.accent.g(),
                palette.accent.b(),
                alpha,
            );
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(14),
                Stroke::new(1.4, ring),
                StrokeKind::Inside,
            );
        }
        let galley = ui
            .painter()
            .layout_no_wrap(text, FontId::proportional(12.5), text_col);
        let text_pos = pos2(
            draw_rect.center().x - galley.size().x * 0.5,
            draw_rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, text_col);
    }
    response
}
