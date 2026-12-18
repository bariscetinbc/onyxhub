use egui::{
    Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind,
    TextEdit, Ui, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{FloatingPanelMode, MainView, SettingsSection};
use crate::theme::{
    BubbleStyle, Icon, Palette, ThemeMode, click_ripple, icon_button, lerp_color, paint_icon,
    toggle_switch,
};

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    if is_mobile {
        show_mobile(app, ui, palette);
        return;
    }

    // Left Settings Navigation Sidebar (ZapZap SettingsSidebar in Obsidian Dark)
    egui::Panel::left("settings-nav-sidebar")
        .resizable(false)
        .exact_size(258.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.right_top(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            Frame::new()
                .inner_margin(Margin::symmetric(14, 16))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Settings")
                                    .size(20.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new("Accounts, theme, privacy & power tools")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Close,
                                30.0,
                                false,
                                "Close settings (Esc)",
                            )
                            .clicked()
                            {
                                app.set_view(MainView::Chats);
                            }
                        });
                    });

                    ui.add_space(14.0);

                    let mut next_section = None;
                    let mut selected_item_rect: Option<egui::Rect> = None;

                    ScrollArea::vertical()
                        .id_salt("settings-nav-scroll")
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for section in SettingsSection::all() {
                                let selected = app.settings_section == *section;
                                let width = ui.available_width();
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
                                if selected {
                                    selected_item_rect = Some(r);
                                }
                                if ui.is_rect_visible(r) {
                                    let ctx = ui.ctx();
                                    let hover_t = ctx.animate_bool_with_time(
                                        resp.id.with("h"),
                                        resp.hovered(),
                                        0.12,
                                    );
                                    let sel_t = ctx.animate_bool_with_time(
                                        resp.id.with("s"),
                                        selected,
                                        0.16,
                                    );
                                    let press_t = ctx.animate_bool_with_time(
                                        resp.id.with("p"),
                                        resp.is_pointer_button_down_on(),
                                        0.08,
                                    );
                                    let ripple = click_ripple(ctx, resp.id, resp.clicked());

                                    let draw_r = r.shrink2(vec2(press_t * 1.5, press_t * 0.8));
                                    let bg = lerp_color(
                                        lerp_color(
                                            Color32::TRANSPARENT,
                                            palette.surface_hover,
                                            hover_t,
                                        ),
                                        palette.surface_active,
                                        sel_t,
                                    );
                                    if bg.a() > 0 {
                                        ui.painter().rect_filled(
                                            draw_r,
                                            CornerRadius::same(10),
                                            bg,
                                        );
                                    }
                                    if sel_t > 0.02 {
                                        let border_c = lerp_color(
                                            Color32::TRANSPARENT,
                                            palette.outline_strong,
                                            sel_t,
                                        );
                                        ui.painter().rect_stroke(
                                            draw_r,
                                            CornerRadius::same(10),
                                            Stroke::new(1.0, border_c),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if let Some(rt) = ripple {
                                        let ease = 1.0 - (1.0 - rt).powi(3);
                                        let alpha = ((1.0 - ease) * 120.0) as u8;
                                        let rc = Color32::from_rgba_unmultiplied(
                                            palette.accent.r(),
                                            palette.accent.g(),
                                            palette.accent.b(),
                                            alpha,
                                        );
                                        ui.painter().rect_stroke(
                                            r,
                                            CornerRadius::same(10),
                                            Stroke::new(1.4, rc),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    let ic_rect = egui::Rect::from_min_size(
                                        egui::pos2(draw_r.left() + 12.0, draw_r.center().y - 9.0),
                                        vec2(18.0, 18.0),
                                    );
                                    let ic_col = lerp_color(
                                        lerp_color(palette.secondary, palette.text, hover_t),
                                        palette.accent,
                                        sel_t,
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        ic_rect,
                                        section_icon(*section),
                                        ic_col,
                                    );
                                    let txt_col = lerp_color(
                                        lerp_color(palette.secondary, palette.text, hover_t),
                                        palette.text,
                                        sel_t,
                                    );
                                    ui.painter().text(
                                        egui::pos2(draw_r.left() + 40.0, draw_r.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        section.title(),
                                        egui::FontId::proportional(13.2),
                                        txt_col,
                                    );
                                }
                                if resp.clicked() {
                                    next_section = Some(*section);
                                }
                            }

                            // Smoothly gliding emerald indicator pill along the active settings menu item
                            if let Some(sr) = selected_item_rect {
                                let anim_y = ui.ctx().animate_value_with_time(
                                    egui::Id::unique("settings-nav-pill-y"),
                                    sr.center().y,
                                    0.18,
                                );
                                let bar = egui::Rect::from_center_size(
                                    egui::pos2(sr.left() + 2.5, anim_y),
                                    vec2(3.5, 20.0),
                                );
                                ui.painter().rect_filled(
                                    bar,
                                    CornerRadius::same(2),
                                    palette.accent,
                                );
                            }
                        });

                    if let Some(sec) = next_section {
                        app.set_settings_section(sec);
                    }
                });
        });

    // Right Settings Page Content with smooth glide+fade animation between sections
    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(28, 22)),
        )
        .show(ui, |ui| {
            let ease = app.anim_progress(ui.ctx(), app.settings_anim_start, 0.16);
            ui.multiply_opacity(0.25 + 0.75 * ease);
            ui.add_space((1.0 - ease) * 10.0);

            let section = app.settings_section;
            ui.label(
                RichText::new(section.title())
                    .size(22.0)
                    .strong()
                    .color(palette.text),
            );
            ui.label(
                RichText::new(section.subtitle())
                    .size(13.0)
                    .color(palette.secondary),
            );
            ui.add_space(16.0);

            ScrollArea::vertical()
                .id_salt(("settings-page", section as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(720.0);
                    ui.spacing_mut().item_spacing.y = 14.0;
                    match section {
                        SettingsSection::Accounts => page_accounts(app, ui, palette),
                        SettingsSection::Appearance => page_appearance(app, ui, palette),
                        SettingsSection::Notifications => page_notifications(app, ui, palette),
                        SettingsSection::SystemTray => page_system_tray(app, ui, palette),
                        SettingsSection::PrivacyDownloads => {
                            page_privacy_downloads(app, ui, palette)
                        }
                        SettingsSection::DiagnosticsAbout => {
                            page_diagnostics_about(app, ui, palette)
                        }
                    }
                });
        });
}

