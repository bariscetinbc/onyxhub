use chrono::TimeZone;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Window, pos2, vec2,
};

use crate::app::{ACCOUNT_SWATCHES, ObsidianApp, swatch_index_for_provider};
use crate::model::{AccountProvider, MainView};
use crate::theme::{
    Icon, Palette, click_ripple, icon_button, lerp_color, paint_avatar, paint_icon,
    paint_provider_badge, pill_chip, toggle_switch,
};

#[allow(clippy::too_many_arguments)]
fn compute_modal_inner_size(
    screen_w: f32,
    screen_h: f32,
    safe_top: f32,
    safe_bottom: f32,
    max_w: f32,
    max_h: f32,
    margin_x: f32,
    margin_y: f32,
    has_title_bar: bool,
) -> egui::Vec2 {
    let title_h = if has_title_bar { 34.0 } else { 0.0 };
    let avail_w = (screen_w - 16.0 - margin_x * 2.0 - 2.0).max(140.0);
    let avail_h = (screen_h - safe_top - safe_bottom - 20.0 - title_h - margin_y * 2.0 - 2.0)
        .max(120.0);
    vec2(avail_w.min(max_w), avail_h.min(max_h))
}

fn responsive_modal_size_for_frame(
    ctx: &egui::Context,
    max_w: f32,
    max_h: f32,
    margin_x: f32,
    margin_y: f32,
    has_title_bar: bool,
) -> egui::Vec2 {
    let r = ctx.content_rect();
    let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    compute_modal_inner_size(
        r.width(),
        r.height(),
        safe_top,
        safe_bottom,
        max_w,
        max_h,
        margin_x,
        margin_y,
        has_title_bar,
    )
}

#[allow(clippy::too_many_arguments)]
fn show_sheet_or_window(
    ctx: &egui::Context,
    title: &str,
    max_w: f32,
    max_h: f32,
    corner_r: u8,
    margin: i8,
    fill: Color32,
    palette: &Palette,
    open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
    if is_mobile {
        let screen = ctx.content_rect();
        let scrim = egui::Area::new(egui::Id::unique(("mobile-modal-scrim", title)))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 145),
                );
                resp
            })
            .inner;
        if scrim.clicked() {
            *open = false;
        }
        let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
        let outer_max_w = screen.width().min(max_w.max(520.0)).max(180.0);
        let sheet_w = (outer_max_w - 34.0).max(140.0);
        let avail_h = (screen.height() - safe_top - safe_bottom - 48.0).max(120.0);
        let sheet_h = avail_h.min((max_h + 72.0).max(300.0));
        let mut close_btn = false;
        Window::new(title)
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0))
            .fixed_size(vec2(sheet_w, sheet_h))
            .frame(
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius {
                        nw: 24,
                        ne: 24,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin {
                        left: 16,
                        right: 16,
                        top: 12,
                        bottom: (safe_bottom.round() as i8).saturating_add(14),
                    }),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (hr, _) = ui.allocate_exact_size(vec2(38.0, 6.0), Sense::hover());
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(hr.center(), vec2(36.0, 4.0)),
                        CornerRadius::same(2),
                        palette.outline_strong,
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let title_w = (sheet_w - 46.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(title_w, 0.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_max_width(title_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).size(18.0).strong().color(palette.text),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, palette, Icon::Close, 36.0, false, "Close").clicked() {
                            close_btn = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt(("mobile-modal-scroll", title))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        ui.set_max_width(inner_w);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        add_contents(ui);
                    });
            });
        if close_btn {
            *open = false;
        }
    } else {
        Window::new(title)
            .open(open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(responsive_modal_size_for_frame(
                ctx,
                max_w,
                max_h,
                margin as f32,
                margin as f32,
                true,
            ))
            .frame(
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(corner_r))
                    .inner_margin(Margin::same(margin)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                add_contents(ui);
            });
    }
}

pub fn show_all(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    show_link_device_modal(app, ctx, palette);
    show_phone_dialog(app, ctx, palette);
    show_account_form(app, ctx, palette);
    show_downloads_drawer(app, ctx, palette);
    show_shortcuts_dialog(app, ctx, palette);
    show_floating_monitor(app, ctx, palette);
    show_quick_switcher(app, ctx, palette);
    show_starred_messages_modal(app, ctx, palette);
    show_unified_inbox_modal(app, ctx, palette);
    show_attachment_preview_modal(app, ctx, palette);
    show_image_lightbox(app, ctx, palette);
    show_message_info_modal(app, ctx, palette);
    show_forward_modal(app, ctx, palette);
    show_poll_modal(app, ctx, palette);
    show_location_modal(app, ctx, palette);
    show_new_group_modal(app, ctx, palette);
    show_status_modal(app, ctx, palette);
    show_scheduled_reminders_modal(app, ctx, palette);
    show_encrypted_backup_modal(app, ctx, palette);
    show_incoming_share_modal(app, ctx, palette);
    show_toasts(app, ctx, palette);
    show_lock_screen(app, ctx, palette);
}

/// Live WhatsApp QR code & 8-character phone pairing modal (per isolated account).
fn show_link_device_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(acc_id) = app.link_modal_account_id else {
        return;
    };
    let acc_name = app
        .accounts
        .iter()
        .find(|a| a.id == acc_id)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| format!("Account #{acc_id}"));
    let status = app.link_status(acc_id);

    let mut open = true;
    let mut trigger_connect = false;
    let mut trigger_pair_phone: Option<String> = None;
    let mut trigger_logout = false;
    let mut trigger_disconnect = false;

    show_sheet_or_window(
        ctx,
        &format!("Link WhatsApp · {acc_name}"),
        430.0,
        440.0,
        16,
        20,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 7.0;
                match &status {
                    crate::live::LiveLinkStatus::Connecting => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Connecting to WhatsApp…")
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("Negotiating encrypted companion session and requesting QR code.")
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    }
                    crate::live::LiveLinkStatus::RequestingPairCode { phone } => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Requesting a code for +{phone}…"))
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                    }
                    crate::live::LiveLinkStatus::Paired { .. } => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Linked. Waiting for your chats…")
                                .size(15.0)
                                .strong()
                                .color(palette.accent),
                        );
                    }
                    crate::live::LiveLinkStatus::QrCode(qr_payload) => {
                        if !app.pair_use_phone_mode && !cfg!(target_os = "android") {
                            let qr_px = (ui.available_height() - 135.0).clamp(140.0, 192.0);
                            render_qr_card_sized(ui, qr_payload, qr_px);
                            ui.label(
                                RichText::new("Scan with WhatsApp on your phone")
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Settings > Linked devices > Link a device > Point your camera here",
                                )
                                .size(11.8)
                                .color(palette.secondary),
                            );
                            if ui
                                .button(
                                    RichText::new("Link with phone number instead")
                                        .size(12.0)
                                        .color(palette.accent),
                                )
                                .clicked()
                            {
                                app.pair_use_phone_mode = true;
                            }
                        } else {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Link with Phone Number")
                                    .size(15.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Enter your WhatsApp phone number with country code (digits only, e.g. 905551234567).",
                                )
                                .size(12.0)
                                .color(palette.secondary),
                            );
                            ui.add(
                                TextEdit::singleline(&mut app.pair_phone_input)
                                    .desired_width((ui.available_width() - 16.0).clamp(160.0, 240.0))
                                    .hint_text("+1 555 123 4567"),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Get 8-Character Code")
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    trigger_pair_phone = Some(app.pair_phone_input.clone());
                                }
                                if ui.button("Back to QR").clicked() {
                                    app.pair_use_phone_mode = false;
                                }
                            });
                        }
                    }
                    crate::live::LiveLinkStatus::PairCode { code, phone } => {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Enter this code on your phone")
                                .size(15.5)
                                .strong()
                                .color(palette.text),
                        );
                        if !phone.is_empty() {
                            ui.label(
                                RichText::new(format!("Pairing +{phone}"))
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        }
                        let formatted = if code.is_ascii() && code.len() == 8 && !code.contains('-') {
                            format!("{}-{}", &code[..4], &code[4..])
                        } else {
                            code.clone()
                        };
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.5, palette.accent))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(20, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&formatted)
                                        .size(26.0)
                                        .monospace()
                                        .strong()
                                        .color(palette.accent),
                                );
                            });
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Copy Code")
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(code.clone());
                            crate::android_bridge::copy_to_clipboard(code);
                        }
                        ui.label(
                            RichText::new(
                                "WhatsApp > Settings > Linked devices > Link a device > Link with phone number instead",
                            )
                            .size(11.8)
                            .color(palette.secondary),
                        );
                        if ui.button("Switch back to QR").clicked() {
                            app.pair_use_phone_mode = false;
                            trigger_connect = true;
                        }
                    }
                    crate::live::LiveLinkStatus::Connected { jid } => {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Connected Live to WhatsApp")
                                .size(17.0)
                                .strong()
                                .color(palette.accent),
                        );
                        if let Some(j) = jid {
                            ui.label(
                                RichText::new(crate::live::friendly_jid_name(j))
                                    .size(13.0)
                                    .color(palette.text),
                            );
                        }
                        ui.label(
                            RichText::new(
                                "Your messages and conversations are synced in real time in this account's isolated session.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Pause Connection").clicked() {
                                trigger_disconnect = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Log Out & Clear Chats")
                                            .color(palette.danger),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.danger))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                trigger_logout = true;
                            }
                        });
                    }
                    crate::live::LiveLinkStatus::Disconnected(reason) => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Reconnecting to WhatsApp…")
                                .size(15.0)
                                .strong()
                                .color(palette.warning),
                        );
                        ui.label(RichText::new(reason).size(11.5).color(palette.secondary));
                        if ui.button("Reconnect Now").clicked() {
                            trigger_connect = true;
                        }
                    }
                    crate::live::LiveLinkStatus::Error(err) => {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Could not link WhatsApp")
                                .size(15.5)
                                .strong()
                                .color(palette.danger),
                        );
                        ui.label(RichText::new(err).size(12.0).color(palette.secondary));
                        ui.add_space(6.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Try Again")
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            trigger_connect = true;
                        }
                    }
                    crate::live::LiveLinkStatus::Offline
                    | crate::live::LiveLinkStatus::LoggedOut => {
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(format!("Link '{acc_name}' to WhatsApp"))
                                .size(16.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new(
                                "This account uses its own isolated SQLite session so you can stay linked to multiple WhatsApp numbers simultaneously.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(8.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Generate Live QR Code")
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            trigger_connect = true;
                        }
                    }
                }
            });
        },
    );

    if !open {
        app.link_modal_account_id = None;
    }
    if trigger_connect {
        app.start_live_connect(acc_id, true);
    }
    if let Some(phone) = trigger_pair_phone {
        app.request_pair_code(acc_id, phone);
    }
    if trigger_disconnect {
        app.disconnect_live(acc_id);
    }
    if trigger_logout {
        app.logout_live(acc_id);
    }
}

pub fn render_qr_card_sized(ui: &mut Ui, payload: &str, card_px: f32) {
    let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) else {
        ui.label("Encoding QR code…");
        return;
    };
    let dim = code.width();
    let quiet = 3usize;
    let total = dim + quiet * 2;
    let cell = card_px / total as f32;

    let (rect, _) = ui.allocate_exact_size(vec2(card_px, card_px), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), Color32::WHITE);

    for y in 0..dim {
        for x in 0..dim {
            if code[(x, y)] == qrcode::Color::Dark {
                let min = pos2(
                    rect.left() + (x + quiet) as f32 * cell,
                    rect.top() + (y + quiet) as f32 * cell,
                );
                let r = egui::Rect::from_min_size(min, vec2(cell + 0.3, cell + 0.3));
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgb(0x09, 0x0d, 0x10),
                );
            }
        }
    }
}

/// Contacts Directory & New Chat modal (Ctrl+M).
fn show_phone_dialog(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.phone_dialog.open {
        return;
    }
    let mut open = app.phone_dialog.open;
    let mut submit = false;
    let mut cancel = false;
    let mut picked_contact: Option<(u64, String, String)> = None;
    let mut sync_contacts_accs: Vec<u64> = Vec::new();

    let active_wa_id = app
        .accounts
        .iter()
        .find(|a| a.id == app.active_account_id && a.provider == AccountProvider::WhatsApp)
        .or_else(|| {
            app.accounts
                .iter()
                .find(|a| a.enabled && a.provider == AccountProvider::WhatsApp)
        })
        .map(|a| a.id)
        .unwrap_or(app.active_account_id);
    let show_all_wa = app.settings.unified_chat;
    let sync_target_ids: Vec<u64> = if show_all_wa {
        let connected_wa: Vec<u64> = app
            .accounts
            .iter()
            .filter(|a| {
                a.enabled
                    && a.provider == AccountProvider::WhatsApp
                    && app.link_status(a.id).is_connected()
            })
            .map(|a| a.id)
            .collect();
        if connected_wa.is_empty() {
            vec![active_wa_id]
        } else {
            connected_wa
        }
    } else {
        vec![active_wa_id]
    };
    let is_syncing = if show_all_wa {
        app.accounts.iter().any(|a| {
            a.enabled
                && a.provider == AccountProvider::WhatsApp
                && app.contacts_sync_inflight.contains(&a.id)
        })
    } else {
        app.contacts_sync_inflight.contains(&active_wa_id)
    };

    let mut all_contacts: Vec<(crate::app::SyncedContactEntry, String)> = Vec::new();
    for acc in &app.accounts {
        if !acc.enabled || acc.provider != AccountProvider::WhatsApp {
            continue;
        }
        if !show_all_wa && acc.id != active_wa_id {
            continue;
        }
        let acc_name = acc.name.clone();
        for c in crate::app::collect_synced_contacts(acc) {
            all_contacts.push((c, acc_name.clone()));
        }
    }
    if show_all_wa {
        all_contacts.sort_by(|a, b| {
            a.0.name
                .to_lowercase()
                .cmp(&b.0.name.to_lowercase())
                .then_with(|| a.0.phone.cmp(&b.0.phone))
        });
    }
    let total_contacts = all_contacts.len();
    let cq = app.contacts_search.trim().to_lowercase();
    let filtered_contacts: Vec<(crate::app::SyncedContactEntry, String)> = if cq.is_empty() {
        all_contacts
    } else {
        all_contacts
            .into_iter()
            .filter(|(c, _)| {
                c.name.to_lowercase().contains(&cq)
                    || c.phone.to_lowercase().contains(&cq)
                    || c.jid.to_lowercase().contains(&cq)
            })
            .collect()
    };

    show_sheet_or_window(
        ctx,
        "Contacts & New Chat",
        440.0,
        480.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if pill_chip(
                    ui,
                    palette,
                    &format!("Contacts ({total_contacts})"),
                    None,
                    app.phone_dialog_tab == 0,
                )
                .clicked()
                {
                    app.phone_dialog_tab = 0;
                }
                if pill_chip(
                    ui,
                    palette,
                    "Phone Number",
                    None,
                    app.phone_dialog_tab == 1,
                )
                .clicked()
                {
                    app.phone_dialog_tab = 1;
                }
            });

            if app.phone_dialog_tab == 0 {
                ui.horizontal(|ui| {
                    let sync_btn_w = if is_syncing { 96.0 } else { 126.0 };
                    ui.add(
                        TextEdit::singleline(&mut app.contacts_search)
                            .desired_width((ui.available_width() - sync_btn_w - 8.0).max(110.0))
                            .hint_text("Search contacts by name or phone…"),
                    );
                    let lbl = if is_syncing {
                        "Syncing…"
                    } else {
                        "Sync from Phone"
                    };
                    if ui
                        .add_enabled(
                            !is_syncing,
                            egui::Button::new(
                                RichText::new(lbl).size(11.5).strong().color(palette.accent),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.accent))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .on_hover_text("Load full contact list from your connected phone")
                        .clicked()
                    {
                        sync_contacts_accs = sync_target_ids.clone();
                    }
                });

                let list_h = (ui.available_height() - 40.0).max(140.0);
                if filtered_contacts.is_empty() {
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(if total_contacts == 0 {
                                        if is_syncing {
                                            "Syncing contacts from your phone…"
                                        } else {
                                            "No contacts loaded yet"
                                        }
                                    } else {
                                        "No contacts match your search"
                                    })
                                    .size(13.0)
                                    .strong()
                                    .color(palette.secondary),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(if total_contacts == 0 {
                                        "Connect WhatsApp and click 'Sync from Phone', or use the Phone Number tab."
                                    } else {
                                        "Try another name or phone number."
                                    })
                                    .size(11.5)
                                    .color(palette.dim),
                                );
                            });
                        });
                } else {
                    let row_h = 50.0;
                    ScrollArea::vertical()
                        .id_salt("contacts-directory-scroll")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_h, filtered_contacts.len(), |ui, row_range| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for idx in row_range {
                                let (c, acc_name) = &filtered_contacts[idx];
                                let initials = crate::app::make_initials(&c.name);
                                let card = Frame::new()
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(9))
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            let (ar, _) = ui.allocate_exact_size(
                                                vec2(32.0, 32.0),
                                                Sense::hover(),
                                            );
                                            paint_avatar(
                                                ui.painter(),
                                                ar.center(),
                                                15.0,
                                                c.avatar_seed,
                                                &initials,
                                                false,
                                            );
                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new(&c.name)
                                                        .size(13.0)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                let sub = if show_all_wa {
                                                    format!("{} · {acc_name}", c.phone)
                                                } else {
                                                    c.phone.clone()
                                                };
                                                ui.label(
                                                    RichText::new(sub)
                                                        .size(11.0)
                                                        .color(palette.dim),
                                                );
                                            });
                                            if c.existing_chat_id.is_some() {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        Frame::new()
                                                            .fill(palette.accent_dim)
                                                            .corner_radius(CornerRadius::same(6))
                                                            .inner_margin(Margin::symmetric(6, 2))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new("Chat")
                                                                        .size(10.0)
                                                                        .strong()
                                                                        .color(palette.accent),
                                                                );
                                                            });
                                                    },
                                                );
                                            }
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                if card.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if card.clicked() {
                                    picked_contact =
                                        Some((c.account_id, c.jid.clone(), c.name.clone()));
                                }
                            }
                        });
                }

                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            cancel = true;
                        }
                    });
                });
            } else {
                ui.label(
                    RichText::new(
                        "Start a conversation without saving the contact to your address book.",
                    )
                    .size(12.5)
                    .color(palette.secondary),
                );

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Country").size(11.5).color(palette.dim));
                        ui.add(
                            TextEdit::singleline(&mut app.phone_dialog.country_code)
                                .desired_width(68.0)
                                .hint_text("+1"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Phone number").size(11.5).color(palette.dim));
                        ui.add(
                            TextEdit::singleline(&mut app.phone_dialog.phone_number)
                                .desired_width((ui.available_width() - 6.0).clamp(110.0, 275.0))
                                .hint_text("555 019 8822"),
                        );
                    });
                });

                ui.label(
                    RichText::new("Initial message (optional)")
                        .size(11.5)
                        .color(palette.dim),
                );
                ui.add(
                    TextEdit::multiline(&mut app.phone_dialog.initial_message)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Hello! Reaching out regarding…"),
                );

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Open Chat").strong().color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            submit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            }
        },
    );

    app.phone_dialog.open = open && !cancel;
    for (idx, aid) in sync_contacts_accs.into_iter().enumerate() {
        app.request_contacts_sync(aid, idx == 0);
    }
    if let Some((aid, jid, cname)) = picked_contact {
        app.open_or_start_chat_with_contact(aid, &jid, &cname);
        app.contacts_search.clear();
        app.phone_dialog.open = false;
    }
    if submit {
        let cc = app.phone_dialog.country_code.clone();
        let num = app.phone_dialog.phone_number.clone();
        let msg = app.phone_dialog.initial_message.clone();
        if !num.trim().is_empty() {
            app.open_chat_by_phone(&cc, &num, &msg);
            app.phone_dialog.phone_number.clear();
            app.phone_dialog.initial_message.clear();
            app.phone_dialog.open = false;
        }
    }
}

