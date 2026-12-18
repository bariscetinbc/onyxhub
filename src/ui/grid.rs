use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2};

use crate::app::ObsidianApp;
use crate::model::MainView;
use crate::theme::{Palette, toggle_switch};

/// ZapZap's `BrowserGridView` reimagined in Obsidian Dark:
/// responsive cards for every isolated account with unread badges, mute/enable toggles, and quick-switch.
pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    let margin = if is_mobile {
        Margin::symmetric(14, 12)
    } else {
        Margin::symmetric(28, 22)
    };
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.window).inner_margin(margin))
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            // Header
            if is_mobile {
                ui.label(
                    RichText::new("Accounts Overview")
                        .size(21.0)
                        .strong()
                        .color(palette.text),
                );
                ui.label(
                    RichText::new("Switch, mute, enable, or manage your isolated messaging sessions at a glance.")
                        .size(12.5)
                        .color(palette.secondary),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Back to Chats")
                                    .size(12.5)
                                    .color(palette.text),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        app.set_view(MainView::Chats);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Add Account")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        app.open_new_account_modal();
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Add Teams")
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(0x62, 0x64, 0xa7))
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        app.open_new_teams_account_modal();
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(
                            RichText::new("Accounts Overview")
                                .size(22.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("Switch, mute, enable, or manage your isolated messaging sessions at a glance.")
                                .size(13.0)
                                .color(palette.secondary),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Back to Chats")
                                        .size(13.0)
                                        .color(palette.text),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            app.set_view(MainView::Chats);
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Add Teams")
                                        .size(13.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0x62, 0x64, 0xa7))
                                .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            app.open_new_teams_account_modal();
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Add Account")
                                        .size(13.0)
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            app.open_new_account_modal();
                        }
                    });
                });
            }

            ui.add_space(18.0);

            let mut switch_to: Option<u64> = None;
            let mut edit_id: Option<u64> = None;
            let mut delete_id: Option<u64> = None;
            let mut link_id: Option<u64> = None;
            let mut teams_open_id: Option<u64> = None;
            let mut logout_id: Option<u64> = None;
            let mut changed = false;

            let active_id = app.active_account_id;
            let statuses = app.link_statuses.clone();
            let teams_statuses: std::collections::HashMap<u64, crate::teams::TeamsStatus> = app
                .accounts
                .iter()
                .filter(|a| a.provider.is_web_app())
                .map(|a| (a.id, app.teams_status(a.id)))
                .collect();

            if app.accounts.is_empty() {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(28))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("No accounts yet")
                                    .size(16.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Click + Add Account to create a new isolated WhatsApp profile.",
                                )
                                .size(13.0)
                                .color(palette.secondary),
                            );
                        });
                    });
                return;
            }

            ScrollArea::vertical()
                .id_salt("accounts-grid-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = ui.available_width();
                    let cols = if avail_w >= 860.0 {
                        3
                    } else if avail_w >= 540.0 {
                        2
                    } else {
                        1
                    };
                    let gap = 16.0;
                    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);

                    egui::Grid::new("accounts-overview-grid")
                        .num_columns(cols)
                        .spacing(vec2(gap, gap))
                        .show(ui, |ui| {
                            for (idx, acc) in app.accounts.iter_mut().enumerate() {
                                let is_active = acc.id == active_id;
                                let unread = acc.unread_total();
                                let border = if is_active {
                                    Stroke::new(1.5, palette.accent)
                                } else {
                                    Stroke::new(1.0, palette.outline_strong)
                                };

                                Frame::new()
                                    .fill(palette.panel)
                                    .stroke(border)
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::same(16))
                                    .show(ui, |ui| {
                                        let inner_w = (card_w - 35.0).max(120.0);
                                        ui.set_width(inner_w);
                                        ui.set_max_width(inner_w);
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                        ui.spacing_mut().item_spacing.y = 10.0;

                                        // Card Top Row: Avatar/Badge + Name + Status Pill
                                        ui.horizontal(|ui| {
                                            let (av_r, _) = ui
                                                .allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                            crate::theme::paint_provider_badge(
                                                ui.painter(),
                                                av_r.center(),
                                                19.0,
                                                acc.provider,
                                                acc.color(),
                                                acc.enabled,
                                            );

                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                ui.label(
                                                    RichText::new(&acc.name)
                                                        .size(16.0)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                let sub_line = if acc.provider.is_web_app() {
                                                    let st = teams_statuses
                                                        .get(&acc.id)
                                                        .map(|s| s.label())
                                                        .unwrap_or("Not signed in");
                                                    format!("{} · {st}", acc.provider.label())
                                                } else {
                                                    format!("WhatsApp · {}", acc.phone)
                                                };
                                                ui.label(
                                                    RichText::new(sub_line)
                                                        .size(12.0)
                                                        .color(palette.secondary),
                                                );
                                            });

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::TOP),
                                                |ui| {
                                                    if unread > 0 && acc.enabled {
                                                        Frame::new()
                                                            .fill(palette.accent)
                                                            .corner_radius(CornerRadius::same(10))
                                                            .inner_margin(Margin::symmetric(8, 3))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(format!("{unread} unread"))
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(palette.on_accent),
                                                                );
                                                            });
                                                    } else if !acc.enabled {
                                                        Frame::new()
                                                            .fill(palette.surface)
                                                            .corner_radius(CornerRadius::same(10))
                                                            .inner_margin(Margin::symmetric(8, 3))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new("Disabled")
                                                                        .size(11.0)
                                                                        .color(palette.dim),
                                                                );
                                                            });
                                                    } else if is_active {
                                                        Frame::new()
                                                            .fill(palette.accent_dim)
                                                            .corner_radius(CornerRadius::same(10))
                                                            .inner_margin(Margin::symmetric(8, 3))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new("Active")
                                                                        .size(11.0)
                                                                        .color(palette.accent),
                                                                );
                                                            });
                                                    }
                                                },
                                            );
                                        });

                                        // Stats strip
                                        Frame::new()
                                            .fill(palette.surface)
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("{} conversations", acc.chats.len()))
                                                            .size(12.0)
                                                            .color(palette.secondary),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            let (st, st_col) = if !acc.enabled {
                                                                ("Disabled", palette.dim)
                                                            } else if acc.provider.is_web_app() {
                                                                match teams_statuses.get(&acc.id) {
                                                                    Some(crate::teams::TeamsStatus::Running) => ("Running", palette.accent),
                                                                    Some(crate::teams::TeamsStatus::Error(_)) => ("Error", palette.danger),
                                                                    _ if acc.muted => ("Muted", palette.dim),
                                                                    _ => ("Ready", palette.secondary),
                                                                }
                                                            } else {
                                                                match statuses.get(&acc.id) {
                                                                    Some(crate::live::LiveLinkStatus::Connected { .. }) if acc.muted => ("Muted", palette.dim),
                                                                    Some(crate::live::LiveLinkStatus::Connected { .. }) => ("Connected", palette.accent),
                                                                    Some(crate::live::LiveLinkStatus::Connecting | crate::live::LiveLinkStatus::Paired { .. }) => ("Connecting", palette.warning),
                                                                    Some(crate::live::LiveLinkStatus::Error(_)) => ("Error", palette.danger),
                                                                    Some(crate::live::LiveLinkStatus::LoggedOut) => ("Logged Out", palette.dim),
                                                                    Some(crate::live::LiveLinkStatus::Disconnected(_)) => ("Reconnecting", palette.warning),
                                                                    _ => ("Offline", palette.dim),
                                                                }
                                                            };
                                                            ui.label(
                                                                RichText::new(st)
                                                                    .size(11.5)
                                                                    .color(st_col),
                                                            );
                                                        },
                                                    );
                                                });
                                            });

                                        // Controls row: Enabled + Muted switches
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Enabled").size(12.5).color(palette.secondary));
                                            if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                                changed = true;
                                            }
                                            ui.add_space(12.0);
                                            ui.label(RichText::new("Muted").size(12.5).color(palette.secondary));
                                            if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                                changed = true;
                                            }
                                        });

                                        // Footer actions (wrap cleanly so Delete is always visible)
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                            let open_btn = ui.add_enabled(
                                                acc.enabled,
                                                egui::Button::new(
                                                    RichText::new("Open")
                                                        .size(12.5)
                                                        .strong()
                                                        .color(if acc.enabled {
                                                            palette.on_accent
                                                        } else {
                                                            palette.dim
                                                        }),
                                                )
                                                .fill(if acc.enabled {
                                                    palette.accent
                                                } else {
                                                    palette.surface
                                                })
                                                .corner_radius(CornerRadius::same(8)),
                                            );
                                            if open_btn.clicked() {
                                                switch_to = Some(acc.id);
                                            }

                                            if acc.provider.is_web_app() {
                                                let t_status = teams_statuses
                                                    .get(&acc.id)
                                                    .cloned()
                                                    .unwrap_or(crate::teams::TeamsStatus::NotSignedIn);
                                                let signed_in = t_status.is_signed_in();
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(if signed_in {
                                                                format!("Open {}", acc.provider.short_label())
                                                            } else {
                                                                "Sign In".to_owned()
                                                            })
                                                            .size(12.5)
                                                            .color(Color32::WHITE),
                                                        )
                                                        .fill(acc.color())
                                                        .corner_radius(CornerRadius::same(8)),
                                                    )
                                                    .clicked()
                                                {
                                                    teams_open_id = Some(acc.id);
                                                }
                                                if signed_in {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("Log Out")
                                                                    .size(12.5)
                                                                    .color(palette.warning),
                                                            )
                                                            .fill(palette.surface)
                                                            .stroke(Stroke::new(1.0, palette.warning))
                                                            .corner_radius(CornerRadius::same(8)),
                                                        )
                                                        .clicked()
                                                    {
                                                        logout_id = Some(acc.id);
                                                    }
                                                }
                                            } else {
                                                let is_live = statuses
                                                    .get(&acc.id)
                                                    .map(|s| s.is_connected())
                                                    .unwrap_or(false);
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(if is_live {
                                                                "Live"
                                                            } else {
                                                                "Link QR"
                                                            })
                                                            .size(12.5)
                                                            .color(if is_live {
                                                                palette.accent
                                                            } else {
                                                                palette.text
                                                            }),
                                                        )
                                                        .fill(if is_live {
                                                            palette.accent_dim
                                                        } else {
                                                            palette.surface
                                                        })
                                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                                        .corner_radius(CornerRadius::same(8)),
                                                    )
                                                    .clicked()
                                                {
                                                    link_id = Some(acc.id);
                                                }
                                                if is_live || !acc.chats.is_empty() {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("Log Out")
                                                                    .size(12.5)
                                                                    .color(palette.warning),
                                                            )
                                                            .fill(palette.surface)
                                                            .stroke(Stroke::new(1.0, palette.warning))
                                                            .corner_radius(CornerRadius::same(8)),
                                                        )
                                                        .on_hover_text("Log out and clear all local chats")
                                                        .clicked()
                                                    {
                                                        logout_id = Some(acc.id);
                                                    }
                                                }
                                            }

                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Edit")
                                                            .size(12.5)
                                                            .color(palette.text),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, palette.outline_strong))
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .clicked()
                                            {
                                                edit_id = Some(acc.id);
                                            }

                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Delete")
                                                            .size(12.5)
                                                            .color(palette.danger),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, palette.danger))
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .on_hover_text("Delete this account and its local session")
                                                .clicked()
                                            {
                                                delete_id = Some(acc.id);
                                            }
                                        });
                                    });

                                if (idx + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                });

            if changed {
                app.dirty = true;
            }
            if let Some(id) = switch_to {
                app.select_account(id);
            }
            if let Some(id) = edit_id {
                app.open_edit_account_modal(id);
            }
            if let Some(id) = link_id {
                let st = app.link_status(id);
                if matches!(
                    st,
                    crate::live::LiveLinkStatus::Offline
                        | crate::live::LiveLinkStatus::LoggedOut
                        | crate::live::LiveLinkStatus::Error(_)
                ) {
                    app.start_live_connect(id, true);
                } else {
                    app.link_modal_account_id = Some(id);
                }
            }
            if let Some(id) = teams_open_id {
                app.select_account(id);
                app.launch_teams(id, None);
            }
            if let Some(id) = logout_id {
                app.logout_account(id);
            }
            if let Some(id) = delete_id {
                app.delete_account(id);
            }
        });
}