fn show_mobile(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    Frame::new()
        .fill(palette.window)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            let page_w = ui.available_width();
            ui.set_max_width(page_w);
            if !app.mobile_settings_in_detail {
                ui.label(
                    RichText::new("Settings")
                        .size(21.0)
                        .strong()
                        .color(palette.text),
                );
                ui.label(
                    RichText::new("Accounts, appearance, notifications & privacy")
                        .size(12.0)
                        .color(palette.secondary),
                );
                ui.add_space(10.0);

                ScrollArea::vertical()
                    .id_salt("mobile-settings-menu")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_max_width(avail_w);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for section in SettingsSection::all() {
                            if cfg!(target_os = "android")
                                && *section == SettingsSection::SystemTray
                            {
                                continue;
                            }
                            let inner_w = (avail_w - 30.0).max(120.0);
                            let card = Frame::new()
                                .fill(palette.panel)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(14))
                                .inner_margin(Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    ui.set_max_width(inner_w);
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) = ui
                                            .allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            ic_r.center(),
                                            16.0,
                                            palette.accent_dim,
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            ic_r.shrink(8.0),
                                            section_icon(*section),
                                            palette.accent,
                                        );
                                        ui.add_space(6.0);
                                        let text_w = (inner_w - 68.0).max(60.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(text_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_max_width(text_w);
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Wrap);
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new(section.title())
                                                        .size(14.5)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                ui.label(
                                                    RichText::new(section.subtitle())
                                                        .size(11.5)
                                                        .color(palette.secondary),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let (ar, _) = ui.allocate_exact_size(
                                                    vec2(16.0, 16.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    ar,
                                                    Icon::ArrowRight,
                                                    palette.dim,
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if card.clicked() {
                                app.set_settings_section(*section);
                                app.mobile_settings_in_detail = true;
                            }
                        }
                    });
            } else {
                ui.horizontal(|ui| {
                    if icon_button(ui, palette, Icon::ArrowLeft, 40.0, false, "All Settings")
                        .clicked()
                    {
                        app.mobile_settings_in_detail = false;
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(app.settings_section.title())
                            .size(19.0)
                            .strong()
                            .color(palette.text),
                    );
                });
                ui.add_space(8.0);

                let section = app.settings_section;
                ScrollArea::vertical()
                    .id_salt(("mobile-settings-page", section as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_max_width(avail_w);
                        ui.spacing_mut().item_spacing.y = 10.0;
                        match section {
                            SettingsSection::Accounts => page_accounts(app, ui, palette),
                            SettingsSection::Appearance => page_appearance(app, ui, palette),
                            SettingsSection::Notifications => page_notifications(app, ui, palette),
                            SettingsSection::SystemTray => page_system_tray(app, ui, palette),
                            SettingsSection::PrivacyDownloads => {
                                page_privacy_downloads(app, ui, palette);
                            }
                            SettingsSection::DiagnosticsAbout => {
                                page_diagnostics_about(app, ui, palette);
                            }
                        }
                    });
            }
        });
}

fn section_icon(sec: SettingsSection) -> Icon {
    match sec {
        SettingsSection::Accounts => Icon::Users,
        SettingsSection::Appearance => Icon::Sliders,
        SettingsSection::Notifications => Icon::Bell,
        SettingsSection::SystemTray => Icon::Monitor,
        SettingsSection::PrivacyDownloads => Icon::Shield,
        SettingsSection::DiagnosticsAbout => Icon::Info,
    }
}

fn settings_card(ui: &mut Ui, palette: &Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    let pad: i8 = if is_mobile { 12 } else { 16 };
    let inner_w = (ui.available_width() - (pad as f32) * 2.0 - 2.0).max(100.0);
    Frame::new()
        .fill(palette.panel)
        .stroke(Stroke::new(1.0, palette.outline_strong))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(pad))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.spacing_mut().item_spacing.y = 9.0;
            ui.label(
                RichText::new(title)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            add(ui);
        });
}

fn toggle_row(
    ui: &mut Ui,
    palette: &Palette,
    title: &str,
    desc: &str,
    value: &mut bool,
    dirty: &mut bool,
) {
    let row_w = ui.available_width();
    let text_w = (row_w - 56.0).max(60.0);
    ui.horizontal(|ui| {
        ui.set_width(row_w);
        ui.allocate_ui_with_layout(
            vec2(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_max_width(text_w);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).size(13.5).color(palette.text));
                ui.label(RichText::new(desc).size(11.8).color(palette.secondary));
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, palette, value).changed() {
                *dirty = true;
            }
        });
    });
}