/// Revamped Add / Edit Account Studio modal (Ctrl+U):
/// visual 3x3 messaging service picker, live badge preview, brand swatches, and isolated profile details.
fn show_account_form(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.account_form.open {
        return;
    }
    let mut open = app.account_form.open;
    let mut commit = false;
    let mut cancel = false;
    let mut delete_this: Option<u64> = None;
    let editing_id = app.account_form.editing_id;
    let is_creating = editing_id.is_none();
    let title = if is_creating {
        "Add Messaging Account"
    } else {
        "Edit Account Profile"
    };
    let modal_size = if is_creating {
        vec2(564.0, 606.0)
    } else {
        vec2(450.0, 356.0)
    };

    show_sheet_or_window(
        ctx,
        title,
        modal_size.x,
        modal_size.y,
        16,
        20,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 11.0;

            let selected_provider = app.account_form.provider;
            let swatch_rgb = ACCOUNT_SWATCHES[app.account_form.color_idx % ACCOUNT_SWATCHES.len()];
            let swatch_col = Color32::from_rgb(swatch_rgb[0], swatch_rgb[1], swatch_rgb[2]);
            let preview_name = if app.account_form.name.trim().is_empty() {
                selected_provider.short_label().to_owned()
            } else {
                app.account_form.name.trim().to_owned()
            };

            // Live Account Preview Strip
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (prev_r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        ui.painter()
                            .rect_filled(prev_r, CornerRadius::same(11), palette.panel);
                        ui.painter().rect_stroke(
                            prev_r,
                            CornerRadius::same(11),
                            Stroke::new(1.4, swatch_col),
                            StrokeKind::Inside,
                        );
                        paint_provider_badge(
                            ui.painter(),
                            prev_r.center(),
                            13.0,
                            selected_provider,
                            swatch_col,
                            app.account_form.enabled,
                        );
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(&preview_name)
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            let sub = if selected_provider.is_web_app() {
                                format!("{} · Isolated dark web app", selected_provider.label())
                            } else {
                                "WhatsApp · Native live companion session".to_owned()
                            };
                            ui.label(RichText::new(sub).size(11.5).color(palette.secondary));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            Frame::new()
                                .fill(lerp_color(palette.panel, swatch_col, 0.24))
                                .stroke(Stroke::new(1.0, swatch_col))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(if selected_provider.is_web_app() {
                                            "Web App"
                                        } else {
                                            "Native"
                                        })
                                        .size(10.5)
                                        .strong()
                                        .color(lerp_color(swatch_col, Color32::WHITE, 0.42)),
                                    );
                                });
                        });
                    });
                });

            // Visual 2x5 Messaging Service Picker Grid (shown when adding a new account)
            if is_creating {
                ui.label(
                    RichText::new("1. Choose a messaging app")
                        .size(12.2)
                        .strong()
                        .color(palette.secondary),
                );
                let providers = AccountProvider::all();
                let tile_cols = if ui.available_width() < 340.0 { 1 } else { 2 };
                let tile_w = if tile_cols == 1 {
                    ui.available_width().floor().max(120.0)
                } else {
                    ((ui.available_width() - 8.0) / 2.0).floor().max(120.0)
                };
                let tile_h = 42.0;
                egui::Grid::new("provider-picker-grid")
                    .num_columns(tile_cols)
                    .spacing(vec2(8.0, 7.0))
                    .show(ui, |ui| {
                        for (idx, &prov) in providers.iter().enumerate() {
                            let sel = app.account_form.provider == prov;
                            let rgb = prov.brand_rgb();
                            let bcol = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(tile_w, tile_h), Sense::click());

                            if ui.is_rect_visible(rect) {
                                let h_t = ctx.animate_bool_with_time(
                                    resp.id.with("h"),
                                    resp.hovered(),
                                    0.12,
                                );
                                let s_t = ctx.animate_bool_with_time(resp.id.with("s"), sel, 0.16);
                                let p_t = ctx.animate_bool_with_time(
                                    resp.id.with("p"),
                                    resp.is_pointer_button_down_on(),
                                    0.07,
                                );
                                let ripple = click_ripple(ctx, resp.id, resp.clicked());
                                let draw_r = rect.shrink(p_t * 1.4);

                                let idle_bg = lerp_color(palette.panel, palette.surface_hover, h_t);
                                let sel_bg = lerp_color(palette.surface, bcol, 0.16);
                                let bg = lerp_color(idle_bg, sel_bg, s_t);
                                ui.painter().rect_filled(draw_r, CornerRadius::same(11), bg);

                                let border_col = lerp_color(
                                    lerp_color(palette.outline, palette.outline_strong, h_t),
                                    bcol,
                                    s_t,
                                );
                                ui.painter().rect_stroke(
                                    draw_r,
                                    CornerRadius::same(11),
                                    Stroke::new(1.0 + s_t * 0.7, border_col),
                                    StrokeKind::Inside,
                                );

                                if let Some(rt) = ripple {
                                    let ease = 1.0 - (1.0 - rt).powi(3);
                                    let alpha = ((1.0 - ease) * 145.0) as u8;
                                    let rc = Color32::from_rgba_unmultiplied(
                                        bcol.r(),
                                        bcol.g(),
                                        bcol.b(),
                                        alpha,
                                    );
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(11),
                                        Stroke::new(1.6, rc),
                                        StrokeKind::Inside,
                                    );
                                }

                                let icon_c = pos2(draw_r.left() + 23.0, draw_r.center().y);
                                paint_provider_badge(
                                    ui.painter(),
                                    icon_c,
                                    12.0 + h_t * 0.6,
                                    prov,
                                    bcol,
                                    true,
                                );

                                let text_painter = ui.painter().with_clip_rect(draw_r.shrink(2.0));
                                text_painter.text(
                                    pos2(draw_r.left() + 45.0, draw_r.center().y - 6.5),
                                    Align2::LEFT_CENTER,
                                    prov.label(),
                                    FontId::proportional(12.8),
                                    palette.text,
                                );
                                text_painter.text(
                                    pos2(draw_r.left() + 45.0, draw_r.center().y + 8.0),
                                    Align2::LEFT_CENTER,
                                    prov.tagline(),
                                    FontId::proportional(10.5),
                                    palette.secondary,
                                );
                            }

                            if resp.on_hover_text(prov.label()).clicked() {
                                app.account_form.provider = prov;
                                app.account_form.color_idx = swatch_index_for_provider(prov);
                                if prov.is_web_app() {
                                    app.account_form.teams_url = prov.default_url().to_owned();
                                }
                            }

                            if (idx + 1) % tile_cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            }

            // Profile Details Form
            ui.label(
                RichText::new(if is_creating {
                    "2. Profile details"
                } else {
                    "Profile details"
                })
                .size(12.2)
                .strong()
                .color(palette.secondary),
            );

            let mut enter_pressed = false;
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new("Profile name (optional)")
                            .size(11.5)
                            .color(palette.dim),
                    );
                    let resp = ui.add(
                        TextEdit::singleline(&mut app.account_form.name)
                            .desired_width(f32::INFINITY)
                            .hint_text(app.account_form.provider.name_hint()),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_pressed = true;
                    }
                });
                cols[1].vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if app.account_form.provider.is_web_app() {
                        ui.label(RichText::new("Web App URL").size(11.5).color(palette.dim));
                        let resp = ui.add(
                            TextEdit::singleline(&mut app.account_form.teams_url)
                                .desired_width(f32::INFINITY)
                                .hint_text(app.account_form.provider.default_url()),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_pressed = true;
                        }
                    } else {
                        ui.label(
                            RichText::new("Phone label (optional)")
                                .size(11.5)
                                .color(palette.dim),
                        );
                        let resp = ui.add(
                            TextEdit::singleline(&mut app.account_form.phone)
                                .desired_width(f32::INFINITY)
                                .hint_text("+1 555 010 4000"),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_pressed = true;
                        }
                    }
                });
            });
            let custom_url_missing = app.account_form.provider == AccountProvider::CustomWeb
                && app
                    .account_form
                    .teams_url
                    .trim()
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .is_empty();
            if enter_pressed && !custom_url_missing {
                commit = true;
            }

            // Badge Color Swatches + Toggles Row
            ui.horizontal(|ui| {
                ui.label(RichText::new("Color").size(11.8).color(palette.secondary));
                for (idx, rgb) in ACCOUNT_SWATCHES.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let sel = app.account_form.color_idx == idx;
                    ui.painter()
                        .circle_filled(r.center(), if sel { 8.5 } else { 7.5 }, col);
                    if sel {
                        ui.painter().circle_stroke(
                            r.center(),
                            10.5,
                            Stroke::new(1.8, palette.text),
                        );
                    }
                    if resp.clicked() {
                        app.account_form.color_idx = idx;
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Enabled").size(12.2).color(palette.secondary));
                toggle_switch(ui, palette, &mut app.account_form.enabled);
                ui.add_space(16.0);
                ui.label(
                    RichText::new("Mute notifications")
                        .size(12.2)
                        .color(palette.secondary),
                );
                toggle_switch(ui, palette, &mut app.account_form.muted);
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(eid) = editing_id {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Delete Account")
                                    .size(12.5)
                                    .color(palette.danger),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.danger))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        delete_this = Some(eid);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let action_lbl = if is_creating {
                        format!("Add {}", app.account_form.provider.short_label())
                    } else {
                        "Save Changes".to_owned()
                    };
                    if ui
                        .add_enabled(
                            !custom_url_missing,
                            egui::Button::new(
                                RichText::new(action_lbl)
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .min_size(vec2(126.0, 32.0))
                            .fill(swatch_col)
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .on_disabled_hover_text(
                            "Enter a web app URL first (e.g. https://app.element.io)",
                        )
                        .clicked()
                    {
                        commit = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Cancel").size(12.5).color(palette.secondary),
                            )
                            .min_size(vec2(76.0, 32.0))
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        },
    );

    app.account_form.open = open && !cancel;
    if let Some(del_id) = delete_this {
        app.delete_account(del_id);
    } else if commit {
        app.commit_account_form();
    }
}

/// ZapZap Downloads Manager Drawer
fn show_downloads_drawer(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.downloads_open {
        return;
    }
    let mut open = app.downloads_open;
    let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
    let render_contents = |ui: &mut Ui, app: &mut ObsidianApp| {
        ui.horizontal(|ui| {
            let path_w = (ui.available_width() - 96.0).max(80.0);
            ui.allocate_ui_with_layout(
                vec2(path_w, 0.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(path_w);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Folder: {}", app.settings.download_folder))
                                .size(11.5)
                                .color(palette.dim),
                        )
                        .truncate(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !app.downloads.is_empty() && ui.small_button("Clear history").clicked() {
                    app.downloads.clear();
                    app.dirty = true;
                }
            });
        });
        ui.add_space(8.0);

        ScrollArea::vertical()
            .id_salt("downloads-drawer-scroll")
            .max_height(ui.available_height().max(90.0))
            .show(ui, |ui| {
                if app.downloads.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(
                                "No downloads yet. Click any file in a chat to save it.",
                            )
                            .size(12.5)
                            .color(palette.dim),
                        );
                    });
                }
                for item in &app.downloads {
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (ic, _) =
                                    ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                paint_icon(ui.painter(), ic, Icon::FileDoc, palette.accent);
                                ui.vertical(|ui| {
                                    ui.set_max_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        RichText::new(&item.filename)
                                            .size(12.8)
                                            .strong()
                                            .color(palette.text),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} · {}",
                                            item.size_label, item.account_name, item.timestamp
                                        ))
                                        .size(11.0)
                                        .color(palette.secondary),
                                    );
                                });
                            });
                        });
                    ui.add_space(5.0);
                }
            });
    };

    if is_mobile {
        show_sheet_or_window(
            ctx,
            "Downloads Manager",
            420.0,
            340.0,
            14,
            14,
            palette.overlay,
            palette,
            &mut open,
            |ui| render_contents(ui, app),
        );
    } else {
        let screen = ctx.content_rect();
        let win_size = responsive_modal_size_for_frame(ctx, 360.0, 290.0, 14.0, 14.0, true);
        let x_off = 66.0_f32.min((screen.width() - win_size.x - 40.0).max(8.0));
        Window::new("Downloads Manager")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::LEFT_BOTTOM, vec2(x_off, -16.0))
            .default_size(win_size)
            .frame(
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(ui.available_width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                render_contents(ui, app);
            });
    }
    app.downloads_open = open;
}

/// Preview, rotate, and add a caption before sending an attached or pasted image.
fn show_attachment_preview_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.attachment_preview_open {
        return;
    }
    let Some(att) = app.pending_attachment.clone() else {
        app.attachment_preview_open = false;
        return;
    };

    let mut open = app.attachment_preview_open;
    let mut do_send = false;
    let mut do_cancel = false;
    let mut do_rotate = false;

    let sz = att.bytes.len() as u64;
    let size_lbl = if sz >= 1_048_576 {
        format!("{:.1} MB", sz as f64 / 1_048_576.0)
    } else {
        format!("{} KB", (sz / 1024).max(1))
    };

    show_sheet_or_window(
        ctx,
        "Send Photo",
        480.0,
        470.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            let preview_tex = att
                .preview_path
                .as_deref()
                .and_then(|p| app.media_texture(ctx, p));
            let dims_lbl = preview_tex
                .as_ref()
                .map(|t| {
                    let s = t.size();
                    format!("{}x{} · ", s[0], s[1])
                })
                .unwrap_or_default();

            ui.horizontal(|ui| {
                let name_w = (ui.available_width() - 120.0).max(80.0);
                ui.allocate_ui_with_layout(
                    vec2(name_w, 0.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_max_width(name_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&att.filename)
                                    .size(13.0)
                                    .strong()
                                    .color(palette.text),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{dims_lbl}{size_lbl}"))
                            .size(11.5)
                            .color(palette.secondary),
                    );
                });
            });
            ui.add_space(8.0);

            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let box_w = ui.available_width().min(432.0).max(120.0);
                    let box_h = (box_w * 0.64)
                        .min((ui.available_height() - 108.0).max(110.0))
                        .min(276.0);
                    let box_size = vec2(box_w, box_h);
                    ui.allocate_ui(box_size, |ui| {
                        ui.centered_and_justified(|ui| {
                            if let Some(tex) = preview_tex {
                                let ts = tex.size_vec2();
                                let scale = ((box_w - 16.0) / ts.x.max(1.0))
                                    .min((box_h - 12.0) / ts.y.max(1.0))
                                    .min(1.0);
                                let disp = vec2((ts.x * scale).max(1.0), (ts.y * scale).max(1.0));
                                ui.add(
                                    egui::Image::new((tex.id(), disp))
                                        .corner_radius(CornerRadius::same(8)),
                                );
                            } else {
                                let decode_failed = att
                                    .preview_path
                                    .as_deref()
                                    .is_none_or(|p| app.media_textures.get(p) == Some(&None));
                                ui.label(
                                    RichText::new(if decode_failed {
                                        "Unable to preview image"
                                    } else {
                                        "Loading preview…"
                                    })
                                    .size(12.5)
                                    .color(palette.secondary),
                                );
                            }
                        });
                    });
                });

            let has_valid_preview = att
                .preview_path
                .as_deref()
                .is_some_and(|p| app.media_textures.get(p) != Some(&None));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        has_valid_preview,
                        egui::Button::new(
                            RichText::new("Rotate 90°").size(12.0).color(palette.text),
                        )
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline_strong))
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .clicked()
                {
                    do_rotate = true;
                }
                let cap_resp = ui.add(
                    TextEdit::singleline(&mut app.attachment_caption)
                        .hint_text("Add a caption…")
                        .desired_width(ui.available_width().max(60.0)),
                );
                if cap_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    do_send = true;
                }
            });

            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Send Photo")
                                .size(13.0)
                                .strong()
                                .color(palette.on_accent),
                        )
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(106.0, 32.0)),
                    )
                    .clicked()
                {
                    do_send = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Cancel").size(12.5).color(palette.secondary),
                        )
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(80.0, 32.0)),
                    )
                    .clicked()
                {
                    do_cancel = true;
                }
            });
        },
    );

    if !open || do_cancel {
        if let Some(p) = att.preview_path.as_deref() {
            let pb = std::path::Path::new(p);
            if pb.components().any(|c| c.as_os_str() == "shared_inbox") {
                let _ = std::fs::remove_file(pb);
            }
        }
        app.attachment_preview_open = false;
        app.attachment_caption.clear();
        app.pending_attachment = None;
    } else if do_rotate {
        app.rotate_pending_attachment_cw();
    } else if do_send {
        let cap = std::mem::take(&mut app.attachment_caption);
        app.send_pending_attachment(cap);
    }
}

/// Interactive keyboard shortcuts reference dialog (Ctrl+/)
fn show_shortcuts_dialog(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.shortcuts_open {
        return;
    }
    let mut open = app.shortcuts_open;
    show_sheet_or_window(
        ctx,
        "Keyboard Shortcuts",
        520.0,
        420.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ScrollArea::vertical()
                .max_height(ui.available_height().max(100.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Application & Window (OnyxHub)")
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    let app_keys = [
                        (
                            "Global Quick Switcher (Chats, Messages & Commands)",
                            "Ctrl + K",
                        ),
                        ("Unified Inbox (All Active & Unread)", "Ctrl + I"),
                        ("Privacy Blur Mode (Screen Share)", "Ctrl + B"),
                        ("Lock Application Immediately", "Ctrl + L"),
                        ("Paste Image / Drop File to Attach", "Ctrl + V / Drop"),
                        ("Open Settings", "Ctrl + P"),
                        ("Message a Phone Number", "Ctrl + M"),
                        ("Add New Account", "Ctrl + U"),
                        ("Toggle Split-Screen Mode", "Ctrl + \\"),
                        ("Toggle Focus / Zen Mode", "Ctrl + Shift + F"),
                        ("Switch Previous / Next Chat", "Alt + Up / Down"),
                        ("Obsidian Dark Theme", "Ctrl + Alt + 1"),
                        ("Pitch Black (OLED) Theme", "Ctrl + Alt + 2"),
                        ("Daylight Theme", "Ctrl + Alt + 3"),
                        ("Zoom In / Out / Reset", "Ctrl + + / - / 0"),
                        ("Toggle Fullscreen", "F11"),
                        ("Keyboard Shortcuts", "Ctrl + /"),
                    ];
                    render_shortcut_table(ui, palette, &app_keys);

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("Conversations & Voice Notes")
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    let chat_keys = [
                        ("Send Message", "Enter"),
                        ("Insert New Line", "Shift + Enter"),
                        ("Quick-Reply Snippets", "Type / in composer"),
                        ("Group @mention Autocomplete", "Type @ in group chat"),
                        ("Quick Edit Last Sent Message", "Up Arrow (empty box)"),
                        ("Double-Click / Tap to Reply", "Double-click message"),
                        ("Search in Conversation", "Ctrl + F (Enter / Shift+Enter)"),
                        ("Close Modal / Picker / Search", "Escape"),
                        ("Seek Voice Note", "Click waveform"),
                        ("Voice Playback Speed (1x / 1.5x / 2x)", "Click speed pill"),
                    ];
                    render_shortcut_table(ui, palette, &chat_keys);
                });
        },
    );
    app.shortcuts_open = open;
}

