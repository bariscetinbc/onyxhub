//! ZapFast-style native WhatsApp login card (QR code + 8-character phone number pairing).

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Mesh, RichText, Sense, Shape, Stroke,
    TextEdit, Ui, Vec2, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::live::LiveLinkStatus;
use crate::theme::{Palette, lerp_color, paint_zap_account_badge};

/// Renders ZapFast's centered native WhatsApp login card inside the main workspace pane.
pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let active_id = app.active_account_id;
    let (acc_name, acc_color, acc_enabled) = app
        .active_account()
        .map(|a| (a.name.clone(), a.color(), a.enabled))
        .unwrap_or_else(|| ("Personal".to_owned(), palette.accent, true));
    let status = app.link_status(active_id);
    let sync_pct = app.sync_progress.get(&active_id).copied();
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;

    let mut trigger_connect = false;
    let mut trigger_sync_now = false;
    let mut trigger_pair_phone: Option<String> = None;
    let mut copied_code: Option<String> = None;
    let mut copy_and_open_wa_code: Option<String> = None;

    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let top_col = lerp_color(palette.window, palette.accent, 0.10);
            paint_vertical_gradient(ui, rect, top_col, palette.window);

            let card_width = if is_mobile {
                (rect.width() - 20.0).min(440.0).max(180.0)
            } else {
                (rect.width() - 32.0).min(470.0).max(220.0)
            };
            let pad_x: i8 = if is_mobile { 16 } else { 24 };
            let pad_y: i8 = if is_mobile { 14 } else { 18 };
            let height_id = ui.scope_id().with(("zapfast-login-height", active_id));
            let known_height = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(height_id))
                .unwrap_or(340.0);
            let outer_margin = if is_mobile { 6.0 } else { 12.0 };
            let top_pad = ((rect.height() - known_height) * 0.5).clamp(outer_margin, 240.0);

            egui::ScrollArea::vertical()
                .id_salt(("onyxhub-login-scroll", active_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(top_pad);
                    ui.vertical_centered(|ui| {
                        let shown = Frame::new()
                            .fill(palette.panel)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(18))
                            .inner_margin(Margin::symmetric(pad_x, pad_y))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 14],
                                blur: 42,
                                spread: 0,
                                color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                            })
                            .show(ui, |ui| {
                                ui.set_width((card_width - (pad_x as f32) * 2.0 - 2.0).max(140.0));
                                ui.vertical_centered(|ui| {
                                    ui.spacing_mut().item_spacing.y =
                                        if is_mobile { 5.0 } else { 6.0 };

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        let (logo, _) = ui.allocate_exact_size(
                                            Vec2::splat(36.0),
                                            Sense::hover(),
                                        );
                                        paint_zap_account_badge(
                                            ui.painter(),
                                            logo.center(),
                                            16.0,
                                            acc_color,
                                            acc_enabled,
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(format!("OnyxHub · {acc_name}"))
                                                    .size(if is_mobile { 17.0 } else { 18.0 })
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            ui.label(
                                                RichText::new("Native WhatsApp client")
                                                    .size(11.5)
                                                    .color(palette.secondary),
                                            );
                                        });
                                    });
                                    ui.separator();

                                    match &status {
                                        LiveLinkStatus::Connecting => {
                                            busy_row(ui, palette, "Connecting to WhatsApp…");
                                        }
                                        LiveLinkStatus::RequestingPairCode { phone } => {
                                            busy_row(
                                                ui,
                                                palette,
                                                &format!("Requesting a code for +{phone}…"),
                                            );
                                        }
                                        LiveLinkStatus::Paired { .. } => {
                                            busy_row(
                                                ui,
                                                palette,
                                                "Linked! Finishing login & syncing chats…",
                                            );
                                        }
                                        LiveLinkStatus::Connected { .. } => {
                                            if let Some(pct) = sync_pct {
                                                busy_row(
                                                    ui,
                                                    palette,
                                                    &format!("Linked! Syncing your chats… {pct}%"),
                                                );
                                            } else {
                                                busy_row(
                                                    ui,
                                                    palette,
                                                    "Linked! Syncing your chats…",
                                                );
                                            }
                                            ui.add_space(4.0);
                                            if ui.button("Sync chats now").clicked() {
                                                trigger_sync_now = true;
                                            }
                                        }
                                        LiveLinkStatus::Disconnected(reason) => {
                                            busy_row(ui, palette, "Reconnecting to WhatsApp…");
                                            ui.label(
                                                RichText::new(reason).size(11.5).color(palette.dim),
                                            );
                                            if ui.button("Reconnect now").clicked() {
                                                trigger_connect = true;
                                            }
                                        }
                                        LiveLinkStatus::Error(err) => {
                                            ui.label(
                                                RichText::new(err).size(12.5).color(palette.danger),
                                            );
                                            ui.add_space(4.0);
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Try again")
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    )
                                                    .min_size(vec2(150.0, 34.0))
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(10)),
                                                )
                                                .clicked()
                                            {
                                                trigger_connect = true;
                                            }
                                        }
                                        LiveLinkStatus::QrCode(qr_payload) => {
                                            if !app.pair_use_phone_mode
                                                && !cfg!(target_os = "android")
                                            {
                                                ui.label(
                                                    RichText::new("Link this computer")
                                                        .size(14.5)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                let qr_px = (rect.height() - 325.0)
                                                    .clamp(132.0, 204.0)
                                                    .min(
                                                        (card_width - (pad_x as f32) * 2.0 - 24.0)
                                                            .max(120.0),
                                                    );
                                                crate::ui::modals::render_qr_card_sized(
                                                    ui, qr_payload, qr_px,
                                                );
                                                numbered_steps(
                                                    ui,
                                                    palette,
                                                    &[
                                                        "Open WhatsApp on your phone",
                                                        "Go to Settings (or Menu) > Linked devices",
                                                        "Tap Link a device and scan this QR code",
                                                    ],
                                                );
                                                if ui
                                                    .button(
                                                        RichText::new(
                                                            "Link with phone number instead",
                                                        )
                                                        .size(12.2)
                                                        .color(palette.accent),
                                                    )
                                                    .clicked()
                                                {
                                                    app.pair_use_phone_mode = true;
                                                }
                                            } else {
                                                phone_pair_input_view(
                                                    app,
                                                    ui,
                                                    palette,
                                                    true,
                                                    &mut trigger_pair_phone,
                                                    &mut trigger_connect,
                                                );
                                            }
                                        }
                                        LiveLinkStatus::PairCode { code, phone } => {
                                            ui.label(
                                                RichText::new("Enter this code on your phone")
                                                    .size(14.5)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            if !phone.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("for +{phone}"))
                                                        .size(12.0)
                                                        .color(palette.secondary),
                                                );
                                            }
                                            let formatted = if code.is_ascii()
                                                && code.len() == 8
                                                && !code.contains('-')
                                            {
                                                format!("{}-{}", &code[..4], &code[4..])
                                            } else {
                                                code.clone()
                                            };
                                            let code_frame = Frame::new()
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.5, palette.accent))
                                                .corner_radius(CornerRadius::same(12))
                                                .inner_margin(Margin::symmetric(20, 8))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(&formatted)
                                                            .size(if is_mobile {
                                                                26.0
                                                            } else {
                                                                28.0
                                                            })
                                                            .monospace()
                                                            .strong()
                                                            .color(palette.text),
                                                    );
                                                });
                                            if ui
                                                .interact(
                                                    code_frame.response.rect,
                                                    ui.scope_id().with("pair-code-tap"),
                                                    Sense::click(),
                                                )
                                                .clicked()
                                            {
                                                ui.ctx().copy_text(code.clone());
                                                crate::android_bridge::copy_to_clipboard(code);
                                                copied_code = Some(formatted.clone());
                                            }
                                            numbered_steps(
                                                ui,
                                                palette,
                                                &[
                                                    "Open WhatsApp > Settings > Linked devices",
                                                    "Tap Link a device > Link with phone number",
                                                    "Enter the 8-character code above",
                                                ],
                                            );
                                            ui.horizontal_wrapped(|ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Copy code")
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                        )
                                                        .min_size(vec2(104.0, 36.0))
                                                        .fill(palette.accent)
                                                        .corner_radius(CornerRadius::same(9)),
                                                    )
                                                    .clicked()
                                                {
                                                    ui.ctx().copy_text(code.clone());
                                                    crate::android_bridge::copy_to_clipboard(code);
                                                    copied_code = Some(formatted.clone());
                                                }
                                                if is_mobile {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(
                                                                    "Copy & Open WhatsApp",
                                                                )
                                                                .size(12.5)
                                                                .color(palette.text),
                                                            )
                                                            .min_size(vec2(162.0, 36.0))
                                                            .fill(palette.surface)
                                                            .stroke(Stroke::new(
                                                                1.0,
                                                                palette.accent,
                                                            ))
                                                            .corner_radius(CornerRadius::same(9)),
                                                        )
                                                        .clicked()
                                                    {
                                                        ui.ctx().copy_text(code.clone());
                                                        copied_code = Some(formatted.clone());
                                                        copy_and_open_wa_code = Some(code.clone());
                                                    }
                                                }
                                            });
                                            if !cfg!(target_os = "android")
                                                && ui
                                                    .button(
                                                        RichText::new("Link with QR code instead")
                                                            .size(12.0)
                                                            .color(palette.secondary),
                                                    )
                                                    .clicked()
                                            {
                                                app.pair_use_phone_mode = false;
                                                trigger_connect = true;
                                            }
                                        }
                                        LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut => {
                                            if matches!(status, LiveLinkStatus::LoggedOut) {
                                                ui.label(
                                                    RichText::new(
                                                        "Logged out — all local chats and session data were cleared.",
                                                    )
                                                    .size(12.0)
                                                    .color(palette.warning),
                                                );
                                            }
                                            if is_mobile || app.pair_use_phone_mode {
                                                phone_pair_input_view(
                                                    app,
                                                    ui,
                                                    palette,
                                                    false,
                                                    &mut trigger_pair_phone,
                                                    &mut trigger_connect,
                                                );
                                            } else {
                                                numbered_steps(
                                                    ui,
                                                    palette,
                                                    &[
                                                        "Open WhatsApp > Settings > Linked devices",
                                                        "Tap Link a device",
                                                        "Scan the QR code or use your phone number",
                                                    ],
                                                );
                                                ui.add_space(6.0);
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Link this computer")
                                                                .size(13.5)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                        )
                                                        .min_size(vec2(
                                                            ui.available_width().min(210.0),
                                                            36.0,
                                                        ))
                                                        .fill(palette.accent)
                                                        .corner_radius(CornerRadius::same(10)),
                                                    )
                                                    .clicked()
                                                {
                                                    trigger_connect = true;
                                                }
                                                if ui
                                                    .button(
                                                        RichText::new(
                                                            "Link with phone number instead",
                                                        )
                                                        .size(12.2)
                                                        .color(palette.accent),
                                                    )
                                                    .clicked()
                                                {
                                                    app.pair_use_phone_mode = true;
                                                }
                                            }
                                        }
                                    }

                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(
                                            "Unofficial native client — may violate WhatsApp's terms of service.",
                                        )
                                        .size(10.5)
                                        .color(palette.dim),
                                    );
                                });
                            });

                        let h = shown.response.rect.height();
                        if (h - known_height).abs() > 2.0 {
                            ui.ctx().data_mut(|d| d.insert_temp(height_id, h.round()));
                            ui.ctx().request_repaint();
                        }
                    });
                    ui.add_space(outer_margin);
                });
        });

    if let Some(code_str) = copied_code {
        app.push_toast(
            "Pairing Code Copied",
            format!("{code_str} copied — paste in WhatsApp > Linked devices."),
            "WhatsApp",
        );
    }
    if let Some(code_to_open) = copy_and_open_wa_code {
        crate::android_bridge::sync_soft_keyboard(false);
        app.copy_and_open_whatsapp(&code_to_open);
    }
    if trigger_connect {
        app.start_live_connect(active_id, false);
    }
    if trigger_sync_now {
        if let Some(live) = &app.live {
            live.send(crate::live::LiveCommand::SyncContactsAndGroups {
                account_id: active_id,
            });
        }
    }
    if let Some(phone) = trigger_pair_phone {
        app.request_pair_code(active_id, phone);
    }
}