fn page_accounts(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut edit_id = None;
    let mut logout_id = None;
    let mut del_id = None;
    let mut move_req: Option<(usize, usize)> = None;
    let mut quick_add_prov: Option<crate::model::AccountProvider> = None;
    let mut changed = false;

    let logged_in_ids: std::collections::HashSet<u64> = app
        .accounts
        .iter()
        .filter(|a| {
            if a.provider.is_web_app() {
                app.teams_status(a.id).is_signed_in()
            } else {
                app.link_status(a.id).is_connected() || !a.chats.is_empty()
            }
        })
        .map(|a| a.id)
        .collect();

    settings_card(ui, palette, "Quick Add a Messaging App", |ui| {
        ui.label(
            RichText::new("Pick any service to add a new isolated account profile:")
                .size(12.0)
                .color(palette.secondary),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
            for &prov in crate::model::AccountProvider::all() {
                let rgb = prov.brand_rgb();
                let bcol = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("+ {}", prov.short_label()))
                                .size(12.2)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(lerp_color(palette.surface, bcol, 0.72))
                        .stroke(Stroke::new(1.0, bcol))
                        .corner_radius(CornerRadius::same(9)),
                    )
                    .on_hover_text(format!("{} — {}", prov.label(), prov.tagline()))
                    .clicked()
                {
                    quick_add_prov = Some(prov);
                }
            }
        });
    });

    settings_card(ui, palette, "Connected Profiles", |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("+ Add Account Studio")
                            .strong()
                            .color(palette.on_accent),
                    )
                    .fill(palette.accent)
                    .corner_radius(CornerRadius::same(8)),
                )
                .clicked()
            {
                app.open_new_account_modal();
            }
            if !cfg!(target_os = "android") && ui.ctx().content_rect().width() >= 680.0 {
                if ui.button("Open Accounts Grid").clicked() {
                    app.set_view(MainView::AccountsGrid);
                }
            }
        });

        ui.separator();

        if app.accounts.is_empty() {
            ui.label(
                RichText::new("No accounts yet. Pick a messaging service above to add one.")
                    .size(12.5)
                    .color(palette.secondary),
            );
        }

        let acc_count = app.accounts.len();
        let narrow = ui.available_width() < 560.0;
        for (idx, acc) in app.accounts.iter_mut().enumerate() {
            let is_logged_in = logged_in_ids.contains(&acc.id);
            let acc_id = acc.id;
            let acc_color = acc.color();
            let acc_enabled_snap = acc.enabled;
            let acc_provider = acc.provider;
            let acc_title = format!("{} · {}", acc.name, acc.provider.short_label());
            let acc_sub = if acc.provider.is_web_app() {
                format!(
                    "{} · {}",
                    acc.provider.default_host(),
                    if is_logged_in {
                        "Signed in"
                    } else {
                        "Not signed in"
                    }
                )
            } else {
                format!("{} · {} chats", acc.phone, acc.chats.len())
            };
            let card_inner_w = (ui.available_width() - 26.0).max(100.0);
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width(card_inner_w);
                    ui.set_max_width(card_inner_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    let profile_identity = |ui: &mut Ui, max_text_w: f32| {
                        ui.horizontal(|ui| {
                            let (av, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                            crate::theme::paint_provider_badge(
                                ui.painter(),
                                av.center(),
                                14.0,
                                acc_provider,
                                acc_color,
                                acc_enabled_snap,
                            );
                            ui.allocate_ui_with_layout(
                                vec2(max_text_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_max_width(max_text_w);
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        RichText::new(&acc_title)
                                            .size(13.5)
                                            .strong()
                                            .color(palette.text),
                                    );
                                    ui.label(
                                        RichText::new(&acc_sub).size(11.5).color(palette.secondary),
                                    );
                                },
                            );
                        });
                    };

                    if narrow {
                        profile_identity(ui, (card_inner_w - 44.0).max(60.0));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            ui.label(RichText::new("Enabled").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                changed = true;
                            }
                            ui.label(RichText::new("Muted").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                changed = true;
                            }
                            ui.label(RichText::new("Tone").size(11.5).color(palette.dim));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(acc.notify_sound.label())
                                            .size(11.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .on_hover_text("Click to cycle notification sound for this account")
                                .clicked()
                            {
                                let all = crate::model::NotificationTone::all();
                                let cur =
                                    all.iter().position(|&t| t == acc.notify_sound).unwrap_or(0);
                                acc.notify_sound = all[(cur + 1) % all.len()];
                                crate::desktop_services::play_notification_tone(acc.notify_sound);
                                changed = true;
                            }
                            if acc_count > 1 {
                                if ui
                                    .add_enabled(
                                        idx > 0,
                                        egui::Button::new(RichText::new("Up").size(11.0)),
                                    )
                                    .on_hover_text("Move account up in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx - 1));
                                }
                                if ui
                                    .add_enabled(
                                        idx + 1 < acc_count,
                                        egui::Button::new(RichText::new("Down").size(11.0)),
                                    )
                                    .on_hover_text("Move account down in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx + 1));
                                }
                            }
                            if ui.small_button("Edit").clicked() {
                                edit_id = Some(acc_id);
                            }
                            if is_logged_in
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Log Out")
                                                .size(12.0)
                                                .color(palette.warning),
                                        )
                                        .fill(palette.panel)
                                        .stroke(Stroke::new(1.0, palette.warning))
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .on_hover_text("Log out and clear all local chats/session data")
                                    .clicked()
                            {
                                logout_id = Some(acc_id);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Delete").size(12.0).color(palette.danger),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.danger))
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                del_id = Some(acc_id);
                            }
                        });
                    } else {
                        profile_identity(ui, (card_inner_w - 44.0).max(80.0));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                            ui.label(RichText::new("Enabled").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                changed = true;
                            }
                            ui.label(RichText::new("Muted").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                changed = true;
                            }
                            ui.label(RichText::new("Tone").size(11.5).color(palette.dim));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(acc.notify_sound.label())
                                            .size(11.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .on_hover_text("Click to cycle notification sound for this account")
                                .clicked()
                            {
                                let all = crate::model::NotificationTone::all();
                                let cur =
                                    all.iter().position(|&t| t == acc.notify_sound).unwrap_or(0);
                                acc.notify_sound = all[(cur + 1) % all.len()];
                                crate::desktop_services::play_notification_tone(acc.notify_sound);
                                changed = true;
                            }
                            if acc_count > 1 {
                                if ui
                                    .add_enabled(
                                        idx > 0,
                                        egui::Button::new(RichText::new("Up").size(11.0)),
                                    )
                                    .on_hover_text("Move account up in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx - 1));
                                }
                                if ui
                                    .add_enabled(
                                        idx + 1 < acc_count,
                                        egui::Button::new(RichText::new("Down").size(11.0)),
                                    )
                                    .on_hover_text("Move account down in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx + 1));
                                }
                            }
                            if ui.small_button("Edit").clicked() {
                                edit_id = Some(acc_id);
                            }
                            if is_logged_in
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Log Out")
                                                .size(12.0)
                                                .color(palette.warning),
                                        )
                                        .fill(palette.panel)
                                        .stroke(Stroke::new(1.0, palette.warning))
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .on_hover_text("Log out and clear all local chats/session data")
                                    .clicked()
                            {
                                logout_id = Some(acc_id);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Delete").size(12.0).color(palette.danger),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.danger))
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                del_id = Some(acc_id);
                            }
                        });
                    }
                });
        }
    });

    if let Some(prov) = quick_add_prov {
        app.open_new_provider_modal(prov);
    }
    if changed {
        app.dirty = true;
    }
    if let Some(id) = edit_id {
        app.open_edit_account_modal(id);
    }
    if let Some(id) = logout_id {
        app.logout_account(id);
    }
    if let Some((from_idx, to_idx)) = move_req {
        app.move_account(from_idx, to_idx);
    }
    if let Some(id) = del_id {
        app.delete_account(id);
    }
}