fn render_shortcut_table(ui: &mut Ui, palette: &Palette, items: &[(&str, &str)]) {
    for (desc, keys) in items {
        ui.horizontal(|ui| {
            let desc_w = (ui.available_width() - 148.0).max(80.0);
            ui.allocate_ui_with_layout(
                vec2(desc_w, 0.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(desc_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.label(RichText::new(*desc).size(12.5).color(palette.text));
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(*keys)
                                .size(11.5)
                                .monospace()
                                .color(palette.secondary),
                        );
                    });
            });
        });
        ui.add_space(4.0);
    }
}

/// ZapZap's `FloatingMonitoringPanel`: independent quick-access account monitor card.
fn show_floating_monitor(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.floating_monitor_open || !app.settings.floating_panel_enabled {
        return;
    }
    let mut open = app.floating_monitor_open;
    let mut switch_to: Option<u64> = None;

    let screen = ctx.content_rect();
    let (safe_top, _) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    let win_size = responsive_modal_size_for_frame(ctx, 276.0, 260.0, 14.0, 14.0, true);
    let def_x = (screen.width() - win_size.x - 44.0).max(12.0);
    let def_y = (safe_top + 72.0).min((screen.height() - win_size.y - 60.0).max(12.0));

    let mut win = Window::new("Quick Monitor")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .movable(!app.settings.floating_panel_lock_pos)
        .default_pos(pos2(def_x, def_y))
        .fixed_size(win_size)
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.2, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14)),
        );
    if app.settings.floating_panel_on_top {
        win = win.order(egui::Order::Foreground);
    }

    win.show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Mode: {}",
                    app.settings.floating_panel_mode.label()
                ))
                .size(11.0)
                .color(palette.dim),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    palette,
                    if app.settings.floating_panel_lock_pos {
                        Icon::Lock
                    } else {
                        Icon::Unlock
                    },
                    22.0,
                    app.settings.floating_panel_lock_pos,
                    if app.settings.floating_panel_lock_pos {
                        "Unlock position"
                    } else {
                        "Lock position"
                    },
                )
                .clicked()
                {
                    app.settings.floating_panel_lock_pos = !app.settings.floating_panel_lock_pos;
                    app.dirty = true;
                }
            });
        });
        ui.add_space(6.0);

        ScrollArea::vertical()
            .id_salt("floating-monitor-scroll")
            .max_height((ui.available_height() - 44.0).max(80.0))
            .show(ui, |ui| {
                for acc in &app.accounts {
                    let active = acc.id == app.active_account_id;
                    let unread = acc.unread_total();
                    let row_bg = if active {
                        palette.surface_active
                    } else {
                        palette.surface
                    };
                    let resp = Frame::new()
                        .fill(row_bg)
                        .stroke(Stroke::new(
                            1.0,
                            if active {
                                palette.accent
                            } else {
                                palette.outline
                            },
                        ))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (av, _) =
                                    ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                                ui.painter().circle_filled(
                                    av.center(),
                                    11.0,
                                    if acc.enabled {
                                        acc.color()
                                    } else {
                                        palette.dim
                                    },
                                );
                                ui.painter().text(
                                    av.center(),
                                    Align2::CENTER_CENTER,
                                    &acc.initials,
                                    FontId::proportional(10.5),
                                    Color32::WHITE,
                                );
                                ui.label(RichText::new(&acc.name).size(12.5).color(
                                    if acc.enabled {
                                        palette.text
                                    } else {
                                        palette.dim
                                    },
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if unread > 0 && acc.enabled {
                                            Frame::new()
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(unread.to_string())
                                                            .size(10.5)
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    );
                                                });
                                        } else if acc.muted {
                                            ui.label(
                                                RichText::new("muted")
                                                    .size(10.5)
                                                    .color(palette.dim),
                                            );
                                        }
                                    },
                                );
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() {
                        switch_to = Some(acc.id);
                    }
                    ui.add_space(4.0);
                }
            });

        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            if icon_button(ui, palette, Icon::Plus, 28.0, false, "Add account").clicked() {
                app.open_new_account_modal();
            }
            if icon_button(
                ui,
                palette,
                if app.settings.global_mute {
                    Icon::BellOff
                } else {
                    Icon::Bell
                },
                28.0,
                app.settings.global_mute,
                "Toggle global mute",
            )
            .clicked()
            {
                app.settings.global_mute = !app.settings.global_mute;
                app.dirty = true;
            }
            if icon_button(
                ui,
                palette,
                Icon::Download,
                28.0,
                app.downloads_open,
                "Downloads",
            )
            .clicked()
            {
                app.downloads_open = !app.downloads_open;
            }
            if icon_button(ui, palette, Icon::Settings, 28.0, false, "Settings").clicked() {
                app.view = MainView::Settings;
            }
        });
    });

    app.floating_monitor_open = open;
    if let Some(id) = switch_to {
        app.select_account(id);
    }
}

fn show_toasts(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let now = app.last_time_sec;
    // Keep replyable message toasts open longer (and never auto-dismiss while typing a reply!)
    app.toasts.retain(|t| {
        if !t.reply_draft.is_empty() {
            return true;
        }
        let ttl = if t.reply_target.is_some() { 8.0 } else { 4.5 };
        now - t.created_at < ttl
    });
    if app.toasts.is_empty() {
        return;
    }

    let mut send_reply: Option<(u64, u64, u64, String)> = None;
    let mut open_chat: Option<(u64, u64, u64)> = None;
    let mut dismiss_id: Option<u64> = None;

    let (safe_top, _) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    let screen_w = ctx.content_rect().width();
    let is_mobile = cfg!(target_os = "android") || screen_w < 680.0;
    let (anchor, offset, card_max_w) = if is_mobile {
        (
            Align2::CENTER_TOP,
            vec2(0.0, safe_top + 10.0),
            (screen_w - 40.0).min(340.0).max(160.0),
        )
    } else {
        (
            Align2::RIGHT_TOP,
            vec2(-16.0, safe_top + 16.0),
            (screen_w - 32.0).min(320.0).max(160.0),
        )
    };

    egui::Area::new(egui::Id::unique("obsidian-toasts"))
        .order(egui::Order::Foreground)
        .anchor(anchor, offset)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for toast in &mut app.toasts {
                let tid = toast.id;
                let reply_target = toast.reply_target;
                let card = Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(card_max_w);
                        ui.horizontal(|ui| {
                            let title_w = (card_max_w - 110.0).max(80.0);
                            let title_resp = ui
                                .allocate_ui_with_layout(
                                    vec2(title_w, 0.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_max_width(title_w);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&toast.title)
                                                    .size(12.8)
                                                    .strong()
                                                    .color(palette.text),
                                            )
                                            .truncate()
                                            .sense(Sense::click()),
                                        )
                                    },
                                )
                                .inner;
                            if let Some((aid, cid)) = reply_target {
                                if title_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if title_resp.clicked() {
                                    open_chat = Some((tid, aid, cid));
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(
                                            RichText::new("×").size(11.0).color(palette.dim),
                                        )
                                        .on_hover_text("Dismiss")
                                        .clicked()
                                    {
                                        dismiss_id = Some(tid);
                                    }
                                    ui.label(
                                        RichText::new(&toast.account_name)
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                },
                            );
                        });
                        if reply_target.is_none() || app.settings.notify_show_preview {
                            if reply_target.is_none() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&toast.body)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    )
                                    .wrap(),
                                );
                            } else {
                                let prev_w = (ui.available_width() - 4.0).max(80.0);
                                let (pr, _) =
                                    ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                                crate::emoji::paint_singleline_with_emoji(
                                    ui.painter(),
                                    ui.ctx(),
                                    pr.min,
                                    prev_w,
                                    &toast.body,
                                    FontId::proportional(12.0),
                                    palette.secondary,
                                );
                            }
                        }
                        if let Some((aid, cid)) = reply_target {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let input_w = (ui.available_width() - 60.0).max(60.0);
                                let resp = ui.add(
                                    TextEdit::singleline(&mut toast.reply_draft)
                                        .desired_width(input_w)
                                        .hint_text("Quick reply…"),
                                );
                                if resp.has_focus() {
                                    toast.created_at = now;
                                }
                                let enter_send = resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let btn_send = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Reply")
                                                .size(11.0)
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .clicked();
                                if (enter_send || btn_send) && !toast.reply_draft.trim().is_empty()
                                {
                                    send_reply = Some((tid, aid, cid, toast.reply_draft.clone()));
                                }
                            });
                        }
                    });
                if card.response.hovered() && reply_target.is_some() {
                    toast.created_at = now;
                }
            }
        });

    if let Some((tid, aid, cid, text)) = send_reply {
        app.send_quick_reply(aid, cid, &text);
        app.toasts.retain(|t| t.id != tid);
    } else if let Some((tid, aid, cid)) = open_chat {
        app.jump_to_account_chat(aid, Some(cid));
        app.toasts.retain(|t| t.id != tid);
    } else if let Some(tid) = dismiss_id {
        app.toasts.retain(|t| t.id != tid);
    }
}

fn show_lock_screen(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.locked {
        app.biometric_auto_prompted = false;
        return;
    }
    let bio_ready = app.settings.biometric_unlock_enabled
        && crate::android_bridge::android_biometric_available();
    if bio_ready && !app.biometric_auto_prompted && app.screenshot_path.is_none() {
        app.biometric_auto_prompted = true;
        crate::android_bridge::android_request_biometric_unlock();
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("obsidian-lock-overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgb(4, 7, 10),
            );
            let (safe_top, safe_bottom) =
                crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
            let usable_rect = egui::Rect::from_min_max(
                pos2(rect.left(), rect.top() + safe_top),
                pos2(rect.right(), rect.bottom() - safe_bottom),
            );
            let card_w = (usable_rect.width() - 20.0).min(340.0).max(180.0);
            let card_h = (usable_rect.height() - 16.0).min(500.0).max(180.0);
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(
                    usable_rect.center(),
                    vec2(card_w, card_h),
                )),
                |ui| {
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.2, palette.outline_strong))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt("obsidian-lock-scroll")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        let (ic, _) = ui
                                            .allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                        ui.painter()
                                            .circle_filled(ic.center(), 21.0, palette.accent_dim);
                                        paint_icon(
                                            ui.painter(),
                                            ic.shrink(11.0),
                                            Icon::Lock,
                                            palette.accent,
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("OnyxHub Locked")
                                                .size(17.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new("Enter your passcode to unlock")
                                                .size(12.0)
                                                .color(palette.secondary),
                                        );
                                        ui.add_space(10.0);
                                        let pin_w = ui.available_width().min(196.0).max(100.0);
                                        let resp = ui.add(
                                            TextEdit::singleline(&mut app.lock_pin_input)
                                                .password(true)
                                                .desired_width(pin_w)
                                                .hint_text("Passcode"),
                                        );
                                        #[cfg(not(target_os = "android"))]
                                        if !resp.has_focus() {
                                            resp.request_focus();
                                        }
                                        let _ = resp;
                                        ui.add_space(10.0);

                                        // Tactile numeric keypad for quick mouse / touch PIN entry
                                        let keypad = [
                                            ["1", "2", "3"],
                                            ["4", "5", "6"],
                                            ["7", "8", "9"],
                                            ["C", "0", "Del"],
                                        ];
                                        let key_w =
                                            ((ui.available_width() - 16.0) / 3.0).min(58.0).max(36.0);
                                        for row_keys in keypad {
                                            ui.horizontal(|ui| {
                                                let row_w = 3.0 * key_w + 2.0 * 8.0;
                                                let pad =
                                                    ((ui.available_width() - row_w) * 0.5).max(0.0);
                                                ui.add_space(pad);
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                for k in row_keys {
                                                    if ui
                                                        .add_sized(
                                                            vec2(key_w, 34.0),
                                                            egui::Button::new(
                                                                RichText::new(k)
                                                                    .size(14.0)
                                                                    .strong()
                                                                    .color(palette.text),
                                                            )
                                                            .fill(palette.surface)
                                                            .stroke(Stroke::new(
                                                                1.0,
                                                                palette.outline,
                                                            ))
                                                            .corner_radius(CornerRadius::same(8)),
                                                        )
                                                        .clicked()
                                                    {
                                                        app.lock_error = None;
                                                        match k {
                                                            "C" => app.lock_pin_input.clear(),
                                                            "Del" => {
                                                                app.lock_pin_input.pop();
                                                            }
                                                            digit => {
                                                                app.lock_pin_input.push_str(digit)
                                                            }
                                                        }
                                                        crate::android_bridge::sync_ime_text(
                                                            &app.lock_pin_input,
                                                            app.lock_pin_input
                                                                .encode_utf16()
                                                                .count(),
                                                        );
                                                    }
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }

                                        ui.add_space(4.0);
                                        let submit = ui.input(|i| i.key_pressed(egui::Key::Enter))
                                            || ui
                                                .add_sized(
                                                    vec2(190.0, 34.0),
                                                    egui::Button::new(
                                                        RichText::new("Unlock")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    )
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(9)),
                                                )
                                                .clicked();
                                        if submit {
                                            let now_inst = std::time::Instant::now();
                                            if let Some(until) = app.lock_cooldown_until {
                                                if now_inst < until {
                                                    let secs = until
                                                        .saturating_duration_since(now_inst)
                                                        .as_secs()
                                                        .max(1);
                                                    app.lock_pin_input.clear();
                                                    app.lock_error = Some(format!(
                                                        "Too many attempts. Try again in {secs}s."
                                                    ));
                                                    crate::android_bridge::sync_ime_text("", 0);
                                                    ctx.request_repaint_after(
                                                        std::time::Duration::from_secs(1),
                                                    );
                                                } else {
                                                    app.lock_cooldown_until = None;
                                                    app.lock_failed_attempts = 0;
                                                }
                                            }
                                            if app.lock_cooldown_until.is_none() {
                                                if crate::model::verify_app_lock_pin(
                                                    &app.settings.app_lock_pin,
                                                    &app.lock_pin_input,
                                                ) {
                                                    if !app.settings.app_lock_pin.is_empty()
                                                        && !app
                                                            .settings
                                                            .app_lock_pin
                                                            .starts_with("pbkdf2$")
                                                    {
                                                        app.settings.app_lock_pin =
                                                            crate::model::hash_app_lock_pin(
                                                                &app.lock_pin_input,
                                                            );
                                                        app.dirty = true;
                                                    }
                                                    app.locked = false;
                                                    app.lock_failed_attempts = 0;
                                                    app.lock_cooldown_until = None;
                                                    app.lock_pin_input.clear();
                                                    app.lock_error = None;
                                                    app.biometric_auto_prompted = false;
                                                    app.last_activity_at = now_inst;
                                                    crate::live::set_bg_app_locked(false);
                                                    crate::android_bridge::sync_ime_text("", 0);
                                                    crate::android_bridge::android_cancel_biometric_unlock();
                                                } else {
                                                    app.lock_failed_attempts =
                                                        app.lock_failed_attempts.saturating_add(1);
                                                    app.lock_pin_input.clear();
                                                    if app.lock_failed_attempts >= 5 {
                                                        app.lock_cooldown_until = Some(
                                                            now_inst
                                                                + std::time::Duration::from_secs(30),
                                                        );
                                                        app.lock_error = Some(
                                                            "Too many attempts. Wait 30s before retrying."
                                                                .to_owned(),
                                                        );
                                                    } else {
                                                        app.lock_error = Some(format!(
                                                            "Incorrect passcode ({}/5)",
                                                            app.lock_failed_attempts
                                                        ));
                                                    }
                                                    crate::android_bridge::sync_ime_text("", 0);
                                                }
                                            }
                                        }
                                        if let Some(err) = &app.lock_error {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(err).size(11.5).color(palette.danger),
                                            );
                                        }
                                        if bio_ready {
                                            ui.add_space(8.0);
                                            if ui
                                                .add_sized(
                                                    vec2(190.0, 34.0),
                                                    egui::Button::new(
                                                        RichText::new("Unlock with Biometrics")
                                                            .size(12.5)
                                                            .color(palette.accent),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, palette.accent))
                                                    .corner_radius(CornerRadius::same(9)),
                                                )
                                                .clicked()
                                            {
                                                crate::android_bridge::android_request_biometric_unlock();
                                            }
                                        }
                                    });
                                });
                        });
                },
            );
        });
}

enum SwitcherAction {
    JumpChat {
        account_id: u64,
        chat_id: u64,
    },
    JumpMessage {
        account_id: u64,
        chat_id: u64,
        msg_id: u64,
    },
    JumpAccount {
        account_id: u64,
    },
    AddAccount,
    AccountsGrid,
    OpenSettings,
    LockWindow,
    TogglePrivacyBlur,
    OpenStarred,
    OpenUnifiedInbox,
    ToggleTheme,
    ToggleDnd,
    CheckUpdates,
    OpenSavedMessages,
    OpenScheduled,
    ToggleFocusMode,
    ToggleUnifiedChat,
    MarkAllRead,
}

struct SwitcherEntry {
    title: String,
    subtitle: String,
    badge: String,
    dot_color: Color32,
    action: SwitcherAction,
}