fn phone_pair_input_view(
    app: &mut ObsidianApp,
    ui: &mut Ui,
    palette: &Palette,
    connected_for_qr: bool,
    trigger_pair_phone: &mut Option<String>,
    trigger_connect: &mut bool,
) {
    ui.label(
        RichText::new("Link with a phone number")
            .size(14.5)
            .strong()
            .color(palette.text),
    );
    ui.label(
        RichText::new(
            "Enter your WhatsApp number with country code (no leading 0) to get an 8-character pairing code.",
        )
        .size(12.0)
        .color(palette.secondary),
    );
    ui.add_space(2.0);
    let mut submit = false;
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("+")
                        .size(16.0)
                        .strong()
                        .color(palette.secondary),
                );
                let resp = ui.add(
                    TextEdit::singleline(&mut app.pair_phone_input)
                        .hint_text("15551234567")
                        .font(egui::FontId::proportional(15.5))
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            });
        });
    let digits_ready = app
        .pair_phone_input
        .chars()
        .filter(|c| c.is_ascii_digit())
        .count()
        >= 7;
    if submit && digits_ready {
        *trigger_pair_phone = Some(app.pair_phone_input.clone());
    }
    ui.add_space(4.0);
    if ui
        .add_enabled(
            digits_ready,
            egui::Button::new(
                    RichText::new("Get 8-character code")
                        .size(13.5)
                        .strong()
                        .color(palette.on_accent),
                )
                .min_size(vec2(ui.available_width().min(210.0), 36.0))
            .fill(palette.accent)
            .corner_radius(CornerRadius::same(10)),
        )
        .clicked()
    {
        *trigger_pair_phone = Some(app.pair_phone_input.clone());
    }
    if !cfg!(target_os = "android")
        && ui
            .button(
                RichText::new("Link with QR code instead")
                    .size(12.0)
                    .color(palette.secondary),
            )
            .clicked()
    {
        app.pair_use_phone_mode = false;
        if !connected_for_qr {
            *trigger_connect = true;
        }
    }
}

fn numbered_steps(ui: &mut Ui, palette: &Palette, steps: &[&str]) {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (idx, step) in steps.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{}.", idx + 1))
                                .size(12.0)
                                .strong()
                                .color(palette.accent),
                        );
                        ui.label(RichText::new(*step).size(12.0).color(palette.secondary));
                    });
                }
            });
        });
}

fn busy_row(ui: &mut Ui, palette: &Palette, label: &str) {
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spinner();
        ui.add(
            egui::Label::new(RichText::new(label).size(14.0).strong().color(palette.text)).wrap(),
        );
    });
    ui.add_space(4.0);
}

fn paint_vertical_gradient(ui: &Ui, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(rect.left(), rect.top()), top);
    mesh.colored_vertex(pos2(rect.right(), rect.top()), top);
    mesh.colored_vertex(pos2(rect.right(), rect.bottom()), bottom);
    mesh.colored_vertex(pos2(rect.left(), rect.bottom()), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    ui.painter().add(Shape::mesh(mesh));
}