fn page_appearance(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Theme & Darker Surface Depth", |ui| {
        ui.horizontal_wrapped(|ui| {
            for mode in ThemeMode::all() {
                let selected = app.settings.theme == *mode;
                if ui
                    .add(
                        egui::Button::new(RichText::new(mode.label()).size(12.5).color(
                            if selected {
                                palette.on_accent
                            } else {
                                palette.text
                            },
                        ))
                        .fill(if selected {
                            palette.accent
                        } else {
                            palette.surface
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if selected {
                                palette.accent
                            } else {
                                palette.outline_strong
                            },
                        ))
                        .corner_radius(CornerRadius::same(9)),
                    )
                    .clicked()
                {
                    app.settings.theme = *mode;
                    app.dirty = true;
                }
            }
        });

        if ui.available_width() < 260.0 {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Darkness depth")
                        .size(13.0)
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}%",
                            (app.settings.darkness_depth * 100.0).round() as u32
                        ))
                        .size(12.0)
                        .color(palette.secondary),
                    );
                });
            });
            ui.spacing_mut().slider_width = (ui.available_width() - 12.0).min(220.0).max(60.0);
            if ui
                .add(Slider::new(&mut app.settings.darkness_depth, 0.0..=1.0).show_value(false))
                .changed()
            {
                app.dirty = true;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Darkness depth")
                        .size(13.0)
                        .color(palette.text),
                );
                ui.spacing_mut().slider_width =
                    (ui.available_width() - 56.0).min(220.0).max(48.0);
                if ui
                    .add(Slider::new(&mut app.settings.darkness_depth, 0.0..=1.0).show_value(false))
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label(
                    RichText::new(format!(
                        "{}%",
                        (app.settings.darkness_depth * 100.0).round() as u32
                    ))
                    .size(12.0)
                    .color(palette.secondary),
                );
            });
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(RichText::new("Accent color").size(13.0).color(palette.text));
            for &preset in crate::theme::AccentPreset::all() {
                let is_sel = app.settings.accent == preset;
                let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().circle_filled(r.center(), 9.0, preset.swatch());
                if is_sel {
                    ui.painter()
                        .circle_stroke(r.center(), 11.5, Stroke::new(2.0, palette.text));
                }
                if resp.on_hover_text(preset.label()).clicked() {
                    app.settings.accent = preset;
                    app.dirty = true;
                }
            }
        });

        toggle_row(
            ui,
            palette,
            "Show subtle chat wallpaper pattern",
            "Display the signature dark doodle texture behind chat messages (turn off for a pure solid dark canvas).",
            &mut app.settings.show_chat_doodle,
            &mut app.dirty,
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Custom chat wallpaper")
                    .size(13.0)
                    .color(palette.text),
            );
            if ui.small_button("Choose Image…").clicked() {
                app.start_pick_wallpaper(None);
            }
            if app.settings.custom_wallpaper_path.is_some() && ui.small_button("Clear").clicked() {
                app.clear_wallpaper(None);
            }
        });
        if app.settings.custom_wallpaper_path.is_some() {
            if ui.available_width() < 260.0 {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Wallpaper dimming")
                            .size(12.5)
                            .color(palette.secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}%",
                                (app.settings.wallpaper_dim * 100.0).round() as u32
                            ))
                            .size(12.0)
                            .color(palette.secondary),
                        );
                    });
                });
                ui.spacing_mut().slider_width = (ui.available_width() - 12.0).min(220.0).max(60.0);
                if ui
                    .add(
                        egui::Slider::new(&mut app.settings.wallpaper_dim, 0.30..=0.92)
                            .show_value(false),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Wallpaper dimming")
                            .size(12.5)
                            .color(palette.secondary),
                    );
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - 56.0).min(220.0).max(48.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut app.settings.wallpaper_dim, 0.30..=0.92)
                                .show_value(false),
                        )
                        .changed()
                    {
                        app.dirty = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{}%",
                            (app.settings.wallpaper_dim * 100.0).round() as u32
                        ))
                        .size(12.0)
                        .color(palette.secondary),
                    );
                });
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Message text size")
                    .size(13.0)
                    .color(palette.text),
            );
            for (lbl, sz) in [("Small", 12.0f32), ("Normal", 13.5), ("Large", 15.5)] {
                let sel = (app.settings.font_size_px - sz).abs() < 0.25;
                if ui.selectable_label(sel, lbl).clicked() {
                    app.settings.font_size_px = sz;
                    app.dirty = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 68.0).min(240.0).max(60.0);
            if ui
                .add(
                    egui::Slider::new(&mut app.settings.font_size_px, 11.5..=17.5)
                        .show_value(false),
                )
                .changed()
            {
                app.dirty = true;
            }
            ui.label(
                RichText::new(format!("{:.1} px", app.settings.font_size_px))
                    .size(12.0)
                    .color(palette.secondary),
            );
        });
        toggle_row(
            ui,
            palette,
            "Compact chat list density",
            "Use tighter row spacing in the sidebar to fit more conversations on smaller screens.",
            &mut app.settings.compact_density,
            &mut app.dirty,
        );

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Bubble style").size(13.0).color(palette.text));
            for style in [BubbleStyle::Classic, BubbleStyle::Modern] {
                if ui
                    .selectable_label(app.settings.bubble_style == style, style.label())
                    .clicked()
                {
                    app.settings.bubble_style = style;
                    app.dirty = true;
                }
            }
        });

        let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
        let step: u16 = if is_mobile { 5 } else { 1 };
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(if is_mobile {
                    "Display scale"
                } else {
                    "Interface zoom"
                })
                .size(13.0)
                .color(palette.text),
            );
            if ui.small_button(" - ").clicked() {
                app.settings.zoom_percent = app.settings.zoom_percent.saturating_sub(step).max(50);
                app.dirty = true;
            }
            let zoom_id = egui::Id::unique("settings-zoom-input");
            let (mut last_seen, mut buf): (u16, String) =
                ui.ctx().data(|d| d.get_temp(zoom_id)).unwrap_or_else(|| {
                    (
                        app.settings.zoom_percent,
                        app.settings.zoom_percent.to_string(),
                    )
                });
            if last_seen != app.settings.zoom_percent {
                buf = app.settings.zoom_percent.to_string();
                last_seen = app.settings.zoom_percent;
            }
            let resp = ui.add(
                TextEdit::singleline(&mut buf)
                    .desired_width(56.0)
                    .align(egui::Align2::CENTER_CENTER)
                    .text_color(palette.accent),
            );
            if resp.changed() {
                buf.retain(|c| c.is_ascii_digit());
                if buf.len() > 3 {
                    buf.truncate(3);
                }
            }
            let pressed_enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if resp.lost_focus() || pressed_enter {
                if let Ok(parsed) = buf.trim().parse::<u16>() {
                    let clamped = parsed.clamp(50, 200);
                    app.settings.zoom_percent = clamped;
                    app.dirty = true;
                    buf = clamped.to_string();
                    last_seen = clamped;
                } else {
                    buf = app.settings.zoom_percent.to_string();
                }
            }
            ui.label(RichText::new("%").size(13.0).strong().color(palette.accent));
            if ui.small_button(" + ").clicked() {
                app.settings.zoom_percent = (app.settings.zoom_percent + step).min(200);
                buf = app.settings.zoom_percent.to_string();
                last_seen = app.settings.zoom_percent;
                app.dirty = true;
            }
            if is_mobile {
                for preset in [85u16, 100, 115] {
                    if ui
                        .selectable_label(app.settings.zoom_percent == preset, format!("{preset}%"))
                        .clicked()
                    {
                        app.settings.zoom_percent = preset;
                        buf = preset.to_string();
                        last_seen = preset;
                        app.dirty = true;
                    }
                }
            } else if ui.small_button("Reset").clicked() {
                app.settings.zoom_percent = 100;
                buf = "100".to_owned();
                last_seen = 100;
                app.dirty = true;
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(zoom_id, (last_seen, buf)));
        });
        if is_mobile {
            if let Some(m) = crate::android_bridge::android_display_metrics() {
                let user_zoom = (app.settings.zoom_percent as f32 / 100.0).clamp(0.50, 2.00);
                let eff_ppp = crate::android_bridge::compute_android_target_ppp(m, user_zoom);
                ui.label(
                    RichText::new(format!(
                        "Auto-scaled for {}×{} ({:.2}×)",
                        m.surface_w_px.round() as i32,
                        m.surface_h_px.round() as i32,
                        eff_ppp
                    ))
                    .size(11.5)
                    .color(palette.dim),
                );
            }
        }
    });

    settings_card(ui, palette, "Layout & Navigation", |ui| {
        let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
        let mut unified_val = app.settings.unified_chat;
        toggle_row(
            ui,
            palette,
            "Unified chat (Beeper-style all-in-one)",
            "Combine all WhatsApp accounts and web-app networks into one unified chat list.",
            &mut unified_val,
            &mut app.dirty,
        );
        if unified_val != app.settings.unified_chat {
            app.set_unified_chat(unified_val);
        }
        if !is_mobile {
            toggle_row(
                ui,
                palette,
                "Show left account rail",
                "Keep multi-account switcher and quick tools pinned on the far left.",
                &mut app.settings.show_account_rail,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Show top menu bar",
                "Display File, View, Account, and Help menus above the workspace.",
                &mut app.settings.show_menu_bar,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Integrated account selector pills",
                "Show quick profile switcher pills directly inside the Chats header.",
                &mut app.settings.integrated_account_selector,
                &mut app.dirty,
            );
        }
        toggle_row(
            ui,
            palette,
            if is_mobile {
                "Double-tap message to reply"
            } else {
                "Double-click / double-tap message to reply"
            },
            if is_mobile {
                "Double-tap any chat bubble to start a quoted reply."
            } else {
                "Double-click (or double-tap on phone) any chat bubble to start a quoted reply."
            },
            &mut app.settings.double_click_to_reply,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Reduce motion",
            "Turn off slide and view-switching animations for instant snappy transitions.",
            &mut app.settings.reduce_motion,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Merge duplicate contacts in Unified Chat",
            "Combine chats with the same phone number across linked WhatsApp accounts into one row.",
            &mut app.settings.merge_unified_contacts,
            &mut app.dirty,
        );
    });

    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    if !is_mobile {
        settings_card(ui, palette, "Floating Monitoring Panel", |ui| {
            toggle_row(
                ui,
                palette,
                "Enable floating monitoring panel",
                "Compact quick-access window listing all accounts and live unread counts.",
                &mut app.settings.floating_panel_enabled,
                &mut app.dirty,
            );
            if app.settings.floating_panel_enabled {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Display mode")
                            .size(13.0)
                            .color(palette.secondary),
                    );
                    for mode in [
                        FloatingPanelMode::Always,
                        FloatingPanelMode::WhenHidden,
                        FloatingPanelMode::OnDemand,
                    ] {
                        if ui
                            .selectable_label(
                                app.settings.floating_panel_mode == mode,
                                mode.label(),
                            )
                            .clicked()
                        {
                            app.settings.floating_panel_mode = mode;
                            app.dirty = true;
                        }
                    }
                });
                toggle_row(
                    ui,
                    palette,
                    "Keep monitor above workspace",
                    "Float the monitoring card over conversations.",
                    &mut app.settings.floating_panel_on_top,
                    &mut app.dirty,
                );
                toggle_row(
                    ui,
                    palette,
                    "Lock monitor position",
                    "Prevent accidental dragging of the floating monitor card.",
                    &mut app.settings.floating_panel_lock_pos,
                    &mut app.dirty,
                );
                if ui.button("Show Floating Monitor Now").clicked() {
                    app.floating_monitor_open = true;
                }
            }
        });
    }
}