/// Spotlight-style `Ctrl+K` Global Search & Quick Switcher across all accounts, chats, messages, and commands.
fn show_quick_switcher(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.quick_switcher_open {
        return;
    }

    let screen = ctx.content_rect();
    let q = app.quick_switcher_query.trim().to_lowercase();
    let tab = app.quick_switcher_tab;
    let tab_filter = match tab {
        2 => crate::search::SearchFilterKind::Media,
        3 => crate::search::SearchFilterKind::Links,
        4 => crate::search::SearchFilterKind::Files,
        5 => crate::search::SearchFilterKind::Starred,
        _ => crate::search::SearchFilterKind::All,
    };
    let parsed_q = crate::search::parse_query(&app.quick_switcher_query);
    let mut entries: Vec<SwitcherEntry> = Vec::new();

    // 1. Matching chats across ALL accounts (when in All mode)
    if tab == 0 {
        for acc in &app.accounts {
            let acc_col = acc.color();
            for chat in &acc.chats {
                let dname = chat.display_name();
                let name_match = q.is_empty()
                    || dname.to_lowercase().contains(&q)
                    || chat.name.to_lowercase().contains(&q)
                    || chat.phone.to_lowercase().contains(&q)
                    || acc.name.to_lowercase().contains(&q);
                if name_match {
                    let preview = chat.last_preview();
                    let sub = if preview.is_empty() {
                        format!("{} · {}", acc.name, acc.provider.short_label())
                    } else {
                        format!("{} · {}", acc.name, preview)
                    };
                    let badge = if chat.unread_count > 0 {
                        format!("{} unread", chat.unread_count)
                    } else {
                        chat.last_time.clone()
                    };
                    entries.push(SwitcherEntry {
                        title: dname.to_owned(),
                        subtitle: sub,
                        badge,
                        dot_color: acc_col,
                        action: SwitcherAction::JumpChat {
                            account_id: acc.id,
                            chat_id: chat.id,
                        },
                    });
                }
            }
        }
    }

    // 2. Global message search across ALL chats & accounts with exact jump-to-message!
    let min_msg_len = match tab {
        0 => 2,
        1 => 1,
        _ => 0,
    };
    let active_search = crate::search::is_active(&parsed_q, tab_filter);
    if active_search && (tab >= 2 || q.len() >= min_msg_len) {
        let mut msg_hits = 0usize;
        'acc_loop: for acc in &app.accounts {
            let acc_col = acc.color();
            for chat in &acc.chats {
                let mut per_chat_hits = 0usize;
                for m in chat.messages.iter().rev() {
                    if crate::search::message_matches(m, &parsed_q, tab_filter) {
                        let snippet: String = if !m.body.is_empty() {
                            m.body.replace('\n', " ").chars().take(78).collect()
                        } else if let Some(att) = &m.attachment {
                            format!("File: {}", att.filename)
                        } else if m.voice_note.is_some() {
                            "Voice message".to_owned()
                        } else if let Some(p) = &m.poll {
                            format!("Poll: {}", p.question)
                        } else if let Some(cap) = &m.media_caption {
                            cap.clone()
                        } else {
                            "Media message".to_owned()
                        };
                        entries.push(SwitcherEntry {
                            title: format!("{}  in  {}", m.sender, chat.display_name()),
                            subtitle: format!("{} · {}", acc.name, snippet),
                            badge: m.timestamp.clone(),
                            dot_color: acc_col,
                            action: SwitcherAction::JumpMessage {
                                account_id: acc.id,
                                chat_id: chat.id,
                                msg_id: m.id,
                            },
                        });
                        msg_hits += 1;
                        per_chat_hits += 1;
                        if msg_hits >= 40 {
                            break 'acc_loop;
                        }
                        if per_chat_hits >= 5 {
                            break;
                        }
                    }
                }
            }
        }
    }

    // 3. Matching accounts & quick commands (when in All mode)
    if tab == 0 {
        for acc in &app.accounts {
            if q.is_empty()
                || acc.name.to_lowercase().contains(&q)
                || acc.provider.label().to_lowercase().contains(&q)
            {
                entries.push(SwitcherEntry {
                    title: format!("Switch to {}", acc.name),
                    subtitle: acc.provider.label().to_owned(),
                    badge: "Account".to_owned(),
                    dot_color: acc.color(),
                    action: SwitcherAction::JumpAccount { account_id: acc.id },
                });
            }
        }

        let commands = [
            (
                "Add New Account",
                "WhatsApp, Teams, Telegram, Discord, Slack, iMessage & more",
                "Ctrl+U",
                SwitcherAction::AddAccount,
            ),
            (
                "Accounts Overview Grid",
                "Monitor all isolated accounts side-by-side",
                "View",
                SwitcherAction::AccountsGrid,
            ),
            (
                "Open Settings",
                "Appearance, Notifications, Tray, Downloads & About",
                "Ctrl+P",
                SwitcherAction::OpenSettings,
            ),
            (
                "Lock OnyxHub Now",
                "Hide all chats and web apps behind your passcode",
                "Ctrl+L",
                SwitcherAction::LockWindow,
            ),
            (
                "Toggle Privacy Blur Mode",
                "Obscure chat names and messages until hovered",
                "Ctrl+B",
                SwitcherAction::TogglePrivacyBlur,
            ),
            (
                "All Starred Messages",
                "Browse and jump to every starred message across chats",
                "Starred",
                SwitcherAction::OpenStarred,
            ),
            (
                "Unified Inbox",
                "View all active or unread chats across every account in one list",
                "Ctrl+I",
                SwitcherAction::OpenUnifiedInbox,
            ),
            (
                "Cycle Theme (Obsidian / OLED / Daylight)",
                "Switch color mode immediately",
                "Theme",
                SwitcherAction::ToggleTheme,
            ),
            (
                "Toggle Do Not Disturb",
                "Silence or restore notifications and sounds",
                "DND",
                SwitcherAction::ToggleDnd,
            ),
            (
                "Saved Messages (Note to Self)",
                "Open your private scratchpad & saved notes chat",
                "Notes",
                SwitcherAction::OpenSavedMessages,
            ),
            (
                "Scheduled Messages & Reminders",
                "View, send now, or cancel queued sends and follow-ups",
                "Queue",
                SwitcherAction::OpenScheduled,
            ),
            (
                "Toggle Focus / Zen Mode",
                "Hide account rail and sidebar for distraction-free chat",
                "Ctrl+Shift+F",
                SwitcherAction::ToggleFocusMode,
            ),
            (
                "Toggle Unified Chat (All-in-One)",
                "Switch between Beeper-style unified inbox and per-account sidebar",
                "Unified",
                SwitcherAction::ToggleUnifiedChat,
            ),
            (
                "Mark All Chats Read",
                "Clear all unread badges across accounts",
                "Read",
                SwitcherAction::MarkAllRead,
            ),
            (
                "Check for Updates on GitHub",
                "Check bariscetinbc/onyxhub for new releases",
                "Update",
                SwitcherAction::CheckUpdates,
            ),
        ];
        for (title, sub, badge, action) in commands {
            if q.is_empty() || title.to_lowercase().contains(&q) || sub.to_lowercase().contains(&q)
            {
                entries.push(SwitcherEntry {
                    title: title.to_owned(),
                    subtitle: sub.to_owned(),
                    badge: badge.to_owned(),
                    dot_color: palette.accent,
                    action,
                });
            }
        }
    }

    if entries.is_empty() {
        app.quick_switcher_selected = 0;
    } else if app.quick_switcher_selected >= entries.len() {
        app.quick_switcher_selected = entries.len() - 1;
    }

    let down_pressed = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
    let up_pressed = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
    let enter_pressed = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    if down_pressed && !entries.is_empty() {
        app.quick_switcher_selected = (app.quick_switcher_selected + 1) % entries.len();
    }
    if up_pressed && !entries.is_empty() {
        app.quick_switcher_selected = if app.quick_switcher_selected == 0 {
            entries.len() - 1
        } else {
            app.quick_switcher_selected - 1
        };
    }

    let mut chosen: Option<usize> = None;
    let mut close_requested = false;

    egui::Area::new(egui::Id::unique("obsidian-quick-switcher"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_rect, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                bg_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(4, 7, 10, 175),
            );
            let (safe_top, safe_bottom) =
                crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
            let card_w = (screen.width() - 20.0).min(540.0).max(180.0);
            let card_h = (screen.height() - safe_top - safe_bottom - 36.0)
                .min(430.0)
                .max(180.0);
            let card_rect = egui::Rect::from_center_size(
                pos2(
                    screen.center().x,
                    (screen.top() + safe_top + card_h * 0.5 + 14.0).min(screen.center().y),
                ),
                vec2(card_w, card_h),
            );
            if bg_resp.clicked() {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    if !card_rect.contains(pos) {
                        close_requested = true;
                    }
                }
            }

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.2, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                    })
                    .show(ui, |ui| {
                        let qs_inner_w = (card_w - 30.0).max(140.0);
                        ui.set_width(qs_inner_w);
                        ui.set_max_width(qs_inner_w);
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ic_r.shrink(3.0),
                                Icon::Search,
                                palette.accent,
                            );
                            let resp = ui.add(
                                TextEdit::singleline(&mut app.quick_switcher_query)
                                    .frame(Frame::NONE)
                                    .desired_width((ui.available_width() - 44.0).max(60.0))
                                    .font(FontId::proportional(15.0))
                                    .hint_text("Jump to any chat, message, account, or command…"),
                            );
                            resp.request_focus();
                            ui.label(RichText::new("ESC").size(10.0).strong().color(palette.dim));
                        });
                        ui.add_space(4.0);
                        ScrollArea::horizontal()
                            .id_salt("quick-switcher-filter-tabs")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for (t_idx, label) in [
                                        (0usize, "All"),
                                        (1, "Messages"),
                                        (2, "Media"),
                                        (3, "Links"),
                                        (4, "Files"),
                                        (5, "Starred"),
                                    ] {
                                        let active = app.quick_switcher_tab == t_idx;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(label)
                                                        .size(11.0)
                                                        .strong()
                                                        .color(if active {
                                                            palette.on_accent
                                                        } else {
                                                            palette.secondary
                                                        }),
                                                )
                                                .fill(if active {
                                                    palette.accent
                                                } else {
                                                    palette.surface
                                                })
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                        {
                                            app.quick_switcher_tab = t_idx;
                                            app.quick_switcher_selected = 0;
                                        }
                                    }
                                });
                            });
                        if app.quick_switcher_tab == 1 && q.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Try operators: from:name has:photo has:file has:link has:voice is:starred",
                                )
                                .size(10.5)
                                .color(palette.dim),
                            );
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        ScrollArea::vertical()
                            .id_salt("quick-switcher-results")
                            .max_height(ui.available_height().max(80.0))
                            .show(ui, |ui| {
                                if entries.is_empty() {
                                    ui.add_space(20.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(
                                                "No matching chats, messages, or commands",
                                            )
                                            .size(13.0)
                                            .color(palette.secondary),
                                        );
                                    });
                                } else {
                                    for (idx, item) in entries.iter().enumerate() {
                                        let is_sel = idx == app.quick_switcher_selected;
                                        let bg = if is_sel {
                                            palette.surface_active
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let row = Frame::new()
                                            .fill(bg)
                                            .stroke(Stroke::new(
                                                1.0,
                                                if is_sel {
                                                    palette.accent
                                                } else {
                                                    Color32::TRANSPARENT
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    let (dr, _) = ui.allocate_exact_size(
                                                        vec2(10.0, 10.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dr.center(),
                                                        4.5,
                                                        item.dot_color,
                                                    );
                                                    ui.vertical(|ui| {
                                                        ui.spacing_mut().item_spacing.y = 1.0;
                                                        ui.label(
                                                            RichText::new(&item.title)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new(&item.subtitle)
                                                                .size(11.2)
                                                                .color(palette.secondary),
                                                        );
                                                    });
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if !item.badge.is_empty() {
                                                                ui.label(
                                                                    RichText::new(&item.badge)
                                                                        .size(10.5)
                                                                        .color(palette.accent),
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if row.hovered() {
                                            app.quick_switcher_selected = idx;
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if row.clicked() {
                                            chosen = Some(idx);
                                        }
                                        ui.add_space(2.0);
                                    }
                                }
                            });
                    });
            });
        });

    if enter_pressed && !entries.is_empty() && chosen.is_none() {
        chosen = Some(app.quick_switcher_selected);
    }

    if close_requested {
        app.quick_switcher_open = false;
        app.quick_switcher_query.clear();
        return;
    }

    if let Some(idx) = chosen {
        if let Some(entry) = entries.into_iter().nth(idx) {
            app.quick_switcher_open = false;
            app.quick_switcher_query.clear();
            match entry.action {
                SwitcherAction::JumpChat {
                    account_id,
                    chat_id,
                } => app.jump_to_account_chat(account_id, Some(chat_id)),
                SwitcherAction::JumpMessage {
                    account_id,
                    chat_id,
                    msg_id,
                } => app.jump_to_account_chat_msg(account_id, chat_id, msg_id),
                SwitcherAction::JumpAccount { account_id } => {
                    app.jump_to_account_chat(account_id, None)
                }
                SwitcherAction::AddAccount => app.open_new_account_modal(),
                SwitcherAction::AccountsGrid => app.set_view(MainView::AccountsGrid),
                SwitcherAction::OpenSettings => app.set_view(MainView::Settings),
                SwitcherAction::LockWindow => app.lock_now(),
                SwitcherAction::TogglePrivacyBlur => {
                    app.settings.privacy_blur = !app.settings.privacy_blur;
                    app.dirty = true;
                }
                SwitcherAction::OpenStarred => {
                    app.starred_view_open = true;
                    app.starred_query.clear();
                }
                SwitcherAction::OpenUnifiedInbox => {
                    app.unified_inbox_open = true;
                }
                SwitcherAction::ToggleTheme => {
                    app.settings.theme = match app.settings.theme {
                        crate::theme::ThemeMode::Obsidian => crate::theme::ThemeMode::PitchOled,
                        crate::theme::ThemeMode::PitchOled => crate::theme::ThemeMode::SlateDark,
                        crate::theme::ThemeMode::SlateDark => crate::theme::ThemeMode::Light,
                        crate::theme::ThemeMode::Light | crate::theme::ThemeMode::System => {
                            crate::theme::ThemeMode::Obsidian
                        }
                    };
                    app.dirty = true;
                }
                SwitcherAction::ToggleDnd => {
                    app.settings.global_mute = !app.settings.global_mute;
                    app.dirty = true;
                }
                SwitcherAction::CheckUpdates => app.check_for_updates(true),
                SwitcherAction::OpenSavedMessages => app.open_or_create_saved_messages(),
                SwitcherAction::OpenScheduled => app.scheduled_modal_open = true,
                SwitcherAction::ToggleFocusMode => app.toggle_focus_mode(),
                SwitcherAction::ToggleUnifiedChat => {
                    app.set_unified_chat(!app.settings.unified_chat);
                }
                SwitcherAction::MarkAllRead => app.mark_all_chats_read_all_accounts(),
            }
        }
    }
}

/// Full-window Scrollable Photo & Video Media Gallery Lightbox
pub(crate) const LB_MAX_ZOOM: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LightboxSwipeOutcome {
    None,
    Prev,
    Next,
    Close,
}

pub(crate) fn lightbox_zoom_toward_point(
    old_zoom: f32,
    new_zoom: f32,
    pan: [f32; 2],
    anchor_offset: egui::Vec2,
) -> [f32; 2] {
    if new_zoom <= 1.001 {
        return [0.0, 0.0];
    }
    let ratio = new_zoom / old_zoom.max(0.01);
    [
        anchor_offset.x - (anchor_offset.x - pan[0]) * ratio,
        anchor_offset.y - (anchor_offset.y - pan[1]) * ratio,
    ]
}

pub(crate) fn lightbox_zoom_centered(old_zoom: f32, new_zoom: f32, pan: [f32; 2]) -> [f32; 2] {
    if new_zoom <= 1.01 {
        return [0.0, 0.0];
    }
    let ratio = new_zoom / old_zoom.max(0.01);
    [pan[0] * ratio, pan[1] * ratio]
}

fn lightbox_apply_swipe_damping(dx: f32, at_start: bool, at_end: bool) -> f32 {
    if (dx > 0.0 && at_start) || (dx < 0.0 && at_end) {
        dx * 0.30
    } else {
        dx
    }
}

fn lightbox_decide_swipe(
    offset: [f32; 2],
    axis: u8,
    velocity_x: f32,
    current_idx: usize,
    total: usize,
    is_mobile: bool,
) -> LightboxSwipeOutcome {
    match axis {
        1 if total > 1 => {
            if (offset[0] <= -48.0 || velocity_x <= -320.0) && current_idx + 1 < total {
                LightboxSwipeOutcome::Next
            } else if (offset[0] >= 48.0 || velocity_x >= 320.0) && current_idx > 0 {
                LightboxSwipeOutcome::Prev
            } else {
                LightboxSwipeOutcome::None
            }
        }
        2 if is_mobile && offset[1] >= 72.0 => LightboxSwipeOutcome::Close,
        _ => LightboxSwipeOutcome::None,
    }
}

/// Supports Left/Right arrows, mouse-wheel scrolling, clickable thumbnail filmstrip,
/// two-finger pinch-to-zoom, live swipe left/right & swipe-down, Play Video, Save, and Open Externally.
fn show_image_lightbox(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(lb_snapshot) = app.lightbox_image.clone() else {
        return;
    };

    // Compute a zero-allocation gallery signature and only rebuild cached_items when chat media changes
    let live_sig: Option<u64> = app
        .accounts
        .iter()
        .find(|a| a.id == lb_snapshot.account_id)
        .and_then(|a| a.chats.iter().find(|c| c.id == lb_snapshot.chat_id))
        .map(|chat| {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (chat.messages.len() as u64);
            for m in &chat.messages {
                if crate::app::is_gallery_media(m) {
                    h = h.wrapping_mul(0x0100_0000_01b3) ^ m.id;
                    if let Some(p) = m.media_path.as_deref() {
                        h = h.wrapping_mul(0x0100_0000_01b3) ^ (p.len() as u64);
                        for &b in p.as_bytes().iter().rev().take(8) {
                            h = h.wrapping_mul(0x0100_0000_01b3) ^ u64::from(b);
                        }
                    }
                }
            }
            h
        });

    let Some(sig) = live_sig else {
        app.lightbox_image = None;
        return;
    };

    let (chat_jid, items): (String, std::sync::Arc<Vec<crate::app::LightboxGalleryItem>>) =
        if !lb_snapshot.cached_items.is_empty() && lb_snapshot.cached_sig == sig {
            (
                lb_snapshot.cached_chat_jid.clone(),
                std::sync::Arc::clone(&lb_snapshot.cached_items),
            )
        } else {
            let (jid, rebuilt_vec): (String, Vec<crate::app::LightboxGalleryItem>) = app
                .accounts
                .iter()
                .find(|a| a.id == lb_snapshot.account_id)
                .and_then(|a| a.chats.iter().find(|c| c.id == lb_snapshot.chat_id))
                .map(|chat| {
                    let jid = chat.wa_jid.clone().unwrap_or_default();
                    let list = chat
                        .messages
                        .iter()
                        .filter(|m| crate::app::is_gallery_media(m))
                        .map(|m| {
                            let is_video = crate::app::is_message_video(m);
                            let is_sticker = m.media_spec.as_ref().is_some_and(|s| {
                                matches!(s.kind, crate::model::MediaKind::Sticker)
                            }) || m
                                .media_caption
                                .as_deref()
                                .is_some_and(|c| c.eq_ignore_ascii_case("sticker"));
                            let caption = m
                                .media_caption
                                .clone()
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or_else(|| {
                                    if is_video {
                                        "Video"
                                    } else if is_sticker {
                                        "Sticker"
                                    } else {
                                        "Photo"
                                    }
                                    .to_owned()
                                });
                            let sender = if m.outgoing {
                                "You".to_owned()
                            } else if !m.sender.trim().is_empty() {
                                m.sender.clone()
                            } else {
                                chat.name.clone()
                            };
                            crate::app::LightboxGalleryItem {
                                msg_id: m.id,
                                path: m.media_path.clone().unwrap_or_default(),
                                caption,
                                sender,
                                timestamp: m.timestamp.clone(),
                                is_video,
                                is_sticker,
                                wa_id: m.wa_id.clone(),
                                spec: m.media_spec.clone(),
                                outgoing: m.outgoing,
                                sender_jid: m.sender_jid.clone(),
                            }
                        })
                        .collect();
                    (jid, list)
                })
                .unwrap_or_default();
            let arc_items = std::sync::Arc::new(rebuilt_vec);
            if let Some(lb) = app.lightbox_image.as_mut() {
                lb.cached_chat_jid = jid.clone();
                lb.cached_items = std::sync::Arc::clone(&arc_items);
                lb.cached_sig = sig;
            }
            (jid, arc_items)
        };

    if items.is_empty() {
        app.lightbox_image = None;
        return;
    }

    let current_idx = items
        .iter()
        .position(|it| it.msg_id == lb_snapshot.msg_id)
        .unwrap_or(items.len() - 1);
    let total = items.len();
    let current = items[current_idx].clone();

    let main_tex = if current.path.is_empty() {
        None
    } else {
        app.media_texture(ctx, &current.path)
    };

    let tex_failed =
        !current.path.is_empty() && matches!(app.media_textures.get(&current.path), Some(None));
    let path_exists = if main_tex.is_some() {
        true
    } else if tex_failed {
        false
    } else {
        !current.path.is_empty() && std::path::Path::new(&current.path).is_file()
    };

    // Auto-request full-res photo when viewing a thumbnail, deleted/corrupt file, or uncached image
    if !current.is_video && (!path_exists || current.path.contains("_thumb_")) {
        if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
            let need_req = app
                .lightbox_image
                .as_mut()
                .is_some_and(|lb| lb.requested_wa_ids.insert(wid.clone()));
            if need_req {
                app.request_media_download(
                    lb_snapshot.account_id,
                    chat_jid.clone(),
                    wid,
                    spec,
                    false,
                    false,
                    current.outgoing,
                    current.sender_jid.clone(),
                );
            }
        }
    }

    let is_interacting = lb_snapshot.pinch_active || lb_snapshot.swipe_axis != 0;
    let prev_tex = current_idx
        .checked_sub(1)
        .and_then(|idx| items.get(idx))
        .filter(|it| !it.path.is_empty())
        .and_then(|it| app.media_texture(ctx, &it.path));
    let next_tex = current_idx
        .checked_add(1)
        .filter(|&idx| idx < total)
        .and_then(|idx| items.get(idx))
        .filter(|it| !it.path.is_empty())
        .and_then(|it| app.media_texture(ctx, &it.path));

    let is_video_ready = current.is_video
        && !current.path.is_empty()
        && crate::app::is_video_path(&current.path)
        && std::path::Path::new(&current.path).is_file();
    let is_video_downloading = current.is_video
        && current.wa_id.is_some()
        && app.pending_open_video_wa_id.as_deref() == current.wa_id.as_deref();

    let screen = ctx.content_rect();
    let mut close_now = false;
    let mut save_copy = false;
    let mut play_video = false;
    let mut open_externally = false;
    let mut next_idx: Option<usize> = None;
    let need_center_strip = lb_snapshot.centered_msg_id != Some(current.msg_id);
    let mut did_center_strip = false;

    // Keyboard navigation (Left/Right arrows, PageUp/PageDown, Home/End) and plain +/-/0 zoom
    if !ctx.egui_wants_keyboard_input() {
        let (prev_key, next_key, home_key, end_key, plus_key, minus_key, zero_key, ctrl_held) =
            ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp),
                    i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::End),
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                    i.modifiers.ctrl || i.modifiers.command,
                )
            });
        if total > 1 {
            if prev_key && current_idx > 0 {
                next_idx = Some(current_idx - 1);
            } else if next_key && current_idx + 1 < total {
                next_idx = Some(current_idx + 1);
            } else if home_key && current_idx > 0 {
                next_idx = Some(0);
            } else if end_key && current_idx + 1 < total {
                next_idx = Some(total - 1);
            }
        }
        if !ctrl_held && main_tex.is_some() && !current.is_video {
            if plus_key {
                if let Some(lb) = app.lightbox_image.as_mut() {
                    let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                    let new_zoom = (old_zoom * 1.25).clamp(1.0, LB_MAX_ZOOM);
                    lb.pan = lightbox_zoom_centered(old_zoom, new_zoom, lb.pan);
                    lb.zoom = new_zoom;
                }
            } else if minus_key {
                if let Some(lb) = app.lightbox_image.as_mut() {
                    let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                    let new_zoom = (old_zoom / 1.25).clamp(1.0, LB_MAX_ZOOM);
                    if new_zoom <= 1.01 {
                        lb.zoom = 1.0;
                        lb.pan = [0.0, 0.0];
                    } else {
                        lb.pan = lightbox_zoom_centered(old_zoom, new_zoom, lb.pan);
                        lb.zoom = new_zoom;
                    }
                }
            } else if zero_key {
                if let Some(lb) = app.lightbox_image.as_mut() {
                    lb.zoom = 1.0;
                    lb.pan = [0.0, 0.0];
                }
            }
        }
    }

    let is_mobile = cfg!(target_os = "android") || screen.width() < 680.0;
    let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    let dismiss_fade = if lb_snapshot.swipe_axis == 2 && lb_snapshot.swipe_offset[1] > 0.0 {
        (1.0 - (lb_snapshot.swipe_offset[1] / 280.0) * 0.45).clamp(0.45, 1.0)
    } else {
        1.0
    };
    let backdrop_alpha = ((if is_mobile { 248.0 } else { 232.0 }) * dismiss_fade).round() as u8;

    egui::Area::new(egui::Id::unique("obsidian-image-lightbox"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_r, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                bg_r,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(3, 5, 8, backdrop_alpha),
            );
            let card_r = if is_mobile {
                egui::Rect::from_min_max(
                    pos2(screen.left(), screen.top() + safe_top),
                    pos2(screen.right(), screen.bottom() - safe_bottom),
                )
            } else {
                let card_w = (screen.width() - 32.0).min(1080.0).max(240.0);
                let card_h = (screen.height() - safe_top - safe_bottom - 32.0)
                    .min(820.0)
                    .max(200.0);
                egui::Rect::from_center_size(screen.center(), vec2(card_w, card_h))
            };
            if bg_resp.clicked() {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    if !card_r.contains(pos) {
                        close_now = true;
                    }
                }
            }

            let pad_x: i8 = if is_mobile { 10 } else { 14 };
            let pad_y: i8 = if is_mobile { 8 } else { 14 };
            ui.scope_builder(egui::UiBuilder::new().max_rect(card_r), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(if is_mobile {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, palette.outline_strong)
                    })
                    .corner_radius(CornerRadius::same(if is_mobile { 0 } else { 16 }))
                    .inner_margin(Margin::symmetric(pad_x, pad_y))
                    .show(ui, |ui| {
                        let inner_w = (card_r.width() - (pad_x as f32) * 2.0 - 2.0).max(140.0);
                        ui.set_width(inner_w);
                        ui.set_max_width(inner_w);

                        // Top bar: mobile & compact windows use a clean 2-row header; wide desktop uses a single row
                        if is_mobile || inner_w < 640.0 {
                            ui.horizontal(|ui| {
                                if icon_button(
                                    ui,
                                    palette,
                                    Icon::ArrowLeft,
                                    36.0,
                                    false,
                                    "Back to chat",
                                )
                                .clicked()
                                {
                                    close_now = true;
                                }
                                let right_reserve = if total > 1 { 110.0 } else { 46.0 };
                                let text_w = (inner_w - 44.0 - right_reserve).max(60.0);
                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_max_width(text_w);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&current.caption)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.text),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    current.sender, current.timestamp
                                                ))
                                                .size(11.0)
                                                .color(palette.secondary),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            palette,
                                            Icon::Close,
                                            34.0,
                                            false,
                                            "Close",
                                        )
                                        .clicked()
                                        {
                                            close_now = true;
                                        }
                                        if total > 1 {
                                            Frame::new()
                                                .fill(Color32::from_rgba_unmultiplied(
                                                    0, 168, 132, 34,
                                                ))
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        0, 168, 132, 110,
                                                    ),
                                                ))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(7, 3))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}/{}",
                                                            current_idx + 1,
                                                            total
                                                        ))
                                                        .size(11.0)
                                                        .strong()
                                                        .color(palette.accent),
                                                    );
                                                });
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                if current.is_video {
                                    let play_lbl = if is_video_downloading {
                                        "Downloading…"
                                    } else if is_video_ready {
                                        "Play"
                                    } else {
                                        "Download & Play"
                                    };
                                    if ui
                                        .add_enabled(
                                            !is_video_downloading,
                                            egui::Button::new(
                                                RichText::new(play_lbl)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(palette.accent)
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        play_video = true;
                                    }
                                } else if !current.path.is_empty() && ui.button("Open").clicked() {
                                    open_externally = true;
                                }
                                if (!current.path.is_empty() || current.spec.is_some())
                                    && ui.button("Save").clicked()
                                {
                                    save_copy = true;
                                }
                                if main_tex.is_some() && !current.is_video {
                                    if ui
                                        .add(egui::Button::new("-").min_size(vec2(34.0, 30.0)))
                                        .clicked()
                                    {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                                            let new_zoom = (old_zoom / 1.25).clamp(1.0, LB_MAX_ZOOM);
                                            if new_zoom <= 1.01 {
                                                lb.zoom = 1.0;
                                                lb.pan = [0.0, 0.0];
                                            } else {
                                                lb.pan = lightbox_zoom_centered(
                                                    old_zoom,
                                                    new_zoom,
                                                    lb.pan,
                                                );
                                                lb.zoom = new_zoom;
                                            }
                                        }
                                    }
                                    let zoom_pct = (lb_snapshot.zoom * 100.0).round() as i32;
                                    if ui
                                        .add(
                                            egui::Button::new(format!("{zoom_pct}%"))
                                                .min_size(vec2(52.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            lb.zoom = 1.0;
                                            lb.pan = [0.0, 0.0];
                                        }
                                    }
                                    if ui
                                        .add(egui::Button::new("+").min_size(vec2(34.0, 30.0)))
                                        .clicked()
                                    {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                                            let new_zoom = (old_zoom * 1.25).clamp(1.0, LB_MAX_ZOOM);
                                            lb.pan = lightbox_zoom_centered(
                                                old_zoom,
                                                new_zoom,
                                                lb.pan,
                                            );
                                            lb.zoom = new_zoom;
                                        }
                                    }
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if total > 1 {
                                    Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(0, 168, 132, 34))
                                        .stroke(Stroke::new(
                                            1.0,
                                            Color32::from_rgba_unmultiplied(0, 168, 132, 110),
                                        ))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(8, 3))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} / {}",
                                                    current_idx + 1,
                                                    total
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(palette.accent),
                                            );
                                        });
                                }
                                if current.is_video {
                                    Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(98, 100, 167, 45))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("VIDEO")
                                                    .size(10.0)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                        });
                                }
                                let desktop_text_w = (inner_w - 430.0).max(100.0);
                                ui.allocate_ui_with_layout(
                                    vec2(desktop_text_w, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_max_width(desktop_text_w);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&current.caption)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.text),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{}  ·  {}",
                                                    current.sender, current.timestamp
                                                ))
                                                .size(11.0)
                                                .color(palette.secondary),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            palette,
                                            Icon::Close,
                                            26.0,
                                            false,
                                            "Close (Esc)",
                                        )
                                        .clicked()
                                        {
                                            close_now = true;
                                        }
                                        if current.is_video {
                                            let play_lbl = if is_video_downloading {
                                                "Downloading…"
                                            } else if is_video_ready {
                                                "Play Video"
                                            } else {
                                                "Download & Play"
                                            };
                                            if ui
                                                .add_enabled(
                                                    !is_video_downloading,
                                                    egui::Button::new(
                                                        RichText::new(play_lbl)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .clicked()
                                            {
                                                play_video = true;
                                            }
                                        } else if !current.path.is_empty()
                                            && ui.button("Open Externally").clicked()
                                        {
                                            open_externally = true;
                                        }
                                        if (!current.path.is_empty() || current.spec.is_some())
                                            && ui.button("Save to Downloads").clicked()
                                        {
                                            save_copy = true;
                                        }
                                        if main_tex.is_some() && !current.is_video {
                                            if ui
                                                .button("+")
                                                .on_hover_text("Zoom in (Ctrl + Scroll or +)")
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                                                    let new_zoom =
                                                        (old_zoom * 1.25).clamp(1.0, LB_MAX_ZOOM);
                                                    lb.pan = lightbox_zoom_centered(
                                                        old_zoom,
                                                        new_zoom,
                                                        lb.pan,
                                                    );
                                                    lb.zoom = new_zoom;
                                                }
                                            }
                                            let zoom_pct =
                                                (lb_snapshot.zoom * 100.0).round() as i32;
                                            if ui
                                                .button(format!("{zoom_pct}%"))
                                                .on_hover_text(
                                                    "Reset zoom (0 or double-click)",
                                                )
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    lb.zoom = 1.0;
                                                    lb.pan = [0.0, 0.0];
                                                }
                                            }
                                            if ui
                                                .button("-")
                                                .on_hover_text("Zoom out (Ctrl + Scroll or -)")
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                                                    let new_zoom =
                                                        (old_zoom / 1.25).clamp(1.0, LB_MAX_ZOOM);
                                                    if new_zoom <= 1.01 {
                                                        lb.zoom = 1.0;
                                                        lb.pan = [0.0, 0.0];
                                                    } else {
                                                        lb.pan = lightbox_zoom_centered(
                                                            old_zoom,
                                                            new_zoom,
                                                            lb.pan,
                                                        );
                                                        lb.zoom = new_zoom;
                                                    }
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                        }

                        ui.add_space(6.0);

                        let filmstrip_h = if total > 1 {
                            if is_mobile { 74.0 } else { 82.0 }
                        } else {
                            0.0
                        };
                        let stage_h = (ui.available_height() - filmstrip_h - 8.0).max(120.0);
                        let stage_w = ui.available_width().max(120.0);
                        let (stage_r, stage_resp) =
                            ui.allocate_exact_size(vec2(stage_w, stage_h), Sense::click_and_drag());

                        // Dark recessed stage canvas
                        ui.painter().rect_filled(
                            stage_r,
                            CornerRadius::same(if is_mobile { 10 } else { 12 }),
                            Color32::from_rgb(0x07, 0x0c, 0x10),
                        );

                        // Inner media rect (full-width on mobile; leaves arrow margin on desktop)
                        let arrow_pad = (if is_mobile {
                            6.0_f32
                        } else if total > 1 {
                            54.0_f32
                        } else {
                            12.0_f32
                        })
                        .min(stage_r.width() * 0.22);
                        let pad_v = (if is_mobile { 6.0_f32 } else { 12.0_f32 })
                            .min(stage_r.height() * 0.15);
                        let media_box = stage_r.shrink2(vec2(arrow_pad, pad_v));

                        // 1. Two-finger pinch-to-zoom & pan (check unconditionally before hover checks)
                        let (now, window_focused, multi_touch) =
                            ctx.input(|i| (i.time, i.focused, i.multi_touch()));
                        let mut multi_touch_active = false;
                        if !window_focused {
                            if let Some(lb) = app.lightbox_image.as_mut() {
                                lb.pinch_active = false;
                                lb.swipe_offset = [0.0, 0.0];
                                lb.swipe_axis = 0;
                                lb.swipe_velocity_x = 0.0;
                            }
                        } else if let Some(mt) = multi_touch {
                            if (stage_r.contains(mt.center_pos) || lb_snapshot.pinch_active)
                                && main_tex.is_some()
                                && !current.is_video
                            {
                                multi_touch_active = true;
                                if let Some(lb) = app.lightbox_image.as_mut() {
                                    let old_zoom = lb.zoom.clamp(0.85, LB_MAX_ZOOM);
                                    let delta = if mt.zoom_delta.is_finite() && mt.zoom_delta > 0.01
                                    {
                                        mt.zoom_delta
                                    } else {
                                        1.0
                                    };
                                    let new_zoom = (old_zoom * delta).clamp(0.85, LB_MAX_ZOOM);
                                    let anchor = mt.center_pos - media_box.center();
                                    let mut next_pan = if (new_zoom - old_zoom).abs() > 0.0001 {
                                        lightbox_zoom_toward_point(
                                            old_zoom,
                                            new_zoom,
                                            lb.pan,
                                            anchor,
                                        )
                                    } else {
                                        lb.pan
                                    };
                                    next_pan[0] += mt.translation_delta.x;
                                    next_pan[1] += mt.translation_delta.y;
                                    lb.zoom = new_zoom;
                                    lb.pan = next_pan;
                                    lb.pinch_active = true;
                                    lb.swipe_offset = [0.0, 0.0];
                                    lb.swipe_axis = 0;
                                    lb.swipe_velocity_x = 0.0;
                                    lb.pinch_cooldown_until = now + 0.20;
                                }
                                ctx.request_repaint();
                            }
                        } else if lb_snapshot.pinch_active {
                            if let Some(lb) = app.lightbox_image.as_mut() {
                                lb.pinch_active = false;
                                lb.pinch_cooldown_until = now + 0.20;
                                if lb.zoom <= 1.01 {
                                    lb.zoom = 1.0;
                                    lb.pan = [0.0, 0.0];
                                }
                            }
                        }

                        // 2. Desktop Ctrl+Scroll / trackpad pinch zoom, or wheel photo switching
                        let pointer_pos = ctx.input(|i| {
                            i.pointer
                                .interact_pos()
                                .or_else(|| i.pointer.hover_pos())
                        });
                        let pointer_over_stage = pointer_pos.is_some_and(|p| stage_r.contains(p));
                        let cur_zoom_before_scroll =
                            app.lightbox_image.as_ref().map(|lb| lb.zoom).unwrap_or(1.0);
                        if !multi_touch_active && pointer_over_stage {
                            let (zoom_delta, raw_y, smooth_delta, ctrl_held) = ctx.input(|i| {
                                let raw_y: f32 = i
                                    .raw
                                    .events
                                    .iter()
                                    .filter_map(|ev| match ev {
                                        egui::Event::MouseWheel { unit, delta, .. } => {
                                            let mult = match unit {
                                                egui::MouseWheelUnit::Point => 1.0,
                                                egui::MouseWheelUnit::Line => 40.0,
                                                egui::MouseWheelUnit::Page => 160.0,
                                            };
                                            Some(delta.y * mult)
                                        }
                                        _ => None,
                                    })
                                    .sum();
                                (
                                    i.zoom_delta(),
                                    raw_y,
                                    i.smooth_scroll_delta,
                                    i.modifiers.ctrl || i.modifiers.command,
                                )
                            });
                            let scroll_zoom_factor = if (zoom_delta - 1.0).abs() > 0.001 {
                                zoom_delta
                            } else if (ctrl_held || total == 1 || cur_zoom_before_scroll > 1.05)
                                && raw_y.abs() > 0.05
                            {
                                (raw_y * 0.011).exp()
                            } else {
                                1.0
                            };

                            if (scroll_zoom_factor - 1.0).abs() > 0.001
                                && main_tex.is_some()
                                && !current.is_video
                            {
                                if let Some(lb) = app.lightbox_image.as_mut() {
                                    let old_zoom = lb.zoom.clamp(1.0, LB_MAX_ZOOM);
                                    let new_zoom =
                                        (old_zoom * scroll_zoom_factor).clamp(1.0, LB_MAX_ZOOM);
                                    let anchor = pointer_pos
                                        .map(|p| p - media_box.center())
                                        .unwrap_or(egui::Vec2::ZERO);
                                    lb.pan = lightbox_zoom_toward_point(
                                        old_zoom, new_zoom, lb.pan, anchor,
                                    );
                                    lb.zoom = if new_zoom <= 1.01 { 1.0 } else { new_zoom };
                                    lb.last_scroll_at = now;
                                }
                                ctx.request_repaint();
                            } else if !ctrl_held && cur_zoom_before_scroll <= 1.05 && total > 1 {
                                let primary = if smooth_delta.x.abs() > smooth_delta.y.abs() {
                                    smooth_delta.x
                                } else {
                                    smooth_delta.y
                                };
                                if primary.abs() > 4.0 && now - lb_snapshot.last_scroll_at > 0.16 {
                                    if primary < 0.0 && current_idx + 1 < total {
                                        next_idx = Some(current_idx + 1);
                                    } else if primary > 0.0 && current_idx > 0 {
                                        next_idx = Some(current_idx - 1);
                                    }
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        lb.last_scroll_at = now;
                                    }
                                }
                            }
                        }

                        // 3. Double-click / double-tap toggles 1x <-> 2.5x toward tap point;
                        //    drag pans when zoomed in, or live-swipes left/right & down-to-close at 1x
                        let pinch_active_now = app
                            .lightbox_image
                            .as_ref()
                            .is_some_and(|lb| lb.pinch_active);
                        let pinch_cooldown_until = app
                            .lightbox_image
                            .as_ref()
                            .map(|lb| lb.pinch_cooldown_until)
                            .unwrap_or(0.0);
                        if main_tex.is_some()
                            && !current.is_video
                            && !pinch_active_now
                            && stage_resp.double_clicked()
                        {
                            if let Some(lb) = app.lightbox_image.as_mut() {
                                if lb.zoom > 1.05 {
                                    lb.zoom = 1.0;
                                    lb.pan = [0.0, 0.0];
                                } else {
                                    let anchor = stage_resp
                                        .interact_pointer_pos()
                                        .map(|p| p - media_box.center())
                                        .unwrap_or(egui::Vec2::ZERO);
                                    lb.pan =
                                        lightbox_zoom_toward_point(1.0, 2.5, [0.0, 0.0], anchor);
                                    lb.zoom = 2.5;
                                }
                            }
                        }

                        let cur_zoom = app.lightbox_image.as_ref().map(|lb| lb.zoom).unwrap_or(1.0);
                        if window_focused && !pinch_active_now {
                            if cur_zoom > 1.01 && main_tex.is_some() && !current.is_video {
                                if let Some(lb) = app.lightbox_image.as_mut() {
                                    lb.swipe_offset = [0.0, 0.0];
                                    lb.swipe_axis = 0;
                                    lb.swipe_velocity_x = 0.0;
                                }
                                if stage_resp.dragged() {
                                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                                    let d = stage_resp.drag_delta();
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        lb.pan[0] += d.x;
                                        lb.pan[1] += d.y;
                                    }
                                    ctx.request_repaint();
                                } else if stage_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                                }
                            } else if now >= pinch_cooldown_until {
                                if stage_resp.dragged() {
                                    let d = stage_resp.drag_delta();
                                    let dt = ctx.input(|i| i.stable_dt).max(0.008);
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        lb.swipe_offset[0] += d.x;
                                        lb.swipe_offset[1] += d.y;
                                        if lb.swipe_axis == 0
                                            && (lb.swipe_offset[0].abs() > 8.0
                                                || lb.swipe_offset[1].abs() > 8.0)
                                        {
                                            if lb.swipe_offset[0].abs()
                                                >= lb.swipe_offset[1].abs()
                                                && total > 1
                                            {
                                                lb.swipe_axis = 1;
                                            } else if is_mobile && lb.swipe_offset[1] > 0.0 {
                                                lb.swipe_axis = 2;
                                            }
                                        }
                                        lb.swipe_velocity_x =
                                            lb.swipe_velocity_x * 0.5 + (d.x / dt) * 0.5;
                                    }
                                    ctx.request_repaint();
                                } else if stage_resp.drag_stopped() {
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        match lightbox_decide_swipe(
                                            lb.swipe_offset,
                                            lb.swipe_axis,
                                            lb.swipe_velocity_x,
                                            current_idx,
                                            total,
                                            is_mobile,
                                        ) {
                                            LightboxSwipeOutcome::Next => {
                                                next_idx = Some(current_idx + 1);
                                            }
                                            LightboxSwipeOutcome::Prev => {
                                                next_idx = Some(current_idx - 1);
                                            }
                                            LightboxSwipeOutcome::Close => {
                                                close_now = true;
                                            }
                                            LightboxSwipeOutcome::None => {}
                                        }
                                        lb.swipe_offset = [0.0, 0.0];
                                        lb.swipe_axis = 0;
                                        lb.swipe_velocity_x = 0.0;
                                    }
                                } else if !ctx.input(|i| i.pointer.primary_down()) {
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        if lb.swipe_axis != 0
                                            || lb.swipe_offset[0] != 0.0
                                            || lb.swipe_offset[1] != 0.0
                                        {
                                            lb.swipe_offset = [0.0, 0.0];
                                            lb.swipe_axis = 0;
                                            lb.swipe_velocity_x = 0.0;
                                        }
                                    }
                                }
                            }
                        }

                        let (drag_visual_x, drag_visual_y, active_swipe_axis) = app
                            .lightbox_image
                            .as_ref()
                            .map(|lb| {
                                let vx = if lb.swipe_axis == 1 {
                                    lightbox_apply_swipe_damping(
                                        lb.swipe_offset[0],
                                        current_idx == 0,
                                        current_idx + 1 >= total,
                                    )
                                } else {
                                    0.0
                                };
                                let vy = if lb.swipe_axis == 2 {
                                    lb.swipe_offset[1].max(0.0)
                                } else {
                                    0.0
                                };
                                (vx, vy, lb.swipe_axis)
                            })
                            .unwrap_or((0.0, 0.0, 0));

                        let max_auto_scale = if current.is_sticker { 1.5 } else { 2.5 };
                        if let Some(t) = main_tex {
                            let ts = t.size_vec2();
                            let base_scale = (media_box.width() / ts.x.max(1.0))
                                .min(media_box.height() / ts.y.max(1.0))
                                .min(max_auto_scale);
                            let (zoom, pan) = app
                                .lightbox_image
                                .as_mut()
                                .map(|lb| {
                                    let min_z = if lb.pinch_active { 0.85 } else { 1.0 };
                                    let z = lb.zoom.clamp(min_z, LB_MAX_ZOOM);
                                    let disp = ts * (base_scale * z);
                                    let max_x = ((disp.x - stage_r.width()) * 0.5).max(0.0);
                                    let max_y = ((disp.y - stage_r.height()) * 0.5).max(0.0);
                                    lb.pan[0] = lb.pan[0].clamp(-max_x, max_x);
                                    lb.pan[1] = lb.pan[1].clamp(-max_y, max_y);
                                    (z, vec2(lb.pan[0], lb.pan[1]))
                                })
                                .unwrap_or((1.0, vec2(0.0, 0.0)));
                            let disp_size = ts * (base_scale * zoom);
                            let img_r = egui::Rect::from_center_size(
                                media_box.center() + pan + vec2(drag_visual_x, drag_visual_y),
                                disp_size,
                            );
                            let stage_painter = ui.painter().with_clip_rect(stage_r);
                            stage_painter.image(
                                t.id(),
                                img_r,
                                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            if active_swipe_axis == 1 && drag_visual_x.abs() > 2.0 {
                                let (ntex_opt, dir) = if drag_visual_x < 0.0 {
                                    (next_tex.as_ref(), 1.0_f32)
                                } else {
                                    (prev_tex.as_ref(), -1.0_f32)
                                };
                                if let Some(ntex) = ntex_opt {
                                    let nts = ntex.size_vec2();
                                    let n_base_scale = (media_box.width() / nts.x.max(1.0))
                                        .min(media_box.height() / nts.y.max(1.0))
                                        .min(max_auto_scale);
                                    let n_disp = nts * n_base_scale;
                                    let n_center = pos2(
                                        media_box.center().x
                                            + drag_visual_x
                                            + (stage_r.width() + 16.0) * dir,
                                        media_box.center().y,
                                    );
                                    let n_rect = egui::Rect::from_center_size(n_center, n_disp);
                                    stage_painter.image(
                                        ntex.id(),
                                        n_rect,
                                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                            }
                        } else if !current.is_video {
                            let is_inflight = current.wa_id.as_deref().is_some_and(|w| {
                                app.media_auto_inflight
                                    .contains(&(lb_snapshot.account_id, w.to_owned()))
                            });
                            let dl_failed = current.wa_id.as_deref().is_some_and(|w| {
                                app.media_auto_failed_at
                                    .contains_key(&(lb_snapshot.account_id, w.to_owned()))
                            });
                            let failed = !is_inflight
                                && (tex_failed
                                    || dl_failed
                                    || (!path_exists && current.spec.is_none()));
                            ui.painter().text(
                                media_box.center(),
                                Align2::CENTER_CENTER,
                                if failed {
                                    "Image unavailable"
                                } else {
                                    "Loading full-resolution image…"
                                },
                                FontId::proportional(13.5),
                                palette.secondary,
                            );
                        }

                        // Center Play button overlay for Videos
                        if current.is_video {
                            let play_btn_r =
                                egui::Rect::from_center_size(media_box.center(), vec2(68.0, 68.0));
                            let play_resp = ui.interact(
                                play_btn_r,
                                ui.scope_id().with(("lb-play-vid", current.msg_id)),
                                Sense::click(),
                            );
                            let hovered = play_resp.hovered();
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                play_btn_r.center(),
                                32.0,
                                if hovered {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(6, 11, 14, 210)
                                },
                            );
                            ui.painter().circle_stroke(
                                play_btn_r.center(),
                                32.0,
                                Stroke::new(2.0, palette.accent),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    play_btn_r.center() + vec2(2.0, 0.0),
                                    vec2(28.0, 28.0),
                                ),
                                Icon::Play,
                                Color32::WHITE,
                            );
                            let sub_txt = if is_video_downloading {
                                "Downloading video…"
                            } else if is_video_ready {
                                "Click to play video"
                            } else {
                                "Click to download & play video"
                            };
                            let pill_g = ui.painter().layout_no_wrap(
                                sub_txt.to_owned(),
                                FontId::proportional(11.5),
                                palette.text,
                            );
                            let pill_r = egui::Rect::from_center_size(
                                play_btn_r.center() + vec2(0.0, 50.0),
                                vec2(pill_g.size().x + 20.0, 24.0),
                            );
                            ui.painter().rect_filled(
                                pill_r,
                                CornerRadius::same(12),
                                Color32::from_rgba_unmultiplied(6, 11, 14, 205),
                            );
                            ui.painter().galley(
                                pos2(
                                    pill_r.center().x - pill_g.size().x * 0.5,
                                    pill_r.center().y - pill_g.size().y * 0.5,
                                ),
                                pill_g,
                                palette.text,
                            );
                            if play_resp.clicked() && !is_video_downloading {
                                play_video = true;
                            }
                        }

                        // Floating Left / Right navigation buttons (hidden while zoomed in on mobile)
                        if total > 1 && !(is_mobile && cur_zoom > 1.05) {
                            let prev_enabled = current_idx > 0;
                            let next_enabled = current_idx + 1 < total;
                            let nav_sz = if is_mobile { 32.0 } else { 38.0 };
                            let nav_r = nav_sz * 0.5;
                            let nav_inset = if is_mobile { 22.0 } else { 28.0 };

                            let left_r = egui::Rect::from_center_size(
                                pos2(stage_r.left() + nav_inset, stage_r.center().y),
                                vec2(nav_sz, nav_sz),
                            );
                            let left_resp = ui.interact(
                                left_r,
                                ui.scope_id().with("lb-nav-prev"),
                                Sense::click(),
                            );
                            if prev_enabled && left_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                left_r.center(),
                                nav_r,
                                if !prev_enabled {
                                    Color32::from_rgba_unmultiplied(15, 22, 27, 110)
                                } else if left_resp.hovered() {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(18, 28, 35, 220)
                                },
                            );
                            ui.painter().circle_stroke(
                                left_r.center(),
                                nav_r,
                                Stroke::new(
                                    1.0,
                                    if prev_enabled {
                                        palette.outline_strong
                                    } else {
                                        palette.outline
                                    },
                                ),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(left_r.center(), vec2(16.0, 16.0)),
                                Icon::ArrowLeft,
                                if !prev_enabled {
                                    palette.secondary.gamma_multiply(0.45)
                                } else if left_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    palette.text
                                },
                            );
                            if prev_enabled
                                && left_resp
                                    .on_hover_text("Previous (Left arrow or scroll up)")
                                    .clicked()
                            {
                                next_idx = Some(current_idx - 1);
                            }

                            let right_r = egui::Rect::from_center_size(
                                pos2(stage_r.right() - nav_inset, stage_r.center().y),
                                vec2(nav_sz, nav_sz),
                            );
                            let right_resp = ui.interact(
                                right_r,
                                ui.scope_id().with("lb-nav-next"),
                                Sense::click(),
                            );
                            if next_enabled && right_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                right_r.center(),
                                nav_r,
                                if !next_enabled {
                                    Color32::from_rgba_unmultiplied(15, 22, 27, 110)
                                } else if right_resp.hovered() {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(18, 28, 35, 220)
                                },
                            );
                            ui.painter().circle_stroke(
                                right_r.center(),
                                nav_r,
                                Stroke::new(
                                    1.0,
                                    if next_enabled {
                                        palette.outline_strong
                                    } else {
                                        palette.outline
                                    },
                                ),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(right_r.center(), vec2(16.0, 16.0)),
                                Icon::ArrowRight,
                                if !next_enabled {
                                    palette.secondary.gamma_multiply(0.45)
                                } else if right_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    palette.text
                                },
                            );
                            if next_enabled
                                && right_resp
                                    .on_hover_text("Next (Right arrow or scroll down)")
                                    .clicked()
                            {
                                next_idx = Some(current_idx + 1);
                            }
                        }

                        // Bottom horizontal scrollable thumbnail filmstrip
                        if total > 1 {
                            ui.add_space(6.0);
                            ScrollArea::horizontal()
                                .id_salt(("lb-filmstrip", lb_snapshot.chat_id))
                                .auto_shrink([false, true])
                                .max_height(if is_mobile { 64.0 } else { 72.0 })
                                .scroll_bar_visibility(if is_mobile {
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                                } else {
                                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                                })
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for (i, it) in items.iter().enumerate() {
                                            let is_active = i == current_idx;
                                            let (tr, resp) = ui.allocate_exact_size(
                                                vec2(58.0, 58.0),
                                                Sense::click(),
                                            );
                                            if is_active && need_center_strip {
                                                resp.scroll_to_me(Some(egui::Align::Center));
                                                did_center_strip = true;
                                            }
                                            if !ui.is_rect_visible(tr) {
                                                continue;
                                            }
                                            if resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            ui.painter().rect_filled(
                                                tr,
                                                CornerRadius::same(8),
                                                Color32::from_rgb(0x13, 0x1e, 0x24),
                                            );
                                            let thumb_tex = if it.path.is_empty() {
                                                None
                                            } else if is_interacting {
                                                app.media_textures
                                                    .get(&it.path)
                                                    .and_then(|o| o.clone())
                                            } else {
                                                app.media_texture(ctx, &it.path)
                                            };
                                            if let Some(tex) = thumb_tex.as_ref() {
                                                let ts = tex.size_vec2();
                                                let aspect = ts.x / ts.y.max(1.0);
                                                let uv = if aspect > 1.0 {
                                                    let crop = (1.0 - 1.0 / aspect) * 0.5;
                                                    egui::Rect::from_min_max(
                                                        pos2(crop, 0.0),
                                                        pos2(1.0 - crop, 1.0),
                                                    )
                                                } else {
                                                    let crop = (1.0 - aspect) * 0.5;
                                                    egui::Rect::from_min_max(
                                                        pos2(0.0, crop),
                                                        pos2(1.0, 1.0 - crop),
                                                    )
                                                };
                                                ui.painter().image(
                                                    tex.id(),
                                                    tr.shrink(2.0),
                                                    uv,
                                                    if is_active {
                                                        Color32::WHITE
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 190,
                                                        )
                                                    },
                                                );
                                            }
                                            if it.is_video {
                                                ui.painter().circle_filled(
                                                    tr.center(),
                                                    11.0,
                                                    Color32::from_rgba_unmultiplied(6, 11, 14, 195),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    egui::Rect::from_center_size(
                                                        tr.center() + vec2(1.0, 0.0),
                                                        vec2(11.0, 11.0),
                                                    ),
                                                    Icon::Play,
                                                    Color32::WHITE,
                                                );
                                            }
                                            let border_stroke = if is_active {
                                                Stroke::new(2.0, palette.accent)
                                            } else if resp.hovered() {
                                                Stroke::new(1.2, palette.outline_strong)
                                            } else {
                                                Stroke::new(1.0, palette.outline)
                                            };
                                            ui.painter().rect_stroke(
                                                tr,
                                                CornerRadius::same(8),
                                                border_stroke,
                                                StrokeKind::Inside,
                                            );
                                            if resp.on_hover_text(&it.caption).clicked() {
                                                next_idx = Some(i);
                                            }
                                        }
                                    });
                                });
                        }
                    });
            });
        });

    if did_center_strip {
        if let Some(lb) = app.lightbox_image.as_mut() {
            lb.centered_msg_id = Some(current.msg_id);
        }
    }

    if let Some(target_i) = next_idx {
        if let Some(target) = items.get(target_i) {
            if let Some(lb) = app.lightbox_image.as_mut() {
                lb.msg_id = target.msg_id;
                lb.zoom = 1.0;
                lb.pan = [0.0, 0.0];
                lb.swipe_offset = [0.0, 0.0];
                lb.swipe_axis = 0;
                lb.swipe_velocity_x = 0.0;
                lb.pinch_active = false;
            }
        }
    }

    if play_video {
        if is_video_ready {
            crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
        } else if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
            app.pending_open_video_wa_id = Some(wid.clone());
            app.push_toast(
                "Downloading Video",
                "Fetching video from WhatsApp…".to_owned(),
                "Media",
            );
            app.request_media_download(
                lb_snapshot.account_id,
                chat_jid.clone(),
                wid,
                spec,
                false,
                false,
                current.outgoing,
                current.sender_jid.clone(),
            );
        } else if !current.path.is_empty() {
            crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
        }
    }

    if open_externally && !current.path.is_empty() {
        crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
    }

    if save_copy {
        let needs_remote_download = (!path_exists
            || current.path.contains("_thumb_")
            || (current.is_video && !is_video_ready))
            && current.wa_id.is_some()
            && current.spec.is_some();
        if needs_remote_download {
            if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
                app.push_toast(
                    "Saving Media",
                    "Downloading full media to Downloads…".to_owned(),
                    "Downloads",
                );
                app.request_media_download(
                    lb_snapshot.account_id,
                    chat_jid,
                    wid,
                    spec,
                    true,
                    false,
                    current.outgoing,
                    current.sender_jid.clone(),
                );
            }
        } else {
            match std::fs::read(&current.path) {
                Ok(bytes) => {
                    let default_name = if current.is_video {
                        "obsidian_video.mp4"
                    } else {
                        "obsidian_photo.jpg"
                    };
                    let fname = std::path::Path::new(&current.path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(default_name)
                        .to_owned();
                    let dir = crate::model::resolve_download_dir(&app.settings.download_folder);
                    if let Err(err) = std::fs::create_dir_all(&dir) {
                        app.push_toast(
                            "Save Failed",
                            format!("Could not create folder: {err}"),
                            "Downloads",
                        );
                    } else {
                        let dest = dir.join(&fname);
                        if let Err(err) = std::fs::write(&dest, &bytes) {
                            app.push_toast(
                                "Save Failed",
                                format!("Could not save file: {err}"),
                                "Downloads",
                            );
                        } else {
                            app.record_download_at(
                                &fname,
                                bytes.len() as u64,
                                &dest.to_string_lossy(),
                            );
                        }
                    }
                }
                Err(err) => {
                    app.push_toast(
                        "Save Failed",
                        format!("Media file could not be read: {err}"),
                        "Downloads",
                    );
                }
            }
        }
    }

    if close_now {
        app.lightbox_image = None;
    }
}