fn page_notifications(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    settings_card(ui, palette, "Background Sync & Permissions", |ui| {
        let mut bg_val = app.settings.run_in_background;
        let mut bg_dirty = false;
        toggle_row(
            ui,
            palette,
            "Run in background",
            "Stay connected when the app is closed or after restarting your device so new messages arrive before you open OnyxHub.",
            &mut bg_val,
            &mut bg_dirty,
        );
        if bg_dirty {
            app.set_run_in_background(bg_val);
        }

        if cfg!(target_os = "android") {
            let has_notif = crate::android_bridge::android_has_notification_permission();
            let ignoring_bat = crate::android_bridge::android_is_ignoring_battery_optimizations();
            let svc_running = crate::android_bridge::android_background_is_running();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.label(
                    RichText::new(if svc_running {
                        "Service: Active"
                    } else if app.settings.run_in_background {
                        "Service: Starting…"
                    } else {
                        "Service: Off"
                    })
                    .size(12.0)
                    .color(if svc_running {
                        palette.accent
                    } else {
                        palette.secondary
                    }),
                );
                if has_notif {
                    ui.label(
                        RichText::new("Notifications: Allowed")
                            .size(12.0)
                            .color(palette.accent),
                    );
                } else if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Allow Notifications")
                                .size(12.0)
                                .strong()
                                .color(palette.on_accent),
                        )
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .clicked()
                {
                    crate::android_bridge::android_request_notification_permission();
                }

                if ignoring_bat {
                    ui.label(
                        RichText::new("Battery: Unrestricted")
                            .size(12.0)
                            .color(palette.accent),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("App Battery Settings")
                                    .size(11.8)
                                    .color(palette.secondary),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        crate::android_bridge::android_open_app_battery_settings();
                    }
                } else {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Disable Battery Optimization")
                                    .size(12.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        crate::android_bridge::android_request_ignore_battery_optimizations();
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("App Battery Settings")
                                    .size(12.0)
                                    .color(palette.text),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        crate::android_bridge::android_open_app_battery_settings();
                    }
                }
            });
            if !ignoring_bat {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Battery optimization can close OnyxHub in the background. Set Battery to Unrestricted so it stays open.",
                    )
                    .size(11.5)
                    .color(palette.secondary),
                );
            }
        } else {
            ui.label(
                RichText::new(
                    "When enabled, OnyxHub stays connected in your system tray and starts quietly on login.",
                )
                .size(11.8)
                .color(palette.secondary),
            );
        }
    });

    settings_card(
        ui,
        palette,
        if is_mobile {
            "Notifications"
        } else {
            "Desktop Notifications"
        },
        |ui| {
            toggle_row(
                ui,
                palette,
                "Enable notifications",
                "Deliver alerts for new incoming messages across enabled accounts.",
                &mut app.settings.notifications_enabled,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Global Do Not Disturb (Mute All)",
                "Silence all notification banners and alert sounds immediately.",
                &mut app.settings.global_mute,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Direct Messages Only (Mute Groups)",
                "Beeper-style triage: notify on 1-on-1 messages while keeping noisy groups quiet.",
                &mut app.settings.mute_groups_only,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Show sender name",
                "Display contact or group name on incoming alerts.",
                &mut app.settings.notify_show_name,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Show message preview",
                "Include a snippet of the message body in alerts.",
                &mut app.settings.notify_show_preview,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Hide content while locked",
                "Suppress message snippets when App Lock is active.",
                &mut app.settings.notify_hide_when_locked,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Notification sound",
                "Play a subtle chime when new messages arrive.",
                &mut app.settings.notification_sound,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Message sent sound",
                "Play a subtle pop when you send a message.",
                &mut app.settings.send_message_sound,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Incoming open-chat chime",
                "Play a soft tone when a new message arrives in the chat you have open.",
                &mut app.settings.incoming_chat_sound,
                &mut app.dirty,
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Send Test Notification").clicked() {
                    let active_target = app
                        .active_account()
                        .and_then(|a| a.active_chat_id.map(|cid| (a.id, cid, a.name.clone())));
                    if let Some((aid, cid, acc_name)) = active_target {
                        app.push_message_toast(
                            "Notifications Active",
                            "Try replying right from this notification!",
                            acc_name,
                            aid,
                            cid,
                        );
                        if let Some(hub) = &app.notif_hub {
                            hub.notify(
                                "OnyxHub · Notifications Active".to_owned(),
                                "Desktop notifications with inline reply are ready.".to_owned(),
                                Some((aid, cid)),
                                "Type a quick reply…".to_owned(),
                            );
                        }
                    } else {
                        app.push_toast(
                            "Notifications Active",
                            "Desktop notification banners are enabled for this profile.",
                            "System",
                        );
                        if let Some(hub) = &app.notif_hub {
                            hub.notify(
                                "OnyxHub · Notifications Active".to_owned(),
                                "Desktop notification banners are enabled.".to_owned(),
                                None,
                                String::new(),
                            );
                        }
                    }
                }
                if ui.button("Test Send Sound").clicked() {
                    crate::desktop_services::play_send_sound();
                }
                if ui.button("Test Incoming Chime").clicked() {
                    crate::desktop_services::play_incoming_sound();
                }
            });
            let pending_sched = app.scheduled_messages.len() + app.reminders.len();
            if ui
                .button(format!("Scheduled Messages & Reminders ({pending_sched})"))
                .clicked()
            {
                app.scheduled_modal_open = true;
            }
        },
    );

    settings_card(ui, palette, "Quiet Hours", |ui| {
        toggle_row(
            ui,
            palette,
            "Schedule quiet hours",
            "Automatically mute alerts during nighttime hours.",
            &mut app.settings.quiet_hours_enabled,
            &mut app.dirty,
        );
        if app.settings.quiet_hours_enabled {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("From").size(12.5).color(palette.secondary));
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.quiet_hours_start)
                            .desired_width(72.0),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label(RichText::new("to").size(12.5).color(palette.secondary));
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.quiet_hours_end).desired_width(72.0),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }
        toggle_row(
            ui,
            palette,
            "Automatic away reply",
            "Send one automatic reply per chat (30-min cooldown) to new 1-on-1 messages.",
            &mut app.settings.away_reply_enabled,
            &mut app.dirty,
        );
        if app.settings.away_reply_enabled {
            toggle_row(
                ui,
                palette,
                "Only reply during Quiet Hours",
                "Restrict automatic away replies to your configured Quiet Hours window.",
                &mut app.settings.away_reply_only_quiet_hours,
                &mut app.dirty,
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Away reply message")
                    .size(12.0)
                    .color(palette.secondary),
            );
            if ui
                .add(
                    TextEdit::multiline(&mut app.settings.away_reply_message)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Thanks for reaching out — I'm away right now…"),
                )
                .changed()
            {
                app.dirty = true;
            }
        }
    });
}