/// Sleek Forward Message picker modal with instant chat search.
fn show_forward_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some((src_chat_id, src_msg_id)) = app.forward_target else {
        return;
    };
    let batch_count = app.multi_forward_msgs.len();
    let preview: String = if batch_count > 1 {
        format!("Forwarding {batch_count} selected messages")
    } else {
        app.active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == src_chat_id))
            .and_then(|c| c.messages.iter().find(|m| m.id == src_msg_id))
            .map(|m| {
                if !m.body.trim().is_empty() {
                    m.body.chars().take(80).collect()
                } else if let Some(cap) = &m.media_caption {
                    format!("Media: {cap}")
                } else {
                    "Media message".to_owned()
                }
            })
            .unwrap_or_else(|| "Message".to_owned())
    };

    let query = app.forward_query.trim().to_lowercase();
    let targets: Vec<(u64, String, bool)> = app
        .active_account()
        .map(|a| {
            a.chats
                .iter()
                .filter(|c| {
                    query.is_empty()
                        || c.name.to_lowercase().contains(&query)
                        || c.phone.to_lowercase().contains(&query)
                })
                .take(40)
                .map(|c| (c.id, c.name.clone(), c.is_group))
                .collect()
        })
        .unwrap_or_default();

    let mut close_now = false;
    let mut chosen_chat: Option<u64> = None;

    let mut fwd_open = true;
    show_sheet_or_window(
        ctx,
        "Forward Message",
        380.0,
        420.0,
        14,
        14,
        palette.panel,
        palette,
        &mut fwd_open,
        |ui| {
            let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
            if !is_mobile {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Forward to…")
                            .size(15.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, palette, Icon::Close, 24.0, false, "Close (Esc)")
                            .clicked()
                        {
                            close_now = true;
                        }
                    });
                });
            }
            ui.add_space(4.0);
            Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(&preview).size(12.0).color(palette.secondary));
                });
            ui.add_space(8.0);
            ui.add(
                TextEdit::singleline(&mut app.forward_query)
                    .hint_text("Search contacts or groups…")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ScrollArea::vertical()
                .id_salt("forward-chat-list")
                .max_height(ui.available_height().max(100.0))
                .show(ui, |ui| {
                    if targets.is_empty() {
                        ui.label(
                            RichText::new("No matching chats found.")
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    }
                    for (cid, cname, is_grp) in &targets {
                        let row_w = ui.available_width();
                        let row_h = if is_mobile { 46.0 } else { 36.0 };
                        let (r, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(8),
                                palette.surface_hover,
                            );
                        }
                        let name_max_w = (r.width() - if *is_grp { 64.0 } else { 20.0 }).max(60.0);
                        crate::emoji::paint_singleline_with_emoji(
                            ui.painter(),
                            ui.ctx(),
                            pos2(r.left() + 10.0, r.center().y - 8.0),
                            name_max_w,
                            cname,
                            FontId::proportional(13.0),
                            palette.text,
                        );
                        if *is_grp {
                            ui.painter().text(
                                pos2(r.right() - 10.0, r.center().y),
                                Align2::RIGHT_CENTER,
                                "Group",
                                FontId::proportional(10.5),
                                palette.secondary,
                            );
                        }
                        if resp.clicked() {
                            chosen_chat = Some(*cid);
                        }
                    }
                });
        },
    );
    if !fwd_open {
        close_now = true;
    }

    if let Some(target_cid) = chosen_chat {
        if app.multi_forward_msgs.len() > 1 {
            app.forward_selected_messages(src_chat_id, target_cid);
        } else {
            app.multi_forward_msgs.clear();
            app.forward_message_to_chat(target_cid);
        }
    } else if close_now {
        app.forward_target = None;
        app.multi_forward_msgs.clear();
        app.forward_query.clear();
    }
}

struct StarredItemRow {
    acc_id: u64,
    chat_id: u64,
    msg_id: u64,
    acc_name: String,
    chat_name: String,
    sender: String,
    ts: String,
    body: String,
}

/// Dedicated All Starred Messages browser across every chat and account with jump-to-message.
fn show_starred_messages_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.starred_view_open {
        return;
    }

    let q = app.starred_query.trim().to_lowercase();
    let mut items: Vec<StarredItemRow> = Vec::new();
    for acc in &app.accounts {
        for chat in &acc.chats {
            for m in chat.messages.iter().rev() {
                if !m.starred {
                    continue;
                }
                let text = if !m.body.trim().is_empty() {
                    m.body.replace('\n', " ")
                } else if let Some(att) = &m.attachment {
                    format!("File: {}", att.filename)
                } else if m.voice_note.is_some() {
                    "Voice message".to_owned()
                } else if let Some(cap) = &m.media_caption {
                    cap.clone()
                } else {
                    "Media message".to_owned()
                };
                if !q.is_empty()
                    && !text.to_lowercase().contains(&q)
                    && !chat.name.to_lowercase().contains(&q)
                    && !m.sender.to_lowercase().contains(&q)
                {
                    continue;
                }
                items.push(StarredItemRow {
                    acc_id: acc.id,
                    chat_id: chat.id,
                    msg_id: m.id,
                    acc_name: acc.name.clone(),
                    chat_name: chat.name.clone(),
                    sender: m.sender.clone(),
                    ts: m.timestamp.clone(),
                    body: text,
                });
            }
        }
    }

    let mut open = true;
    let mut jump_to: Option<(u64, u64, u64)> = None;
    let mut unstar_target: Option<(u64, u64, u64)> = None;

    show_sheet_or_window(
        ctx,
        "All Starred Messages",
        520.0,
        480.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut app.starred_query)
                        .desired_width(ui.available_width())
                        .hint_text("Filter starred messages by text, sender, or chat…"),
                );
            });
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("starred-messages-scroll")
                .max_height(ui.available_height().max(100.0))
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.add_space(36.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("No starred messages yet")
                                    .size(14.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Right-click any message and choose Star message to save it here.")
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        });
                    } else {
                        for item in &items {
                            let row = Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let hdr_w = (ui.available_width() - 128.0).max(80.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(hdr_w, 0.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_max_width(hdr_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{}  in  {}",
                                                            item.sender, item.chat_name
                                                        ))
                                                        .size(12.2)
                                                        .strong()
                                                        .color(palette.text),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(
                                                        RichText::new("Unstar")
                                                            .size(10.5)
                                                            .color(palette.secondary),
                                                    )
                                                    .clicked()
                                                {
                                                    unstar_target = Some((item.acc_id, item.chat_id, item.msg_id));
                                                }
                                                ui.label(
                                                    RichText::new(format!("{} · {}", item.acc_name, item.ts))
                                                        .size(10.5)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    let prev_w = (ui.available_width() - 4.0).max(80.0);
                                    let (pr, _) = ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        prev_w,
                                        &item.body,
                                        FontId::proportional(12.2),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if row.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if row.clicked() {
                                jump_to = Some((item.acc_id, item.chat_id, item.msg_id));
                            }
                            ui.add_space(6.0);
                        }
                    }
                });
        },
    );

    if !open {
        app.starred_view_open = false;
    }
    if let Some((aid, cid, mid)) = unstar_target {
        if let Some(m) = app
            .accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
            .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
        {
            m.starred = false;
            app.dirty = true;
        }
    }
    if let Some((aid, cid, mid)) = jump_to {
        app.starred_view_open = false;
        app.jump_to_account_chat_msg(aid, cid, mid);
    }
}

struct UnifiedInboxRow {
    acc_id: u64,
    chat_id: u64,
    acc_name: String,
    acc_col: Color32,
    chat_name: String,
    preview: String,
    last_time: String,
    unread_count: usize,
    pinned: bool,
    last_ts: i64,
}

/// Unified Inbox showing all active (or filtered unread) conversations across every enabled account.
fn show_unified_inbox_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.unified_inbox_open {
        return;
    }

    let unread_only_id = egui::Id::unique("unified-modal-unread-only");
    let query_id = egui::Id::unique("unified-modal-query");
    let mut unread_only: bool = ctx.data(|d| d.get_temp(unread_only_id)).unwrap_or(false);
    let mut query: String = ctx.data(|d| d.get_temp(query_id)).unwrap_or_default();
    let trimmed_q = query.trim().to_lowercase();

    let mut total_active = 0usize;
    let mut total_unread = 0usize;
    let mut rows: Vec<UnifiedInboxRow> = Vec::new();
    for acc in &app.accounts {
        if !acc.enabled
            || acc.provider.is_web_app()
            || matches!(
                app.link_status(acc.id),
                crate::live::LiveLinkStatus::LoggedOut
            )
        {
            continue;
        }
        let col = acc.color();
        for chat in &acc.chats {
            if chat.archived {
                continue;
            }
            total_active += 1;
            if chat.unread_count > 0 {
                total_unread += 1;
            }
            if unread_only && chat.unread_count == 0 {
                continue;
            }
            if !trimmed_q.is_empty() && !crate::search::chat_matches_query(chat, &trimmed_q) {
                continue;
            }
            rows.push(UnifiedInboxRow {
                acc_id: acc.id,
                chat_id: chat.id,
                acc_name: acc.name.clone(),
                acc_col: col,
                chat_name: chat.display_name().to_owned(),
                preview: chat.last_preview(),
                last_time: chat.last_time.clone(),
                unread_count: chat.unread_count,
                pinned: chat.pinned,
                last_ts: chat.last_timestamp_secs,
            });
        }
    }
    rows.sort_by_key(|r| (std::cmp::Reverse(r.pinned), std::cmp::Reverse(r.last_ts)));

    let mut open = true;
    let mut jump_target: Option<(u64, u64)> = None;
    let mut mark_all = false;

    show_sheet_or_window(
        ctx,
        "Unified Inbox",
        520.0,
        490.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.horizontal(|ui| {
                let summary_w = (ui.available_width() - 104.0).max(80.0);
                ui.allocate_ui_with_layout(
                    vec2(summary_w, 0.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_max_width(summary_w);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(
                            RichText::new(format!(
                                "{} active · {} unread across all accounts",
                                total_active, total_unread
                            ))
                            .size(12.2)
                            .color(palette.secondary),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if total_unread > 0
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Mark All Read")
                                        .size(11.0)
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                    {
                        mark_all = true;
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if pill_chip(ui, palette, "All Active", Some(total_active), !unread_only).clicked() {
                    unread_only = false;
                }
                if pill_chip(ui, palette, "Unread", Some(total_unread), unread_only).clicked() {
                    unread_only = true;
                }
                ui.add_space(4.0);
                ui.add(
                    TextEdit::singleline(&mut query)
                        .hint_text("Filter chats…")
                        .desired_width((ui.available_width() - 6.0).max(90.0)),
                );
            });
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("unified-inbox-scroll")
                .max_height(ui.available_height().max(100.0))
                .show(ui, |ui| {
                    if rows.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if unread_only {
                                    "You're all caught up!"
                                } else {
                                    "No active conversations yet"
                                })
                                .size(14.5)
                                .strong()
                                .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Active chats from all your connected WhatsApp accounts will appear here.",
                                )
                                .size(12.0)
                                .color(palette.secondary),
                            );
                        });
                    } else {
                        for entry in &rows {
                            let row = Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (dr, _) =
                                            ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 4.5, entry.acc_col);
                                        let name_w = (ui.available_width() - 96.0).max(70.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(name_w, 0.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_max_width(name_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&entry.chat_name)
                                                            .size(13.0)
                                                            .strong()
                                                            .color(palette.text),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&entry.acc_name)
                                                            .size(10.5)
                                                            .color(palette.dim),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if entry.unread_count > 0 {
                                                    Frame::new()
                                                        .fill(palette.accent)
                                                        .corner_radius(CornerRadius::same(9))
                                                        .inner_margin(Margin::symmetric(6, 1))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(
                                                                    entry.unread_count.to_string(),
                                                                )
                                                                .size(10.5)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                            );
                                                        });
                                                }
                                                ui.label(
                                                    RichText::new(&entry.last_time)
                                                        .size(10.5)
                                                        .color(palette.secondary),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    let prev_w = (ui.available_width() - 4.0).max(80.0);
                                    let (pr, _) = ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        prev_w,
                                        &entry.preview,
                                        FontId::proportional(12.0),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if row.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if row.clicked() {
                                jump_target = Some((entry.acc_id, entry.chat_id));
                            }
                            ui.add_space(6.0);
                        }
                    }
                });
        },
    );

    ctx.data_mut(|d| {
        d.insert_temp(unread_only_id, unread_only);
        d.insert_temp(query_id, query);
    });

    if !open {
        app.unified_inbox_open = false;
    }
    if mark_all {
        app.mark_all_accounts_read();
    }
    if let Some((aid, cid)) = jump_target {
        app.unified_inbox_open = false;
        app.jump_to_account_chat(aid, Some(cid));
    }
}

/// WhatsApp-style Message Info popup showing delivery, read, and voice played receipts (+ timestamps).
fn show_message_info_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some((chat_id, msg_id)) = app.message_info_target else {
        return;
    };
    let Some(info) = app.resolve_message_info(chat_id, msg_id) else {
        app.message_info_target = None;
        return;
    };

    let mut open = true;
    show_sheet_or_window(
        ctx,
        "Message Info",
        388.0,
        450.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            // Message preview card
            Frame::new()
                .fill(palette.bubble_out)
                .stroke(Stroke::new(1.0, palette.bubble_out_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let short: String = info.preview.chars().take(120).collect();
                    ui.label(RichText::new(short).size(12.8).color(palette.text));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let (ic, ic_col) = match info.status {
                            crate::model::DeliveryStatus::Pending => (Icon::Clock, palette.dim),
                            crate::model::DeliveryStatus::Sent => {
                                (Icon::CheckSingle, palette.secondary)
                            }
                            crate::model::DeliveryStatus::Delivered => {
                                (Icon::CheckDouble, palette.secondary)
                            }
                            crate::model::DeliveryStatus::Read
                            | crate::model::DeliveryStatus::Played => {
                                (Icon::CheckDouble, palette.read)
                            }
                        };
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 12.0), Sense::hover());
                        paint_icon(ui.painter(), r, ic, ic_col);
                        if info.is_voice
                            && info.status == crate::model::DeliveryStatus::Played
                        {
                            let (mr, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_icon(ui.painter(), mr, Icon::Mic, palette.read);
                        }
                        ui.label(
                            RichText::new(format!("{} · {}", info.timestamp, info.status.label()))
                                .size(11.0)
                                .color(if matches!(
                                    info.status,
                                    crate::model::DeliveryStatus::Read
                                        | crate::model::DeliveryStatus::Played
                                ) {
                                    palette.read
                                } else {
                                    palette.secondary
                                }),
                        );
                    });
                });

            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("msg-info-scroll")
                .max_height(ui.available_height().max(100.0))
                .show(ui, |ui| {
                    if !info.is_group {
                        let status_row =
                            |ui: &mut Ui, icon: Icon, icon_col: Color32, title: &str, time_val: &Option<String>, done: bool| {
                                Frame::new()
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            let (ir, _) = ui.allocate_exact_size(
                                                vec2(15.0, 14.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(ui.painter(), ir, icon, icon_col);
                                            ui.label(
                                                RichText::new(title)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(if done {
                                                        palette.text
                                                    } else {
                                                        palette.dim
                                                    }),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let t = time_val.as_deref().unwrap_or(
                                                        if done { "Recorded" } else { "—" },
                                                    );
                                                    ui.label(
                                                        RichText::new(t).size(11.5).color(
                                                            if done {
                                                                palette.secondary
                                                            } else {
                                                                palette.dim
                                                            },
                                                        ),
                                                    );
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(6.0);
                            };

                        if info.is_voice {
                            let played_done = info.status == crate::model::DeliveryStatus::Played;
                            status_row(
                                ui,
                                Icon::Mic,
                                if played_done { palette.read } else { palette.dim },
                                "Played",
                                &info.direct_played_time,
                                played_done,
                            );
                        }
                        let read_done = matches!(
                            info.status,
                            crate::model::DeliveryStatus::Read
                                | crate::model::DeliveryStatus::Played
                        );
                        status_row(
                            ui,
                            Icon::CheckDouble,
                            if read_done { palette.read } else { palette.dim },
                            "Read",
                            &info.direct_read_time,
                            read_done,
                        );
                        let deliv_done = matches!(
                            info.status,
                            crate::model::DeliveryStatus::Delivered
                                | crate::model::DeliveryStatus::Read
                                | crate::model::DeliveryStatus::Played
                        );
                        status_row(
                            ui,
                            Icon::CheckDouble,
                            if deliv_done {
                                palette.secondary
                            } else {
                                palette.dim
                            },
                            "Delivered",
                            &info.direct_delivered_time,
                            deliv_done,
                        );
                        return;
                    }

                    let render_member_rows = |ui: &mut Ui, rows: &[(String, Option<String>, Option<String>)]| {
                        for (name, sub, t) in rows {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(RichText::new(name).size(12.2).color(palette.text));
                                    if let Some(p) = sub {
                                        ui.label(RichText::new(p).size(10.5).color(palette.dim));
                                    }
                                });
                                if let Some(ts_str) = t {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(ts_str)
                                                    .size(10.8)
                                                    .color(palette.secondary),
                                            );
                                        },
                                    );
                                }
                            });
                            ui.add_space(4.0);
                        }
                    };

                    if info.is_voice {
                        let p_cnt = info.played_rows.len();
                        let played_hdr = match info.expected_others {
                            Some(tot) => format!("Played by ({p_cnt}/{tot})"),
                            None => format!("Played by ({p_cnt})"),
                        };
                        ui.label(RichText::new(played_hdr).size(12.0).strong().color(palette.read));
                        ui.add_space(4.0);
                        if info.played_rows.is_empty() {
                            ui.label(
                                RichText::new("No one has played this voice message yet")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        } else {
                            render_member_rows(ui, &info.played_rows);
                        }
                        if let Some(tot) = info.expected_others {
                            let rem_play = tot.saturating_sub(p_cnt);
                            if rem_play > 0 && p_cnt > 0 {
                                ui.label(
                                    RichText::new(format!("{rem_play} remaining to play"))
                                        .size(11.0)
                                        .color(palette.dim),
                                );
                            }
                        }
                        ui.add_space(10.0);
                    }

                    let total_read = info.played_rows.len() + info.read_rows.len();
                    let read_hdr = match info.expected_others {
                        Some(tot) => format!("Read by ({total_read}/{tot})"),
                        None => format!("Read by ({total_read})"),
                    };
                    ui.label(RichText::new(read_hdr).size(12.0).strong().color(palette.read));
                    ui.add_space(4.0);
                    if info.read_rows.is_empty() {
                        let msg_txt = if !info.played_rows.is_empty() {
                            "Everyone who read it has also played it"
                        } else if info.delivered_rows.is_empty()
                            && matches!(
                                info.status,
                                crate::model::DeliveryStatus::Read
                                    | crate::model::DeliveryStatus::Played
                            )
                        {
                            "Read by everyone (historical message — WhatsApp only retains per-member lists for recent messages)"
                        } else {
                            "No read receipts yet"
                        };
                        ui.label(RichText::new(msg_txt).size(11.5).color(palette.dim));
                    } else {
                        render_member_rows(ui, &info.read_rows);
                    }
                    if let Some(tot) = info.expected_others {
                        let rem_read = tot.saturating_sub(total_read);
                        if rem_read > 0 && total_read > 0 {
                            ui.label(
                                RichText::new(format!("{rem_read} remaining (or read receipts off)"))
                                    .size(11.0)
                                    .color(palette.dim),
                            );
                        }
                    }

                    ui.add_space(10.0);
                    let total_deliv = total_read + info.delivered_rows.len();
                    let deliv_hdr = match info.expected_others {
                        Some(tot) => format!("Delivered to ({total_deliv}/{tot})"),
                        None => format!("Delivered to ({total_deliv})"),
                    };
                    ui.label(
                        RichText::new(deliv_hdr)
                            .size(12.0)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(4.0);
                    if info.delivered_rows.is_empty() {
                        let empty_msg = if total_read > 0 {
                            "Everyone who received it has already read it"
                        } else {
                            "Waiting for delivery receipts…"
                        };
                        ui.label(RichText::new(empty_msg).size(11.5).color(palette.dim));
                    } else {
                        render_member_rows(ui, &info.delivered_rows);
                    }

                    if let Some(tot) = info.expected_others {
                        let rem = tot.saturating_sub(total_deliv);
                        if rem > 0 {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("{rem} remaining not yet delivered"))
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        }
                    }
                });
        },
    );

    if !open {
        app.message_info_target = None;
    }
}