fn page_system_tray(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "System Tray & Background", |ui| {
        toggle_row(
            ui,
            palette,
            "Show system tray icon",
            "Display the OnyxHub icon and quick menu in the desktop status bar.",
            &mut app.settings.show_tray_icon,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Minimize to tray when clicking X",
            "Keep OnyxHub running in the background instead of closing when you click the window close button.",
            &mut app.settings.close_to_tray,
            &mut app.dirty,
        );
        #[cfg(not(target_os = "android"))]
        {
            let prev = app.settings.start_on_login;
            toggle_row(
                ui,
                palette,
                "Launch OnyxHub on login",
                "Automatically start OnyxHub in the background when you sign in to your computer.",
                &mut app.settings.start_on_login,
                &mut app.dirty,
            );
            if app.settings.start_on_login != prev {
                if let Err(err) =
                    crate::desktop_services::set_start_on_login(app.settings.start_on_login)
                {
                    app.settings.start_on_login = prev;
                    app.push_toast("Startup Setting Failed", err, "System");
                }
            }
        }
    });
}

fn page_privacy_downloads(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "App Lock & Messaging Privacy", |ui| {
        toggle_row(
            ui,
            palette,
            "Require passcode on launch",
            "Lock the workspace behind a local passcode when OnyxHub starts.",
            &mut app.settings.app_lock_enabled,
            &mut app.dirty,
        );
        if crate::android_bridge::android_biometric_available() {
            toggle_row(
                ui,
                palette,
                "Unlock with Fingerprint / Biometrics",
                "Allow device fingerprint or face unlock alongside your App Lock passcode.",
                &mut app.settings.biometric_unlock_enabled,
                &mut app.dirty,
            );
        }
        let narrow = ui.available_width() < 420.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("New passcode")
                    .size(12.5)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.lock_pin_input)
                    .password(true)
                    .hint_text(if app.settings.app_lock_pin.is_empty() {
                        "Set PIN…"
                    } else {
                        "•••• (change PIN)"
                    })
                    .desired_width(135.0),
            );
            if ui
                .button("Save PIN")
                .clicked()
            {
                let clean = app.lock_pin_input.trim().to_owned();
                if clean.len() >= 4 {
                    app.settings.app_lock_pin = crate::model::hash_app_lock_pin(&clean);
                    app.lock_pin_input.clear();
                    app.dirty = true;
                    app.push_toast("Passcode Updated", "App Lock passcode saved securely.", "Security");
                } else {
                    app.push_toast("Passcode Too Short", "Use at least 4 characters for your passcode.", "Security");
                }
            }
            if ui
                .button(if narrow || cfg!(target_os = "android") {
                    "Lock Now"
                } else {
                    "Lock Window Now (Ctrl+L)"
                })
                .clicked()
            {
                app.lock_now();
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Auto-lock after inactivity")
                    .size(12.5)
                    .color(palette.secondary),
            );
            for (mins, label) in [
                (0u32, "Off"),
                (1, "1 min"),
                (5, "5 min"),
                (15, "15 min"),
                (30, "30 min"),
            ] {
                let selected = app.settings.app_lock_timeout_mins == mins;
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(11.5).color(if selected {
                            palette.on_accent
                        } else {
                            palette.text
                        }))
                        .fill(if selected {
                            palette.accent
                        } else {
                            palette.surface
                        })
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    app.settings.app_lock_timeout_mins = mins;
                    app.last_activity_at = std::time::Instant::now();
                    app.dirty = true;
                }
            }
        });
        if !cfg!(target_os = "android") {
            toggle_row(
                ui,
                palette,
                "Privacy Blur Mode (Ctrl+B)",
                "Obscure chat names, previews, and messages until you hover over them — ideal when sharing your screen.",
                &mut app.settings.privacy_blur,
                &mut app.dirty,
            );
        }
        let prev_send_read = app.settings.send_read_receipts;
        toggle_row(
            ui,
            palette,
            "Send my blue ticks by default",
            "Turn OFF so everyone sees gray ticks when you read their messages in OnyxHub, while you still see double colored ticks when they read yours. You can override individual chats anytime.",
            &mut app.settings.send_read_receipts,
            &mut app.dirty,
        );
        if prev_send_read && !app.settings.send_read_receipts && app.settings.keep_receiving_read_receipts
        {
            app.ensure_server_read_receipts_for_connected_accounts();
        }
        let prev_keep_rx = app.settings.keep_receiving_read_receipts;
        toggle_row(
            ui,
            palette,
            "Always see others' colored ticks",
            "Keeps WhatsApp's server delivering others' read ticks to you even when you hide your own blue ticks for some or all people.",
            &mut app.settings.keep_receiving_read_receipts,
            &mut app.dirty,
        );
        if !prev_keep_rx && app.settings.keep_receiving_read_receipts {
            app.ensure_server_read_receipts_for_connected_accounts();
        }
        let override_count: usize = app
            .accounts
            .iter()
            .flat_map(|a| a.chats.iter())
            .filter(|c| c.read_receipt_mode != crate::model::ReadReceiptMode::Default)
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if ui.button("Hide my ticks for all").clicked() {
                app.set_all_chats_read_receipt_mode(true);
            }
            if ui.button("Blue ticks for all").clicked() {
                app.set_all_chats_read_receipt_mode(false);
            }
            if override_count > 0 {
                ui.label(
                    RichText::new(format!("{override_count} per-chat custom rule(s)"))
                        .size(11.5)
                        .color(palette.dim),
                );
            }
        });
        let server_disabled_any = app
            .accounts
            .iter()
            .any(|a| app.link_status(a.id).is_connected() && app.server_read_receipts.get(&a.id) == Some(&false));
        if server_disabled_any {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("WhatsApp server read receipts are currently OFF on this account, so other people's colored ticks won't reach you yet.")
                        .size(11.5)
                        .color(palette.warning),
                );
                if ui.button("Enable receiving colored ticks").clicked() {
                    app.ensure_server_read_receipts_for_connected_accounts();
                }
            });
        }
        let mut hide_online = app.settings.hide_my_online_status;
        toggle_row(
            ui,
            palette,
            "Hide my Online & Last Seen status",
            "Stops OnyxHub from announcing when you come online while still letting you view other people's Last Seen and Online status.",
            &mut hide_online,
            &mut app.dirty,
        );
        if hide_online != app.settings.hide_my_online_status {
            app.set_hide_my_online_status(hide_online);
        }
        let prev_keep_last_seen = app.settings.keep_seeing_others_last_seen;
        toggle_row(
            ui,
            palette,
            "Always see others' Last Seen & Online",
            "Keeps WhatsApp sharing Contacts last-seen updates with your account so other people's Last Seen stays visible to you.",
            &mut app.settings.keep_seeing_others_last_seen,
            &mut app.dirty,
        );
        if !prev_keep_last_seen && app.settings.keep_seeing_others_last_seen {
            app.ensure_server_last_seen_for_connected_accounts();
        }
        let last_seen_disabled_any = app
            .accounts
            .iter()
            .any(|a| app.link_status(a.id).is_connected() && app.server_last_seen.get(&a.id) == Some(&false));
        if last_seen_disabled_any {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("WhatsApp server Last Seen is currently set to Nobody on this account, so other people's Last Seen won't be delivered yet.")
                        .size(11.5)
                        .color(palette.warning),
                );
                if ui.button("Enable seeing others' last seen").clicked() {
                    app.ensure_server_last_seen_for_connected_accounts();
                }
            });
        }
        toggle_row(
            ui,
            palette,
            "Enter key sends message",
            "Press Enter to send (Shift+Enter adds a new line). Turn off on phones to use Enter for new lines.",
            &mut app.settings.enter_to_send,
            &mut app.dirty,
        );
    });

    settings_card(ui, palette, "Backup & Restore", |ui| {
        ui.label(
            RichText::new("Export your settings, quick replies, scheduled messages, reminders, and local chat archive into a single file to move to another computer.")
                .size(12.0)
                .color(palette.secondary),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Export Backup (.json)")
                            .size(12.0)
                            .strong()
                            .color(palette.on_accent),
                    )
                    .fill(palette.accent)
                    .corner_radius(CornerRadius::same(8)),
                )
                .clicked()
            {
                app.export_backup();
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Restore from Backup…")
                            .size(12.0)
                            .color(palette.text),
                    )
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(8)),
                )
                .clicked()
            {
                app.start_restore_backup();
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut app.backup_password_input)
                    .password(true)
                    .desired_width(ui.available_width().min(170.0).max(90.0))
                    .hint_text("Backup password…"),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Export Encrypted (.obsbackup)")
                            .size(12.0)
                            .strong()
                            .color(palette.text),
                    )
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(8)),
                )
                .clicked()
            {
                app.export_encrypted_backup();
            }
        });
    });

    settings_card(ui, palette, "Translation & Voice Transcription", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Translate messages to:")
                    .size(12.5)
                    .color(palette.text),
            );
            for (code, label) in [
                ("en", "EN"),
                ("tr", "TR"),
                ("es", "ES"),
                ("de", "DE"),
                ("fr", "FR"),
                ("ar", "AR"),
                ("ja", "JA"),
                ("zh", "ZH"),
            ] {
                let active = app.settings.translate_target_lang == code;
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(11.0).color(if active {
                            palette.on_accent
                        } else {
                            palette.text
                        }))
                        .fill(if active {
                            palette.accent
                        } else {
                            palette.surface
                        })
                        .corner_radius(CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    app.settings.translate_target_lang = code.to_owned();
                    app.dirty = true;
                }
            }
        });
        ui.add_space(6.0);
        let narrow = ui.available_width() < 420.0;
        if narrow {
            ui.label(
                RichText::new("Whisper API URL")
                    .size(12.5)
                    .color(palette.text),
            );
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.whisper_api_url)
                        .desired_width(ui.available_width())
                        .hint_text("Optional — leave empty for local whisper-cli"),
                )
                .changed()
            {
                app.dirty = true;
            }
            ui.label(
                RichText::new("Whisper API Key")
                    .size(12.5)
                    .color(palette.text),
            );
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.whisper_api_key)
                        .password(true)
                        .desired_width(ui.available_width())
                        .hint_text("Optional bearer token"),
                )
                .changed()
            {
                app.dirty = true;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Whisper API URL")
                        .size(12.5)
                        .color(palette.text),
                );
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.whisper_api_url)
                            .desired_width(ui.available_width().min(290.0).max(80.0))
                            .hint_text("Optional — leave empty to use local whisper-cli"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Whisper API Key")
                        .size(12.5)
                        .color(palette.text),
                );
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.whisper_api_key)
                            .password(true)
                            .desired_width(ui.available_width().min(290.0).max(80.0))
                            .hint_text("Optional bearer token"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }
    });

    settings_card(ui, palette, "Downloads", |ui| {
        if ui.available_width() < 420.0 {
            ui.label(
                RichText::new("Download folder")
                    .size(13.0)
                    .color(palette.text),
            );
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.download_folder)
                        .desired_width(ui.available_width()),
                )
                .changed()
            {
                app.dirty = true;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Download folder")
                        .size(13.0)
                        .color(palette.text),
                );
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.download_folder)
                            .desired_width(ui.available_width().min(300.0).max(80.0)),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }
        #[cfg(not(target_os = "android"))]
        {
            ui.add_space(6.0);
            if ui.available_width() < 460.0 {
                ui.label(
                    RichText::new("Web apps proxy")
                        .size(13.0)
                        .color(palette.text),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            TextEdit::singleline(&mut app.settings.webview_proxy_url)
                                .desired_width(ui.available_width().min(240.0).max(90.0))
                                .hint_text("Optional: socks5://127.0.0.1:1080 or http://..."),
                        )
                        .changed()
                    {
                        app.dirty = true;
                    }
                    if ui.button("Apply & Reload").clicked() {
                        app.teams.close_all();
                        app.dirty = true;
                        app.push_toast(
                            "Proxy Updated",
                            "Embedded web apps will reconnect with the updated proxy setting.",
                            "Network",
                        );
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Web apps proxy")
                            .size(13.0)
                            .color(palette.text),
                    );
                    if ui
                        .add(
                            TextEdit::singleline(&mut app.settings.webview_proxy_url)
                                .desired_width(
                                    (ui.available_width() - 120.0).min(260.0).max(80.0),
                                )
                                .hint_text("Optional: socks5://127.0.0.1:1080 or http://..."),
                        )
                        .changed()
                    {
                        app.dirty = true;
                    }
                    if ui.button("Apply & Reload").clicked() {
                        app.teams.close_all();
                        app.dirty = true;
                        app.push_toast(
                            "Proxy Updated",
                            "Embedded web apps will reconnect with the updated proxy setting.",
                            "Network",
                        );
                    }
                });
            }
            ui.label(
                RichText::new("Leave blank for direct connection. Useful if your ISP resets TLS connections to sites like Discord.")
                    .size(11.0)
                    .color(palette.dim),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new("Custom CSS for web apps")
                    .size(13.0)
                    .color(palette.text),
            );
            if ui
                .add(
                    TextEdit::multiline(&mut app.settings.custom_web_css)
                        .desired_rows(3)
                        .desired_width(ui.available_width().max(120.0))
                        .font(egui::FontId::monospace(11.5))
                        .hint_text("Optional CSS applied to embedded web apps (e.g. body { font-size: 15px; })"),
                )
                .changed()
            {
                app.dirty = true;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Apply Custom CSS & Reload").clicked() {
                    app.teams.close_all();
                    app.dirty = true;
                    app.push_toast(
                        "Custom CSS Saved",
                        "Embedded web apps will reload with your styling.",
                        "Network",
                    );
                }
                if !app.settings.custom_web_css.is_empty() && ui.button("Clear CSS").clicked() {
                    app.settings.custom_web_css.clear();
                    app.teams.close_all();
                    app.dirty = true;
                }
            });
        }
    });
}