fn show_poll_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.poll_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Create WhatsApp Poll",
        420.0,
        340.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new("Question")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.poll_question_input)
                    .desired_width(ui.available_width())
                    .hint_text("Ask a question…"),
            );
            ui.label(
                RichText::new("Options (one per line, 2–12 options)")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::multiline(&mut app.poll_options_input)
                    .desired_rows(5)
                    .desired_width(ui.available_width())
                    .hint_text("Option 1\nOption 2\nOption 3"),
            );
            ui.checkbox(&mut app.poll_multi_select, "Allow multiple answers");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Send Poll")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.poll_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_create_poll();
    } else if !open {
        app.poll_modal_open = false;
    }
}

fn show_location_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.location_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Share Location",
        430.0,
        350.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            ui.label(
                RichText::new("Paste Google Maps Link (optional auto-fill)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.horizontal(|ui| {
                let link_edit = ui.add(
                    TextEdit::singleline(&mut app.location_maps_url_input)
                        .desired_width((ui.available_width() - 88.0).max(120.0))
                        .hint_text("https://maps.google.com/?q=37.7749,-122.4194"),
                );
                if (ui.button("Parse Link").clicked() || link_edit.changed())
                    && !app.location_maps_url_input.trim().is_empty()
                {
                    if let Some((lat, lon)) =
                        crate::desktop_services::parse_maps_coords(&app.location_maps_url_input)
                    {
                        app.location_lat_input = format!("{lat:.6}");
                        app.location_lon_input = format!("{lon:.6}");
                    }
                }
            });
            ui.horizontal(|ui| {
                let half = ((ui.available_width() - 8.0) * 0.5).max(80.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Latitude")
                            .size(11.5)
                            .color(palette.secondary),
                    );
                    ui.add(
                        TextEdit::singleline(&mut app.location_lat_input)
                            .desired_width(half)
                            .hint_text("37.7749"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Longitude")
                            .size(11.5)
                            .color(palette.secondary),
                    );
                    ui.add(
                        TextEdit::singleline(&mut app.location_lon_input)
                            .desired_width(half)
                            .hint_text("-122.4194"),
                    );
                });
            });
            ui.label(
                RichText::new("Place Name (optional)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.location_name_input)
                    .desired_width(ui.available_width())
                    .hint_text("Coffee Shop"),
            );
            ui.label(
                RichText::new("Address (optional)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.location_address_input)
                    .desired_width(ui.available_width())
                    .hint_text("123 Market St"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Send Location")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.location_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_share_location();
    } else if !open {
        app.location_modal_open = false;
    }
}

fn show_new_group_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.new_group_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Create WhatsApp Group",
        420.0,
        310.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new("Group Subject")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.new_group_name_input)
                    .desired_width(ui.available_width())
                    .hint_text("Project Team"),
            );
            ui.label(
                RichText::new("Members (phone numbers separated by comma or newline)")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::multiline(&mut app.new_group_members_input)
                    .desired_rows(4)
                    .desired_width(ui.available_width())
                    .hint_text("+15551234567, +447700900123"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Create Group")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.new_group_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_create_group();
    } else if !open {
        app.new_group_modal_open = false;
    }
}

fn show_status_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.status_modal_open {
        return;
    }
    let mut open = true;
    let mut post_now = false;
    let updates = app
        .active_account()
        .map(|a| a.status_updates.clone())
        .unwrap_or_default();

    show_sheet_or_window(
        ctx,
        "WhatsApp Status (Last 48h)",
        480.0,
        490.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Post Text Status")
                            .size(12.0)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add(
                        TextEdit::multiline(&mut app.status_compose_input)
                            .desired_rows(2)
                            .desired_width(ui.available_width())
                            .hint_text("Share a quick status update with your contacts…"),
                    );
                    ui.horizontal(|ui| {
                        const SWATCHES: [Color32; 5] = [
                            Color32::from_rgb(0x1F, 0x6E, 0x4A),
                            Color32::from_rgb(0x25, 0x4E, 0x80),
                            Color32::from_rgb(0x6B, 0x2D, 0x5C),
                            Color32::from_rgb(0x8C, 0x4A, 0x1F),
                            Color32::from_rgb(0x20, 0x24, 0x2A),
                        ];
                        for (i, col) in SWATCHES.iter().enumerate() {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 8.0, *col);
                            if app.status_bg_index == i {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    9.5,
                                    Stroke::new(1.5, palette.accent),
                                );
                            }
                            if resp.clicked() {
                                app.status_bg_index = i;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Post Status")
                                            .size(12.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                post_now = true;
                            }
                        });
                    });
                });

            ui.label(
                RichText::new(format!("Recent Updates ({})", updates.len()))
                    .size(12.0)
                    .strong()
                    .color(palette.secondary),
            );
            ScrollArea::vertical()
                .id_salt("status-updates-scroll")
                .max_height(ui.available_height().max(110.0))
                .show(ui, |ui| {
                    if updates.is_empty() {
                        ui.label(
                            RichText::new("No recent contact status updates yet.")
                                .size(12.0)
                                .color(palette.dim),
                        );
                    } else {
                        for st in &updates {
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&st.sender_name)
                                                .size(12.5)
                                                .strong()
                                                .color(palette.accent),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&st.timestamp)
                                                        .size(10.5)
                                                        .color(palette.dim),
                                                );
                                            },
                                        );
                                    });
                                    if !st.text.is_empty() {
                                        ui.label(
                                            RichText::new(&st.text).size(12.2).color(palette.text),
                                        );
                                    }
                                    if st.media_path.is_some() {
                                        ui.label(
                                            RichText::new("[Media status]")
                                                .size(11.5)
                                                .color(palette.secondary),
                                        );
                                    }
                                });
                            ui.add_space(5.0);
                        }
                    }
                });
        },
    );

    if post_now {
        app.submit_post_status();
    }
    if !open {
        app.status_modal_open = false;
    }
}

fn show_encrypted_backup_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(path) = app.pending_encrypted_backup_path.clone() else {
        return;
    };
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("backup.obsbackup")
        .to_owned();
    let mut open = true;
    let mut unlock = false;
    show_sheet_or_window(
        ctx,
        "Unlock Encrypted Backup",
        380.0,
        220.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new(format!("Enter password to decrypt {fname}:"))
                    .size(12.2)
                    .color(palette.secondary),
            );
            let pw = ui.add(
                TextEdit::singleline(&mut app.backup_restore_password_input)
                    .password(true)
                    .desired_width(ui.available_width())
                    .hint_text("Backup password…"),
            );
            let enter = pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Unlock & Restore")
                                    .size(12.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                        || enter
                    {
                        unlock = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.pending_encrypted_backup_path = None;
                        app.backup_restore_password_input.clear();
                    }
                });
            });
        },
    );
    if unlock {
        app.unlock_and_restore_encrypted_backup();
    } else if !open {
        app.pending_encrypted_backup_path = None;
        app.backup_restore_password_input.clear();
    }
}

fn format_countdown_secs(secs_left: i64) -> String {
    if secs_left <= 0 {
        "Due now".to_owned()
    } else if secs_left >= 86_400 {
        format!(
            "in {}d {}h",
            secs_left / 86_400,
            (secs_left % 86_400) / 3600
        )
    } else if secs_left >= 3600 {
        format!("in {}h {}m", secs_left / 3600, (secs_left % 3600) / 60)
    } else {
        format!("in {}m", (secs_left / 60).max(1))
    }
}

fn show_scheduled_reminders_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.scheduled_modal_open {
        return;
    }
    let mut open = app.scheduled_modal_open;
    let now_secs = chrono::Utc::now().timestamp();
    let sched_snap = app.scheduled_messages.clone();
    let rem_snap = app.reminders.clone();
    let mut send_now_id: Option<u64> = None;
    let mut cancel_sched_id: Option<u64> = None;
    let mut cancel_rem_id: Option<u64> = None;
    let mut jump_rem: Option<(u64, u64, u64)> = None;

    show_sheet_or_window(
        ctx,
        "Scheduled Messages & Reminders",
        480.0,
        440.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ScrollArea::vertical()
                .id_salt("scheduled-reminders-scroll")
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Scheduled Messages ({})", sched_snap.len()))
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    if sched_snap.is_empty() {
                        ui.label(
                            RichText::new(
                                "No scheduled messages queued. Use the 'Later' button when composing.",
                            )
                            .size(11.8)
                            .color(palette.dim),
                        );
                    } else {
                        for sm in &sched_snap {
                            let when = chrono::Local
                                .timestamp_opt(sm.send_at_secs, 0)
                                .single()
                                .map(|dt| dt.format("%b %d, %H:%M").to_string())
                                .unwrap_or_else(|| "Scheduled".to_owned());
                            let countdown = format_countdown_secs(sm.send_at_secs - now_secs);
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&sm.chat_name)
                                                .size(13.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{when} · {countdown}"))
                                                        .size(11.0)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&sm.body)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Send Now").clicked() {
                                            send_now_id = Some(sm.id);
                                        }
                                        if ui
                                            .small_button(
                                                RichText::new("Cancel").color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            cancel_sched_id = Some(sm.id);
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!("Message Reminders ({})", rem_snap.len()))
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    if rem_snap.is_empty() {
                        ui.label(
                            RichText::new(
                                "No active reminders. Open any message menu and pick 'Remind me'.",
                            )
                            .size(11.8)
                            .color(palette.dim),
                        );
                    } else {
                        for rm in &rem_snap {
                            let when = chrono::Local
                                .timestamp_opt(rm.remind_at_secs, 0)
                                .single()
                                .map(|dt| dt.format("%b %d, %H:%M").to_string())
                                .unwrap_or_else(|| "Reminder".to_owned());
                            let countdown = format_countdown_secs(rm.remind_at_secs - now_secs);
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{} · {}", rm.sender, rm.chat_name))
                                                .size(13.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{when} · {countdown}"))
                                                        .size(11.0)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&rm.preview)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Jump to Message").clicked() {
                                            jump_rem = Some((rm.account_id, rm.chat_id, rm.msg_id));
                                        }
                                        if ui
                                            .small_button(
                                                RichText::new("Dismiss").color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            cancel_rem_id = Some(rm.id);
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }
                });
        },
    );

    app.scheduled_modal_open = open;
    if let Some(id) = send_now_id {
        app.send_scheduled_now(id);
    }
    if let Some(id) = cancel_sched_id {
        app.cancel_scheduled(id);
    }
    if let Some(id) = cancel_rem_id {
        app.cancel_reminder(id);
    }
    if let Some((aid, cid, mid)) = jump_rem {
        app.scheduled_modal_open = false;
        app.jump_to_account_chat_msg(aid, cid, mid);
    }
}

fn show_incoming_share_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(share) = app.pending_incoming_share.clone() else {
        return;
    };
    let mut open = true;
    let mut picked: Option<(u64, u64)> = None;
    let mut cancel = false;

    show_sheet_or_window(
        ctx,
        "Share to OnyxHub",
        420.0,
        480.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            let mut summary = String::new();
            if let Some(p) = &share.file_path {
                let fname = std::path::Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Shared item");
                summary.push_str(&format!("Attachment: {fname}"));
            }
            let t = share.text.trim();
            if !t.is_empty() {
                if !summary.is_empty() {
                    summary.push('\n');
                }
                let preview: String = t.chars().take(120).collect();
                summary.push_str(&preview);
            }
            if summary.is_empty() {
                summary.push_str("Choose a chat to receive this shared item.");
            }
            ui.add(
                egui::Label::new(RichText::new(summary).size(12.0).color(palette.secondary)).wrap(),
            );
            ui.add_space(6.0);
            ui.add(
                TextEdit::singleline(&mut app.share_picker_query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search chats…"),
            );
            ui.add_space(6.0);
            let q = app.share_picker_query.trim().to_lowercase();
            let mut candidates: Vec<(u64, u64, String, String, i64)> = Vec::new();
            for acc in &app.accounts {
                if !acc.enabled || acc.provider.is_web_app() {
                    continue;
                }
                for c in &acc.chats {
                    if c.archived {
                        continue;
                    }
                    if !q.is_empty() && !crate::search::chat_matches_query(c, &q) {
                        continue;
                    }
                    candidates.push((
                        acc.id,
                        c.id,
                        c.display_name().to_owned(),
                        acc.name.clone(),
                        c.last_timestamp_secs,
                    ));
                }
            }
            candidates.sort_by_key(|r| std::cmp::Reverse(r.4));
            let scroll_h = (ui.available_height() - 44.0).max(80.0);
            ScrollArea::vertical()
                .id_salt("incoming-share-chats")
                .max_height(scroll_h)
                .show(ui, |ui| {
                    if candidates.is_empty() {
                        ui.label(
                            RichText::new("No matching chats found")
                                .size(12.0)
                                .color(palette.dim),
                        );
                    }
                    for (aid, cid, cname, aname, _) in candidates.iter().take(60) {
                        if ui
                            .add_sized(
                                vec2(ui.available_width(), 40.0),
                                egui::Button::new(
                                    RichText::new(format!("{cname} · {aname}"))
                                        .size(13.0)
                                        .color(palette.text),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            picked = Some((*aid, *cid));
                        }
                        ui.add_space(3.0);
                    }
                });
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        },
    );

    if let Some((aid, cid)) = picked {
        app.apply_incoming_share_to_chat(aid, cid);
    } else if !open || cancel {
        app.clear_pending_incoming_share();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LightboxSwipeOutcome, compute_modal_inner_size, lightbox_apply_swipe_damping,
        lightbox_decide_swipe, lightbox_zoom_centered, lightbox_zoom_toward_point,
    };

    #[test]
    fn responsive_modal_size_never_exceeds_narrow_screen_or_panics() {
        // 360x640 phone at 150% display scale => 240x426 logical dp with safe insets
        let sz = compute_modal_inner_size(240.0, 426.0, 24.0, 16.0, 520.0, 480.0, 16.0, 16.0, true);
        let outer_w = sz.x + 32.0 + 2.0;
        let outer_h = sz.y + 32.0 + 2.0 + 34.0;
        assert!(outer_w <= 240.0, "outer_w {outer_w} exceeded 240");
        assert!(outer_h <= 426.0 - 40.0, "outer_h {outer_h} exceeded usable height");

        // Small max_w/max_h must never panic even when avail > max
        let tiny = compute_modal_inner_size(1280.0, 800.0, 0.0, 0.0, 180.0, 140.0, 16.0, 16.0, true);
        assert_eq!(tiny, egui::vec2(180.0, 140.0));
    }

    #[test]
    fn lightbox_zoom_anchors_and_resets_cleanly() {
        // Zooming toward an anchor point keeps that anchor stationary in stage coordinates
        let pan = lightbox_zoom_toward_point(1.0, 2.0, [0.0, 0.0], egui::vec2(40.0, -20.0));
        assert_eq!(pan, [-40.0, 20.0]);
        // Small pinch delta above 1.001 keeps pan smooth without snapping to zero
        let slight = lightbox_zoom_toward_point(1.0, 1.005, [0.0, 0.0], egui::vec2(40.0, -20.0));
        assert!((slight[0] + 0.2).abs() < 0.01);
        // Zooming back to <= 1.001 resets pan to origin
        assert_eq!(
            lightbox_zoom_toward_point(2.0, 1.0, pan, egui::vec2(40.0, -20.0)),
            [0.0, 0.0]
        );
        // Centered zoom scales existing pan proportionally
        assert_eq!(lightbox_zoom_centered(2.0, 3.0, [-40.0, 20.0]), [-60.0, 30.0]);
        assert_eq!(lightbox_zoom_centered(2.0, 1.0, [-40.0, 20.0]), [0.0, 0.0]);
    }

    #[test]
    fn lightbox_swipe_damping_and_decisions() {
        assert!((lightbox_apply_swipe_damping(100.0, true, false) - 30.0).abs() < 0.01);
        assert!((lightbox_apply_swipe_damping(-100.0, true, false) + 100.0).abs() < 0.01);
        assert!((lightbox_apply_swipe_damping(-100.0, false, true) + 30.0).abs() < 0.01);

        assert_eq!(
            lightbox_decide_swipe([-60.0, 0.0], 1, -50.0, 0, 3, true),
            LightboxSwipeOutcome::Next
        );
        assert_eq!(
            lightbox_decide_swipe([60.0, 0.0], 1, 50.0, 1, 3, true),
            LightboxSwipeOutcome::Prev
        );
        assert_eq!(
            lightbox_decide_swipe([60.0, 0.0], 1, 50.0, 0, 3, true),
            LightboxSwipeOutcome::None
        );
        assert_eq!(
            lightbox_decide_swipe([-10.0, 0.0], 1, -400.0, 1, 3, true),
            LightboxSwipeOutcome::Next
        );
        assert_eq!(
            lightbox_decide_swipe([0.0, 80.0], 2, 0.0, 1, 3, true),
            LightboxSwipeOutcome::Close
        );
        assert_eq!(
            lightbox_decide_swipe([0.0, 80.0], 2, 0.0, 1, 3, false),
            LightboxSwipeOutcome::None
        );
    }
}