fn page_diagnostics_about(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "About OnyxHub", |ui| {
        ui.label(
            RichText::new(concat!("OnyxHub v", env!("CARGO_PKG_VERSION")))
                .size(15.0)
                .strong()
                .color(palette.text),
        );
        ui.label(
            RichText::new(if cfg!(target_os = "android") {
                "A fast native multi-account messaging app with an ultra-dark obsidian interface and live WhatsApp sync."
            } else {
                "A fast native Rust multi-account messaging client with an ultra-dark obsidian interface, live WhatsApp sync, and desktop tray integration."
            })
            .size(12.5)
            .color(palette.secondary),
        );
        ui.horizontal_wrapped(|ui| {
            if !cfg!(target_os = "android") {
                if ui.button("Keyboard Shortcuts (Ctrl+/)").clicked() {
                    app.shortcuts_open = true;
                }
            }
            let checking = matches!(
                app.update_state,
                crate::desktop_services::UpdateCheckState::Checking
            );
            if ui
                .add_enabled(
                    !checking,
                    egui::Button::new(if checking {
                        "Checking GitHub…"
                    } else {
                        "Check for Updates"
                    }),
                )
                .clicked()
            {
                app.check_for_updates(true);
            }
        });
        ui.add_space(6.0);
        match app.update_state.clone() {
            crate::desktop_services::UpdateCheckState::Idle => {}
            crate::desktop_services::UpdateCheckState::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.label(
                        RichText::new("Checking GitHub Releases for newer versions…")
                            .size(12.0)
                            .color(palette.secondary),
                    );
                });
            }
            crate::desktop_services::UpdateCheckState::UpToDate { latest_tag } => {
                ui.label(
                    RichText::new(format!(
                        "Up to date — latest GitHub release is {latest_tag}."
                    ))
                    .size(12.0)
                    .color(palette.accent),
                );
            }
            crate::desktop_services::UpdateCheckState::UpdateAvailable {
                latest_tag,
                release_url,
                notes,
                download_url,
                asset_name,
            } => {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.2, palette.accent))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("Update Available: {latest_tag}"))
                                .size(13.0)
                                .strong()
                                .color(palette.accent),
                        );
                        if let Some(name) = asset_name.as_deref() {
                            ui.label(
                                RichText::new(format!("Package: {name}"))
                                    .size(11.5)
                                    .color(palette.secondary),
                            );
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if let Some(url) = download_url.clone() {
                                let name = asset_name
                                    .clone()
                                    .unwrap_or_else(|| "onyxhub-update".to_owned());
                                match &app.update_download_state {
                                    crate::desktop_services::UpdateDownloadState::Downloading(msg) => {
                                        ui.label(
                                            RichText::new(format!("Downloading {msg}…"))
                                                .size(12.0)
                                                .color(palette.accent),
                                        );
                                    }
                                    crate::desktop_services::UpdateDownloadState::Ready(path) => {
                                        let path = path.clone();
                                        let btn_lbl = if cfg!(target_os = "android") {
                                            "Install APK"
                                        } else {
                                            "Open Update Package"
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(btn_lbl)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(palette.on_accent),
                                                )
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(8)),
                                            )
                                            .clicked()
                                        {
                                            if cfg!(target_os = "android") {
                                                if !crate::android_bridge::android_install_apk(
                                                    &path.to_string_lossy(),
                                                ) {
                                                    app.push_toast(
                                                        "Install Permission Needed",
                                                        "Allow OnyxHub to install unknown apps, then tap Install APK again.",
                                                        "Updater",
                                                    );
                                                }
                                            } else {
                                                crate::desktop_services::open_local_file(&path);
                                            }
                                        }
                                    }
                                    _ => {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(if cfg!(target_os = "android") {
                                                        "Download APK"
                                                    } else {
                                                        "Download & Install"
                                                    })
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.on_accent),
                                                )
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(8)),
                                            )
                                            .clicked()
                                        {
                                            app.start_one_tap_update(url, name);
                                        }
                                    }
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Open Download Page")
                                            .size(12.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.outline_strong))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                let _ = app.teams.open_in_system_browser(&release_url);
                            }
                        });
                        if let crate::desktop_services::UpdateDownloadState::Error(err) =
                            &app.update_download_state
                        {
                            ui.add_space(4.0);
                            ui.label(RichText::new(err).size(11.5).color(palette.danger));
                        }
                        if !notes.is_empty() {
                            let preview: String = notes.chars().take(360).collect();
                            ui.add_space(4.0);
                            ui.label(RichText::new(preview).size(11.5).color(palette.secondary));
                        }
                    });
            }
            crate::desktop_services::UpdateCheckState::Error(err) => {
                ui.label(
                    RichText::new(format!("Update check notice: {err}"))
                        .size(11.5)
                        .color(palette.warning),
                );
            }
        }
    });

    settings_card(ui, palette, "Activity Log", |ui| {
        Frame::new()
            .fill(palette.window)
            .stroke(Stroke::new(1.0, palette.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ScrollArea::vertical()
                    .id_salt("diag-log-scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        for entry in app.logs.iter().rev() {
                            ui.label(
                                RichText::new(format!(
                                    "[{}] {}  {}",
                                    entry.time, entry.level, entry.message
                                ))
                                .size(11.5)
                                .monospace()
                                .color(palette.secondary),
                            );
                        }
                    });
            });
    });
}
