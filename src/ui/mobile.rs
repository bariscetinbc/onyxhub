use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::live::LiveLinkStatus;
use crate::model::{AccountProvider, ChatFilter, DeliveryStatus, MobileTab};
use crate::theme::{
    Icon, Palette, icon_button, lerp_color, paint_avatar, paint_icon, paint_provider_badge,
    paint_zap_account_badge, pill_chip, toggle_switch,
};

/// Thumb-friendly 4-tab bottom navigation bar for Android & compact mobile viewports.
pub fn show_bottom_nav(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let total_unread: usize = app
        .accounts
        .iter()
        .filter(|a| a.enabled)
        .map(|a| {
            if a.provider.is_web_app() {
                app.teams.unread_count(a.id)
            } else {
                a.unread_total()
            }
        })
        .sum();
    let enabled_networks = app.accounts.iter().filter(|a| a.enabled).count();

    egui::Panel::bottom("mobile-bottom-nav")
        .resizable(false)
        .exact_size(68.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.rail).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().line_segment(
                [r.left_top(), r.right_top()],
                Stroke::new(1.0, palette.outline),
            );

            let tabs = [
                (MobileTab::Inbox, Icon::Chats, "Inbox", total_unread),
                (MobileTab::Starred, Icon::Star, "Starred", 0),
                (
                    MobileTab::Networks,
                    Icon::Grid,
                    "Networks",
                    enabled_networks,
                ),
                (MobileTab::Settings, Icon::Settings, "Settings", 0),
            ];

            let col_w = (r.width() / 4.0).max(56.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (tab, icon, label, badge) in tabs {
                    let selected = app.mobile_tab == tab;
                    let (btn_r, resp) = ui.allocate_exact_size(vec2(col_w, 66.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let pill_c = pos2(btn_r.center().x, btn_r.top() + 23.0);
                    if selected {
                        let pill_r = egui::Rect::from_center_size(pill_c, vec2(58.0, 30.0));
                        ui.painter().rect_filled(
                            pill_r,
                            CornerRadius::same(15),
                            palette.accent_dim,
                        );
                    }
                    let icon_fg = if selected {
                        palette.accent
                    } else if resp.hovered() {
                        palette.text
                    } else {
                        palette.secondary
                    };
                    let label_fg = if selected || resp.hovered() {
                        palette.text
                    } else {
                        palette.secondary
                    };
                    let ic_r = egui::Rect::from_center_size(pill_c, vec2(22.0, 22.0));
                    paint_icon(ui.painter(), ic_r, icon, icon_fg);

                    if badge > 0 && matches!(tab, MobileTab::Inbox) {
                        let btxt = if badge > 99 {
                            "99+".to_owned()
                        } else {
                            badge.to_string()
                        };
                        let bc = pos2(ic_r.right() + 7.0, ic_r.top() + 1.0);
                        let bw = (btxt.len() as f32 * 6.5 + 7.0).max(17.0);
                        let br = egui::Rect::from_center_size(bc, vec2(bw, 15.0));
                        ui.painter()
                            .rect_filled(br, CornerRadius::same(8), palette.accent);
                        ui.painter().text(
                            br.center(),
                            Align2::CENTER_CENTER,
                            btxt,
                            FontId::proportional(9.8),
                            palette.on_accent,
                        );
                    }

                    ui.painter().text(
                        pos2(btn_r.center().x, btn_r.top() + 51.0),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(if selected { 11.8 } else { 11.5 }),
                        label_fg,
                    );

                    if resp.clicked() {
                        if tab == MobileTab::Inbox {
                            if app.mobile_tab == MobileTab::Inbox
                                && !app.mobile_show_conversation
                                && app.settings.unified_chat
                            {
                                app.mobile_inbox_account = None;
                            }
                            app.mobile_show_conversation = false;
                            app.contact_info_open = false;
                        } else if tab == MobileTab::Settings {
                            app.mobile_settings_in_detail = false;
                        }
                        app.mobile_msg_sheet = None;
                        app.mobile_chat_sheet = None;
                        app.mobile_tab = tab;
                    }
                }
            });
        });
}

fn is_mobile_modal_blocking(app: &ObsidianApp) -> bool {
    app.locked
        || app.phone_dialog.open
        || app.account_form.open
        || app.link_modal_account_id.is_some()
        || app.quick_switcher_open
        || app.scheduled_modal_open
        || app.status_modal_open
        || app.new_group_modal_open
        || app.downloads_open
        || app.starred_view_open
        || app.unified_inbox_open
        || app.shortcuts_open
        || app.pending_encrypted_backup_path.is_some()
        || app.pending_incoming_share.is_some()
        || app.mobile_chat_sheet.is_some()
}

/// Beeper-inspired local multi-account unified Inbox for mobile devices (zero Matrix server).
pub fn show_inbox(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let unified = app.settings.unified_chat;
    if !unified {
        if app.mobile_inbox_account.is_none()
            || app
                .mobile_inbox_account
                .is_some_and(|sel_id| !app.accounts.iter().any(|a| a.id == sel_id && a.enabled))
        {
            app.mobile_inbox_account = app
                .accounts
                .iter()
                .find(|a| a.id == app.active_account_id && a.enabled)
                .or_else(|| app.accounts.iter().find(|a| a.enabled))
                .map(|a| a.id);
        }
    } else if let Some(sel_id) = app.mobile_inbox_account {
        if !app.accounts.iter().any(|a| a.id == sel_id && a.enabled) {
            app.mobile_inbox_account = None;
        }
    }

    let selected_acc = app
        .mobile_inbox_account
        .and_then(|id| app.accounts.iter().find(|a| a.id == id && a.enabled))
        .map(|a| (a.id, a.name.clone(), a.provider, a.chats.is_empty()));

    let header_title = selected_acc
        .as_ref()
        .map(|(_, name, _, _)| name.as_str())
        .unwrap_or(if unified { "Unified" } else { "Inbox" });

    // 1. Top Header + Swipeable Network / Account Filter Strip
    egui::Panel::top("mobile-inbox-header")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(14, 10)),
        )
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            let search_bar_open = app.mobile_search_open || !app.chat_search.is_empty();
            if search_bar_open {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::ArrowLeft,
                                38.0,
                                false,
                                "Close search",
                            )
                            .clicked()
                            {
                                app.mobile_search_open = false;
                                app.chat_search.clear();
                            }
                            let clear_w = if app.chat_search.is_empty() {
                                4.0
                            } else {
                                42.0
                            };
                            ui.add(
                                TextEdit::singleline(&mut app.chat_search)
                                    .frame(Frame::NONE)
                                    .font(FontId::proportional(15.5))
                                    .hint_text(
                                        RichText::new("Search chats & messages…")
                                            .size(15.0)
                                            .color(palette.dim),
                                    )
                                    .desired_width((ui.available_width() - clear_w).max(80.0)),
                            );
                            if !app.chat_search.is_empty()
                                && icon_button(
                                    ui,
                                    palette,
                                    Icon::Close,
                                    36.0,
                                    false,
                                    "Clear search",
                                )
                                .clicked()
                            {
                                app.chat_search.clear();
                            }
                        });
                    });
            } else {
                ui.horizontal(|ui| {
                    let (gem_r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    paint_zap_account_badge(
                        ui.painter(),
                        gem_r.center(),
                        12.0,
                        palette.accent,
                        true,
                    );
                    ui.add_space(4.0);
                    let title_max_w = (ui.available_width() - 185.0).max(70.0);
                    ui.scope(|ui| {
                        ui.set_max_width(title_max_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(header_title)
                                    .size(20.0)
                                    .strong()
                                    .color(palette.text),
                            )
                            .truncate(),
                        );
                    });

                    // Compact live connection pill
                    if let Some((status_id, _, _, _)) = selected_acc.as_ref() {
                        let status_id = *status_id;
                        let link_status = app.link_status(status_id);
                        let sync_pct = app.sync_progress.get(&status_id).copied();
                        let (dot_col, status_txt) = match (&link_status, sync_pct) {
                            (LiveLinkStatus::Connected { .. }, Some(pct)) => {
                                (palette.accent, format!("Sync {pct}%"))
                            }
                            (LiveLinkStatus::Connected { .. }, None) => {
                                (palette.accent, "Live".to_owned())
                            }
                            (LiveLinkStatus::Connecting, _)
                            | (LiveLinkStatus::Paired { .. }, _)
                            | (LiveLinkStatus::RequestingPairCode { .. }, _) => {
                                (palette.warning, "Linking".to_owned())
                            }
                            (LiveLinkStatus::Disconnected(_), _) => {
                                (palette.warning, "Reconnecting".to_owned())
                            }
                            _ => (palette.secondary, "Local".to_owned()),
                        };
                        if selected_acc
                            .as_ref()
                            .is_none_or(|(_, _, p, _)| !p.is_web_app())
                        {
                            ui.add_space(4.0);
                            let pill_resp = Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(11))
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let (dr, _) =
                                            ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 3.0, dot_col);
                                        ui.label(
                                            RichText::new(status_txt)
                                                .size(11.0)
                                                .color(palette.secondary),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if pill_resp.clicked() {
                                app.link_modal_account_id = Some(status_id);
                            }
                        }
                    } else {
                        let wa_accounts: Vec<u64> = app
                            .accounts
                            .iter()
                            .filter(|a| a.enabled && !a.provider.is_web_app())
                            .map(|a| a.id)
                            .collect();
                        let live_n = wa_accounts
                            .iter()
                            .filter(|&&id| app.link_status(id).is_connected())
                            .count();
                        let (dot_col, status_txt) = if wa_accounts.is_empty() {
                            (palette.secondary, "Local".to_owned())
                        } else if live_n == wa_accounts.len() {
                            (palette.accent, format!("Live {live_n}"))
                        } else if live_n > 0 {
                            (
                                palette.accent,
                                format!("{live_n}/{} Live", wa_accounts.len()),
                            )
                        } else {
                            (palette.warning, "Offline".to_owned())
                        };
                        ui.add_space(4.0);
                        let pill_resp = Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(11))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (dr, _) =
                                        ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 3.0, dot_col);
                                    ui.label(
                                        RichText::new(status_txt)
                                            .size(11.0)
                                            .color(palette.secondary),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        if pill_resp.clicked() {
                            app.mobile_tab = MobileTab::Networks;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if let Some((web_aid, _, web_prov, _)) =
                            selected_acc.as_ref().filter(|(_, _, p, _)| p.is_web_app())
                        {
                            let aid = *web_aid;
                            let prov = *web_prov;
                            if icon_button(ui, palette, Icon::Home, 40.0, false, "Web app home")
                                .clicked()
                            {
                                let home_url = app
                                    .accounts
                                    .iter()
                                    .find(|a| a.id == aid)
                                    .map(|a| {
                                        if a.teams_url.trim().is_empty() {
                                            prov.default_url().to_owned()
                                        } else {
                                            a.teams_url.clone()
                                        }
                                    })
                                    .unwrap_or_else(|| prov.default_url().to_owned());
                                let target_url = if prov == AccountProvider::Teams {
                                    crate::teams::normalize_teams_url(&home_url)
                                } else {
                                    home_url
                                };
                                app.teams.navigate(aid, &target_url);
                            }
                            if icon_button(ui, palette, Icon::Refresh, 40.0, false, "Reload page")
                                .clicked()
                            {
                                app.teams.reload_embedded(aid);
                            }
                            if icon_button(ui, palette, Icon::ArrowLeft, 40.0, false, "Back")
                                .clicked()
                            {
                                app.teams.go_back(aid);
                            }
                        } else {
                            let total_mobile_unread: usize = if let Some(fid) = app.mobile_inbox_account {
                                app.accounts
                                    .iter()
                                    .find(|a| a.id == fid && a.enabled)
                                    .map(|a| a.unread_total())
                                    .unwrap_or(0)
                            } else {
                                app.accounts
                                    .iter()
                                    .filter(|a| a.enabled && !a.provider.is_web_app())
                                    .map(|a| a.unread_total())
                                    .sum()
                            };
                            let overflow_btn = icon_button(
                                ui,
                                palette,
                                Icon::MoreDots,
                                40.0,
                                false,
                                "More options",
                            );
                            egui::Popup::menu(&overflow_btn).show(|ui| {
                                ui.set_min_width(210.0);
                                if total_mobile_unread > 0 && ui.button("Mark All Read").clicked() {
                                    if let Some(fid) = app.mobile_inbox_account {
                                        if app.active_account_id != fid {
                                            app.select_account(fid);
                                        }
                                        app.mark_all_chats_read_active_account();
                                    } else {
                                        app.mark_all_chats_read_all_accounts();
                                    }
                                    ui.close();
                                }
                                if ui.button("Contacts Directory").clicked() {
                                    app.phone_dialog_tab = 0;
                                    app.phone_dialog.open = true;
                                    ui.close();
                                }
                                if ui.button("Sync Contacts & Full History").clicked() {
                                    if let Some(fid) = app.mobile_inbox_account {
                                        app.start_full_phone_sync(fid, true);
                                    } else {
                                        let ids: Vec<u64> = app
                                            .accounts
                                            .iter()
                                            .filter(|a| {
                                                a.enabled
                                                    && !a.provider.is_web_app()
                                                    && app.link_status(a.id).is_connected()
                                            })
                                            .map(|a| a.id)
                                            .collect();
                                        if ids.is_empty() {
                                            app.start_full_phone_sync(app.active_account_id, true);
                                        } else {
                                            for (idx, id) in ids.into_iter().enumerate() {
                                                app.start_full_phone_sync(id, idx == 0);
                                            }
                                        }
                                    }
                                    ui.close();
                                }
                                if ui.button("Global Search").clicked() {
                                    app.quick_switcher_open = true;
                                    app.quick_switcher_query.clear();
                                    app.quick_switcher_selected = 0;
                                    app.quick_switcher_tab = 0;
                                    ui.close();
                                }
                                if ui.button("New WhatsApp Group").clicked() {
                                    app.new_group_modal_open = true;
                                    ui.close();
                                }
                                if ui.button("Saved Messages (Note to Self)").clicked() {
                                    app.open_or_create_saved_messages();
                                    ui.close();
                                }
                                if ui.button("Status Updates").clicked() {
                                    app.status_modal_open = true;
                                    ui.close();
                                }
                                if !app.scheduled_messages.is_empty() || !app.reminders.is_empty() {
                                    if ui.button("Scheduled & Reminders").clicked() {
                                        app.scheduled_modal_open = true;
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui
                                    .button(if app.settings.privacy_blur {
                                        "Privacy Blur Mode: On"
                                    } else {
                                        "Privacy Blur Mode: Off"
                                    })
                                    .clicked()
                                {
                                    app.settings.privacy_blur = !app.settings.privacy_blur;
                                    app.dirty = true;
                                    ui.close();
                                }
                            });
                            if total_mobile_unread > 0
                                && icon_button(
                                    ui,
                                    palette,
                                    Icon::CheckDouble,
                                    40.0,
                                    false,
                                    "Mark all read",
                                )
                                .clicked()
                            {
                                if let Some(fid) = app.mobile_inbox_account {
                                    if app.active_account_id != fid {
                                        app.select_account(fid);
                                    }
                                    app.mark_all_chats_read_active_account();
                                } else {
                                    app.mark_all_chats_read_all_accounts();
                                }
                            }
                            if icon_button(ui, palette, Icon::Search, 40.0, false, "Search chats")
                                .clicked()
                            {
                                app.mobile_search_open = true;
                            }
                        }
                    });
                });
            }

            ui.add_space(8.0);

            // Horizontal Swipeable Network / Account Pill Switcher ("All" + each enabled account)
            struct AccPill {
                id: u64,
                name: String,
                color: Color32,
                unread: usize,
            }
            let acc_pills: Vec<AccPill> = app
                .accounts
                .iter()
                .filter(|a| a.enabled)
                .map(|a| {
                    let unread = if a.provider.is_web_app() {
                        app.teams.unread_count(a.id)
                    } else {
                        a.unread_total()
                    };
                    AccPill {
                        id: a.id,
                        name: a.name.clone(),
                        color: a.color(),
                        unread,
                    }
                })
                .collect();
            let combined_wa_unread: usize = app
                .accounts
                .iter()
                .filter(|a| a.enabled && !a.provider.is_web_app())
                .map(|a| a.unread_total())
                .sum();

            ScrollArea::horizontal()
                .id_salt("mobile-network-pills")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let show_all_pill = unified || acc_pills.len() > 1;
                        if show_all_pill {
                            let all_selected = app.mobile_inbox_account.is_none();
                            if pill_chip(ui, palette, "All", Some(combined_wa_unread), all_selected)
                                .clicked()
                            {
                                app.set_unified_chat(true);
                            }
                        }
                        for p in acc_pills {
                            let is_sel = app.mobile_inbox_account == Some(p.id);
                            let lbl = if p.unread > 0 {
                                format!("{}  {}", p.name, p.unread)
                            } else {
                                p.name.clone()
                            };
                            let fill = if is_sel {
                                palette.accent_dim
                            } else {
                                palette.surface
                            };
                            let stroke = if is_sel {
                                Stroke::new(1.0, palette.accent)
                            } else {
                                Stroke::new(1.0, palette.outline)
                            };
                            let resp = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lbl).size(12.0).color(if is_sel {
                                            palette.accent
                                        } else {
                                            palette.text
                                        }),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(14)),
                                )
                                .on_hover_text(format!("Filter by {}", p.name));
                            // Subtle colored dot accent next to label inside chip isn't needed on top of text,
                            // paint a tiny dot indicator on top-left corner if unread or active
                            if is_sel {
                                ui.painter().circle_filled(
                                    pos2(resp.rect.left() + 6.0, resp.rect.center().y),
                                    2.5,
                                    p.color,
                                );
                            }
                            if resp.clicked() {
                                app.mobile_inbox_account = Some(p.id);
                                app.select_account(p.id);
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Add").size(12.0).color(palette.accent),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(14)),
                            )
                            .clicked()
                        {
                            app.open_new_account_modal();
                        }
                    });
                });
        });

    // 2. Branch cleanly if user specifically tapped a Web App or an unlinked WhatsApp account
    if let Some((acc_id, _, provider, empty_chats)) = &selected_acc {
        if provider.is_web_app() {
            crate::ui::teams::show(app, ui, palette);
            return;
        }
        let logged_out = matches!(app.link_status(*acc_id), LiveLinkStatus::LoggedOut);
        if *empty_chats || logged_out {
            crate::ui::login::show(app, ui, palette);
            return;
        }
    }

    // 3. Main Unified / Filtered Mobile Inbox Surface
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    // Horizontal Filter Chips (search bar lives cleanly in the top app bar)
                    let custom_folders = app.settings.custom_folders.clone();
                    ScrollArea::horizontal()
                        .id_salt("mobile-filter-chips")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for f in [
                                    ChatFilter::All,
                                    ChatFilter::Unread,
                                    ChatFilter::Favorites,
                                    ChatFilter::Groups,
                                    ChatFilter::Drafts,
                                    ChatFilter::Archived,
                                ] {
                                    let sel = app.active_custom_folder.is_none() && app.chat_filter == f;
                                    if pill_chip(ui, palette, f.label(), None, sel).clicked() {
                                        app.active_custom_folder = None;
                                        app.chat_filter = f;
                                    }
                                }
                                for fname in &custom_folders {
                                    let sel = app.active_custom_folder.as_deref() == Some(fname.as_str());
                                    if pill_chip(ui, palette, fname, None, sel).clicked() {
                                        app.active_custom_folder = if sel {
                                            None
                                        } else {
                                            Some(fname.clone())
                                        };
                                    }
                                }
                            });
                        });
                });

            let has_wa_session = app.accounts.iter().any(|a| {
                a.enabled && !a.provider.is_web_app() && (app.link_status(a.id).is_connected() || !a.chats.is_empty())
            });
            if has_wa_session
                && !app.settings.run_in_background
                && !app.settings.bg_permission_dismissed
                && app.screenshot_path.is_none()
            {
                let mut enable_bg = false;
                ui.add_space(6.0);
                let avail_w = ui.available_width();
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width((avail_w - 26.0).max(100.0));
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            RichText::new("Receive messages in the background?")
                                .size(13.5)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new(
                                "Allow OnyxHub to stay connected so messages arrive before you open the app.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Allow")
                                            .size(12.5)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                enable_bg = true;
                            }
                            if ui.button("Not Now").clicked() {
                                app.settings.bg_permission_dismissed = true;
                                app.dirty = true;
                            }
                        });
                    });
                if enable_bg {
                    app.set_run_in_background(true);
                }
            }

            if cfg!(target_os = "android")
                && app.screenshot_path.is_none()
                && !app.settings.battery_opt_banner_dismissed
                && !crate::android_bridge::android_is_ignoring_battery_optimizations()
            {
                ui.add_space(6.0);
                let avail_w = ui.available_width();
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.warning))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width((avail_w - 26.0).max(100.0));
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            RichText::new("Battery optimization may close OnyxHub")
                                .size(13.5)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new(
                                "Allow unrestricted battery so Android stops closing the app in the background.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Fix Now")
                                            .size(12.5)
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
                            if ui.button("Dismiss").clicked() {
                                app.settings.battery_opt_banner_dismissed = true;
                                app.dirty = true;
                            }
                        });
                    });
            }

            // Collect lightweight unified chat indices without cloning rows every frame
            let query = app.chat_search.trim().to_lowercase();
            let active_folder = app.active_custom_folder.clone();
            let multi_wa = app
                .accounts
                .iter()
                .filter(|a| a.enabled && !a.provider.is_web_app())
                .count()
                > 1;

            let mut fav_entries: Vec<(usize, usize)> = Vec::new();
            let mut rows: Vec<(usize, usize, bool, i64)> = Vec::new();
            for (acc_idx, acc) in app.accounts.iter().enumerate() {
                if !acc.enabled || acc.provider.is_web_app() {
                    continue;
                }
                if let Some(filter_id) = app.mobile_inbox_account {
                    if acc.id != filter_id {
                        continue;
                    }
                }
                if matches!(app.link_status(acc.id), LiveLinkStatus::LoggedOut) {
                    continue;
                }
                for (chat_idx, c) in acc.chats.iter().enumerate() {
                    if !c.archived && c.favorite {
                        fav_entries.push((acc_idx, chat_idx));
                    }
                    let matches_filter = if let Some(ref f) = active_folder {
                        !c.archived && c.folders.iter().any(|cf| cf == f)
                    } else {
                        match app.chat_filter {
                            ChatFilter::All => !c.archived,
                            ChatFilter::Unread => !c.archived && c.unread_count > 0,
                            ChatFilter::Private => !c.archived && !c.is_group,
                            ChatFilter::Favorites => !c.archived && c.favorite,
                            ChatFilter::Groups => !c.archived && c.is_group,
                            ChatFilter::Starred => {
                                !c.archived && c.messages.iter().any(|m| m.starred)
                            }
                            ChatFilter::Drafts => !c.archived && !c.draft.trim().is_empty(),
                            ChatFilter::Archived => c.archived,
                        }
                    };
                    if !matches_filter {
                        continue;
                    }
                    if !query.is_empty() && !crate::search::chat_matches_query(c, &query) {
                        continue;
                    }
                    rows.push((acc_idx, chat_idx, c.pinned, c.last_timestamp_secs));
                }
            }

            fav_entries.sort_by_key(|&(acc_idx, chat_idx)| {
                crate::app::favorite_sort_key(&app.accounts[acc_idx].chats[chat_idx])
            });
            if app.chat_filter == ChatFilter::Favorites && app.active_custom_folder.is_none() {
                rows.sort_by_key(|&(acc_idx, chat_idx, _, _)| {
                    crate::app::favorite_sort_key(&app.accounts[acc_idx].chats[chat_idx])
                });
            } else {
                rows.sort_by_key(|r| (std::cmp::Reverse(r.2), std::cmp::Reverse(r.3)));
            }
            let is_unified_mobile = app.mobile_inbox_account.is_none();
            let rows: Vec<crate::search::UnifiedChatRow> =
                if is_unified_mobile && app.settings.merge_unified_contacts {
                    crate::search::merge_unified_chat_rows(&app.accounts, rows)
                } else {
                    rows.into_iter()
                        .map(|(acc_idx, chat_idx, pinned, last_ts)| {
                            let (total_unread, target) = app
                                .accounts
                                .get(acc_idx)
                                .and_then(|a| {
                                    a.chats.get(chat_idx).map(|c| (c.unread_count, (a.id, c.id)))
                                })
                                .unwrap_or((0, (0, 0)));
                            crate::search::UnifiedChatRow {
                                acc_idx,
                                chat_idx,
                                pinned,
                                last_ts,
                                merged_count: 1,
                                total_unread,
                                merged_targets: vec![target],
                            }
                        })
                        .collect()
                };

            let modal_blocking = is_mobile_modal_blocking(app);

            let mut clicked: Option<(u64, u64)> = None;
            let mut toggle_pin: Option<(u64, u64)> = None;
            let mut toggle_favorite: Option<(u64, u64)> = None;
            let mut move_favorite: Option<(u64, u64, isize)> = None;
            let mut mute_action: Option<(u64, u64, bool, Option<i64>)> = None;
            let mut toggle_archive: Option<(u64, u64)> = None;
            let mut toggle_unread: Option<(u64, u64)> = None;
            let mut toggle_folder: Option<(u64, u64, String)> = None;
            let mut set_receipt_mode: Option<(u64, u64, crate::model::ReadReceiptMode)> = None;
            let privacy_blur = app.settings.privacy_blur;
            let custom_folders_menu = app.settings.custom_folders.clone();

            let parsed_q = crate::search::parse_query(&app.chat_search);
            let mut mobile_msg_hits: Vec<(u64, u64, u64, String, String, String, String)> =
                Vec::new();
            if query.chars().count() >= 2
                && crate::search::is_active(&parsed_q, crate::search::SearchFilterKind::All)
            {
                'mob_search: for acc in &app.accounts {
                    if !acc.enabled || acc.provider.is_web_app() {
                        continue;
                    }
                    if matches!(app.link_status(acc.id), LiveLinkStatus::LoggedOut) {
                        continue;
                    }
                    if let Some(fid) = app.mobile_inbox_account {
                        if acc.id != fid {
                            continue;
                        }
                    }
                    for c in &acc.chats {
                        let mut per_chat_hits = 0usize;
                        for m in c.messages.iter().rev() {
                            if crate::search::message_matches(
                                m,
                                &parsed_q,
                                crate::search::SearchFilterKind::All,
                            ) {
                                let snip: String = if !m.body.trim().is_empty() {
                                    m.body.replace('\n', " ").chars().take(60).collect()
                                } else if let Some(att) = &m.attachment {
                                    format!("File: {}", att.filename)
                                } else if m.voice_note.is_some() {
                                    m.voice_transcript
                                        .as_deref()
                                        .filter(|t| !t.trim().is_empty())
                                        .map(|t| {
                                            format!(
                                                "Voice: {}",
                                                t.chars().take(50).collect::<String>()
                                            )
                                        })
                                        .unwrap_or_else(|| "Voice message".to_owned())
                                } else if let Some(p) = &m.poll {
                                    format!("Poll: {}", p.question)
                                } else if let Some(loc) = &m.location {
                                    format!(
                                        "Location: {}",
                                        loc.name.as_deref().unwrap_or("Shared pin")
                                    )
                                } else if let Some(cap) = &m.media_caption {
                                    cap.clone()
                                } else {
                                    "Media message".to_owned()
                                };
                                mobile_msg_hits.push((
                                    acc.id,
                                    c.id,
                                    m.id,
                                    c.display_name().to_owned(),
                                    acc.name.clone(),
                                    m.timestamp.clone(),
                                    snip,
                                ));
                                per_chat_hits += 1;
                                if mobile_msg_hits.len() >= 15 {
                                    break 'mob_search;
                                }
                                if per_chat_hits >= 4 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            let mut jump_mobile_msg: Option<(u64, u64, u64)> = None;
            let mut picked_mobile_contact: Option<(u64, String, String)> = None;
            let mobile_contact_hits: Vec<crate::app::SyncedContactEntry> =
                if query.chars().count() >= 2 {
                    let excluded: std::collections::HashSet<(u64, u64)> = rows
                        .iter()
                        .flat_map(|r| r.merged_targets.iter().copied())
                        .collect();
                    crate::app::search_synced_contacts(
                        &app.accounts,
                        app.mobile_inbox_account,
                        &query,
                        &excluded,
                        12,
                    )
                } else {
                    Vec::new()
                };

            if app.mobile_inbox_account.is_none() && query.is_empty() {
                let mob_webapps: Vec<(u64, String, Color32, usize)> = app
                    .accounts
                    .iter()
                    .filter(|a| a.enabled && a.provider.is_web_app())
                    .map(|a| (a.id, a.name.clone(), a.color(), app.teams.unread_count(a.id)))
                    .collect();
                if !mob_webapps.is_empty() {
                    let mut picked_web: Option<u64> = None;
                    Frame::new()
                        .inner_margin(Margin::symmetric(14, 2))
                        .show(ui, |ui| {
                            ScrollArea::horizontal()
                                .id_salt("mobile-unified-webapps")
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for (wid, wname, wcol, wunread) in &mob_webapps {
                                            let lbl = if *wunread > 0 {
                                                format!("{wname} · {wunread}")
                                            } else {
                                                wname.clone()
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lbl)
                                                            .size(11.5)
                                                            .color(palette.text),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, *wcol))
                                                    .corner_radius(CornerRadius::same(12)),
                                                )
                                                .clicked()
                                            {
                                                picked_web = Some(*wid);
                                            }
                                        }
                                    });
                                });
                        });
                    if let Some(wid) = picked_web {
                        app.mobile_inbox_account = Some(wid);
                        app.select_account(wid);
                    }
                }
            }

            if app.chat_filter == ChatFilter::Unread && !rows.is_empty() {
                Frame::new()
                    .inner_margin(Margin::symmetric(14, 2))
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Mark all read")
                                        .size(11.5)
                                        .strong()
                                        .color(palette.accent),
                                )
                                .fill(palette.accent_dim)
                                .stroke(Stroke::new(1.0, palette.accent))
                                .corner_radius(CornerRadius::same(10)),
                            )
                            .clicked()
                        {
                            if let Some(fid) = app.mobile_inbox_account {
                                if app.active_account_id != fid {
                                    app.select_account(fid);
                                }
                                app.mark_all_chats_read_active_account();
                            } else {
                                app.mark_all_chats_read_all_accounts();
                            }
                        }
                    });
            }

            let mut missing_avatars: Vec<String> = Vec::new();
            let fav_gold = Color32::from_rgb(0xf5, 0xb8, 0x3d);
            let fav_len = fav_entries.len();

            if !fav_entries.is_empty()
                && query.is_empty()
                && active_folder.is_none()
                && !matches!(app.chat_filter, ChatFilter::Archived | ChatFilter::Favorites)
            {
                let allow_fav_gestures = !modal_blocking && !egui::Popup::is_any_open(ui.ctx());
                let fav_lp_id = ui.scope_id().with("mob-fav-lp-state");
                let fav_lp_consumed_id = ui.scope_id().with("mob-fav-lp-consumed");
                let mut fav_lp_state: Option<(u64, std::time::Instant, egui::Pos2)> =
                    ui.ctx().data(|d| d.get_temp(fav_lp_id)).flatten();
                let mut fav_consumed: Option<u64> =
                    ui.ctx().data(|d| d.get_temp(fav_lp_consumed_id)).flatten();
                let mut fav_open_sheet: Option<(u64, u64)> = None;
                let accounts = &app.accounts;
                let avatar_textures = &app.avatar_textures;
                let mobile_inbox_account = app.mobile_inbox_account;

                Frame::new()
                    .inner_margin(Margin::symmetric(14, 4))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.horizontal(|ui| {
                            let (sr, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_icon(ui.painter(), sr, Icon::Star, fav_gold);
                            ui.label(
                                RichText::new("Favorites")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.secondary),
                            );
                            ui.label(
                                RichText::new(fav_len.to_string())
                                    .size(11.0)
                                    .color(palette.dim),
                            );
                        });
                        ScrollArea::horizontal()
                            .id_salt("mobile-favorites-bar")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    for &(acc_idx, chat_idx) in &fav_entries {
                                        let acc = &accounts[acc_idx];
                                        let c = &acc.chats[chat_idx];
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(66.0, 78.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(12),
                                                palette.surface_hover,
                                            );
                                        }

                                        let av_c = pos2(rect.center().x, rect.top() + 28.0);
                                        let av_r = 24.0_f32;
                                        let av_tex = c.avatar_path.as_deref().and_then(|p| {
                                            match avatar_textures.get(p) {
                                                Some(Some(tex)) => Some(tex),
                                                Some(None) => None,
                                                None => {
                                                    missing_avatars.push(p.to_owned());
                                                    None
                                                }
                                            }
                                        });
                                        if let Some(tex) = av_tex {
                                            ui.painter().image(
                                                tex.id(),
                                                egui::Rect::from_center_size(
                                                    av_c,
                                                    vec2(av_r * 2.0, av_r * 2.0),
                                                ),
                                                egui::Rect::from_min_max(
                                                    pos2(0.0, 0.0),
                                                    pos2(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        } else {
                                            paint_avatar(
                                                ui.painter(),
                                                av_c,
                                                av_r,
                                                c.avatar_seed,
                                                &c.initials,
                                                false,
                                            );
                                        }
                                        if c.unread_count > 0 && !c.muted {
                                            ui.painter().circle_stroke(
                                                av_c,
                                                av_r + 2.0,
                                                Stroke::new(2.0, palette.accent),
                                            );
                                        }
                                        if multi_wa || mobile_inbox_account.is_none() {
                                            let badge_c =
                                                pos2(av_c.x + av_r * 0.72, av_c.y + av_r * 0.72);
                                            ui.painter().circle_filled(badge_c, 6.5, palette.window);
                                            ui.painter().circle_filled(badge_c, 4.6, acc.color());
                                        }
                                        if c.unread_count > 0 {
                                            let cnt_txt = if c.unread_count > 99 {
                                                "99+".to_owned()
                                            } else {
                                                c.unread_count.to_string()
                                            };
                                            let bg = if c.muted {
                                                palette.surface_hover
                                            } else {
                                                palette.accent
                                            };
                                            let fg = if c.muted {
                                                palette.secondary
                                            } else {
                                                palette.on_accent
                                            };
                                            let bw = (cnt_txt.len() as f32 * 6.8 + 9.0).max(18.0);
                                            let br = egui::Rect::from_center_size(
                                                pos2(av_c.x + av_r * 0.68, av_c.y - av_r * 0.68),
                                                vec2(bw, 17.0),
                                            );
                                            ui.painter().rect_filled(br, CornerRadius::same(9), bg);
                                            ui.painter().text(
                                                br.center(),
                                                Align2::CENTER_CENTER,
                                                cnt_txt,
                                                FontId::proportional(10.0),
                                                fg,
                                            );
                                        }

                                        let name_max_w = 62.0_f32;
                                        let blur_tile = privacy_blur && !resp.hovered();
                                        if blur_tile {
                                            ui.painter().rect_filled(
                                                egui::Rect::from_center_size(
                                                    pos2(rect.center().x, rect.top() + 63.0),
                                                    vec2(44.0, 10.0),
                                                ),
                                                CornerRadius::same(4),
                                                palette.surface_active,
                                            );
                                        } else {
                                            let name_font = FontId::proportional(11.5);
                                            let raw_w = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    c.display_name().to_owned(),
                                                    name_font.clone(),
                                                    Color32::WHITE,
                                                )
                                                .size()
                                                .x
                                                .min(name_max_w);
                                            let text_x = (rect.center().x - raw_w * 0.5)
                                                .max(rect.left() + 2.0);
                                            crate::emoji::paint_singleline_with_emoji(
                                                ui.painter(),
                                                ui.ctx(),
                                                pos2(text_x, rect.top() + 56.0),
                                                name_max_w,
                                                c.display_name(),
                                                name_font,
                                                if c.unread_count > 0 {
                                                    palette.text
                                                } else {
                                                    palette.secondary
                                                },
                                            );
                                        }

                                        if allow_fav_gestures {
                                            if resp.is_pointer_button_down_on() {
                                                if fav_consumed != Some(c.id) {
                                                    if let Some(ptr) = ui.ctx().pointer_latest_pos()
                                                    {
                                                        match fav_lp_state {
                                                            Some((lid, start_t, start_pos))
                                                                if lid == c.id =>
                                                            {
                                                                if ptr.distance(start_pos) > 10.0 {
                                                                    fav_lp_state = None;
                                                                } else if start_t
                                                                    .elapsed()
                                                                    .as_secs_f32()
                                                                    >= 0.36
                                                                {
                                                                    fav_open_sheet =
                                                                        Some((acc.id, c.id));
                                                                    fav_consumed = Some(c.id);
                                                                    fav_lp_state = None;
                                                                } else {
                                                                    ui.ctx().request_repaint_after(
                                                                        std::time::Duration::from_millis(80),
                                                                    );
                                                                }
                                                            }
                                                            _ => {
                                                                fav_lp_state = Some((
                                                                    c.id,
                                                                    std::time::Instant::now(),
                                                                    ptr,
                                                                ));
                                                                ui.ctx().request_repaint_after(
                                                                    std::time::Duration::from_millis(80),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            } else {
                                                if fav_lp_state
                                                    .is_some_and(|(lid, _, _)| lid == c.id)
                                                {
                                                    fav_lp_state = None;
                                                }
                                                if resp.secondary_clicked() {
                                                    fav_open_sheet = Some((acc.id, c.id));
                                                } else if resp.clicked() && fav_consumed != Some(c.id)
                                                {
                                                    clicked = Some((acc.id, c.id));
                                                }
                                            }
                                        }
                                    }
                                });
                            });
                    });

                if ui.ctx().input(|i| !i.focused || !i.pointer.primary_down()) {
                    fav_lp_state = None;
                    fav_consumed = None;
                }
                ui.ctx().data_mut(|d| {
                    d.insert_temp(fav_lp_id, fav_lp_state);
                    d.insert_temp(fav_lp_consumed_id, fav_consumed);
                });
                if let Some(target) = fav_open_sheet {
                    app.mobile_chat_sheet = Some(target);
                }

                let sep_y = ui.cursor().top();
                let (rx0, rx1) = (ui.max_rect().left() + 14.0, ui.max_rect().right() - 14.0);
                if rx1 > rx0 {
                    ui.painter().line_segment(
                        [pos2(rx0, sep_y), pos2(rx1, sep_y)],
                        Stroke::new(1.0, palette.outline),
                    );
                }
                ui.add_space(4.0);
            }

            if rows.is_empty()
                && mobile_msg_hits.is_empty()
                && query.is_empty()
                && app.chat_filter == ChatFilter::All
            {
                // Clean Beeper-style Local Onboarding Card (zero Matrix server)
                ui.add_space(24.0);
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(22))
                    .outer_margin(Margin::symmetric(16, 0))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let (gr, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                            paint_zap_account_badge(ui.painter(), gr.center(), 24.0, palette.accent, true);
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Your unified dark inbox")
                                    .size(18.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Connect WhatsApp, Teams, Telegram, Slack or Discord directly on this device — no Matrix bridge or external servers.",
                                )
                                .size(12.5)
                                .color(palette.secondary),
                            );
                            ui.add_space(14.0);
                            let first_wa = app
                                .accounts
                                .iter()
                                .find(|a| !a.provider.is_web_app())
                                .map(|a| a.id)
                                .unwrap_or(app.active_account_id);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Link WhatsApp Account")
                                            .size(14.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(10))
                                    .min_size(vec2(ui.available_width(), 42.0)),
                                )
                                .clicked()
                            {
                                app.mobile_inbox_account = Some(first_wa);
                                app.select_account(first_wa);
                                if matches!(
                                    app.link_status(first_wa),
                                    LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut | LiveLinkStatus::Error(_)
                                ) {
                                    app.start_live_connect(first_wa, true);
                                }
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ Add Another Network")
                                            .size(13.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline_strong))
                                    .corner_radius(CornerRadius::same(10))
                                    .min_size(vec2(ui.available_width(), 38.0)),
                                )
                                .clicked()
                            {
                                app.open_new_account_modal();
                            }
                        });
                    });
            } else if rows.is_empty() && mobile_contact_hits.is_empty() && mobile_msg_hits.is_empty() {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(if app.chat_filter == ChatFilter::Favorites
                            && app.active_custom_folder.is_none()
                            && query.is_empty()
                        {
                            "No favorite chats yet"
                        } else {
                            "No matching chats"
                        })
                        .size(14.5)
                        .strong()
                        .color(palette.secondary),
                    );
                    ui.label(
                        RichText::new(if app.chat_filter == ChatFilter::Favorites
                            && app.active_custom_folder.is_none()
                            && query.is_empty()
                        {
                            "Long-press any chat to add it to Favorites."
                        } else {
                            "Try another search or filter chip"
                        })
                        .size(12.0)
                        .color(palette.dim),
                    );
                });
            } else {
                if !rows.is_empty() {
                    let mut long_press_state = app.mobile_long_press;
                    let mut open_chat_sheet: Option<(u64, u64)> = None;
                    let lp_consumed_id = ui.scope_id().with("mob-lp-consumed");
                    let row_swipe_id = ui.scope_id().with("mob-row-swipe");
                    let mut consumed_click_cid: Option<u64> =
                        ui.ctx().data(|d| d.get_temp(lp_consumed_id)).flatten();
                    let accounts = &app.accounts;
                    let avatar_textures = &app.avatar_textures;
                    let mobile_inbox_account = app.mobile_inbox_account;
                    let allow_row_gestures = !modal_blocking && !egui::Popup::is_any_open(ui.ctx());
                    let mobile_scroll_animated =
                        !cfg!(target_os = "android") && !app.settings.reduce_motion;
                    let has_extra_mob_hits =
                        !mobile_contact_hits.is_empty() || !mobile_msg_hits.is_empty();
                    ScrollArea::vertical()
                        .id_salt("mobile-unified-inbox-list")
                        .auto_shrink([false, has_extra_mob_hits])
                        .max_height(if !has_extra_mob_hits {
                            ui.available_height().max(140.0)
                        } else {
                            (ui.available_height() * 0.54).max(120.0)
                        })
                        .animated(mobile_scroll_animated)
                        .show_rows(ui, 76.0, rows.len() + 1, |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for idx in row_range {
                            let width = ui.available_width();
                            if idx >= rows.len() {
                                ui.allocate_exact_size(vec2(width, 76.0), Sense::hover());
                                continue;
                            }
                            let row = &rows[idx];
                            let acc = &accounts[row.acc_idx];
                            let acc_color = acc.color();
                            let c = &acc.chats[row.chat_idx];
                            let row_unread = row.total_unread;
                            let row_pinned = row.pinned;
                            let merged_count = row.merged_count;
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(width, 76.0), Sense::click());
                            {
                                let hover_t = if cfg!(target_os = "android") {
                                    0.0
                                } else {
                                    ui.ctx().animate_bool_with_time(
                                        resp.id.with("mhov"),
                                        resp.hovered(),
                                        0.12,
                                    )
                                };
                                let bg = lerp_color(Color32::TRANSPARENT, palette.surface_hover, hover_t);
                                if bg.a() > 0 {
                                    ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                }
                                ui.painter().line_segment(
                                    [
                                        pos2(rect.left() + 78.0, rect.bottom()),
                                        pos2(rect.right() - 14.0, rect.bottom()),
                                    ],
                                    Stroke::new(1.0, palette.outline),
                                );

                                // 50px circular avatar + account color dot badge
                                let av_center = pos2(rect.left() + 39.0, rect.center().y);
                                let av_rect = egui::Rect::from_center_size(av_center, vec2(50.0, 50.0));
                                let av_tex = c.avatar_path.as_ref().and_then(|p| {
                                    match avatar_textures.get(p) {
                                        Some(Some(tex)) => Some(tex),
                                        Some(None) => None,
                                        None => {
                                            missing_avatars.push(p.clone());
                                            None
                                        }
                                    }
                                });
                                if let Some(tex) = av_tex {
                                    ui.painter().image(
                                        tex.id(),
                                        av_rect,
                                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_avatar(
                                        ui.painter(),
                                        av_center,
                                        24.0,
                                        c.avatar_seed,
                                        &c.initials,
                                        false,
                                    );
                                }
                                if multi_wa || mobile_inbox_account.is_none() {
                                    let badge_c = pos2(av_rect.right() - 5.0, av_rect.bottom() - 5.0);
                                    ui.painter().circle_filled(badge_c, 7.5, palette.window);
                                    ui.painter().circle_filled(badge_c, 5.5, acc_color);
                                }

                                let text_left = rect.left() + 78.0;
                                let right_pad = rect.right() - 14.0;
                                let time_g = ui.painter().layout_no_wrap(
                                    c.last_time.clone(),
                                    FontId::proportional(12.0),
                                    if row_unread > 0 {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    },
                                );
                                let time_w = time_g.size().x;
                                ui.painter().galley(
                                    pos2(right_pad - time_w, rect.top() + 14.0),
                                    time_g,
                                    palette.dim,
                                );

                                let name_max_w = (right_pad - time_w - text_left - 8.0).max(60.0);
                                let blur_row = privacy_blur && !resp.hovered();
                                if blur_row {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            pos2(text_left, rect.top() + 15.0),
                                            vec2((name_max_w * 0.65).clamp(48.0, 140.0), 14.0),
                                        ),
                                        CornerRadius::same(5),
                                        palette.surface_active,
                                    );
                                } else {
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pos2(text_left, rect.top() + 13.0),
                                        name_max_w,
                                        c.display_name(),
                                        FontId::proportional(16.0),
                                        palette.text,
                                    );
                                }

                                // Bottom line: ticks + preview + unread badge / pin
                                let mut badge_left = right_pad;
                                if row_unread > 0 {
                                    let cnt_txt = row_unread.to_string();
                                    let bw = (cnt_txt.len() as f32 * 7.5 + 11.0).max(22.0);
                                    let br = egui::Rect::from_min_size(
                                        pos2(right_pad - bw, rect.top() + 40.0),
                                        vec2(bw, 22.0),
                                    );
                                    ui.painter()
                                        .rect_filled(br, CornerRadius::same(11), palette.accent);
                                    ui.painter().text(
                                        br.center(),
                                        Align2::CENTER_CENTER,
                                        cnt_txt,
                                        FontId::proportional(11.5),
                                        palette.on_accent,
                                    );
                                    badge_left = br.left() - 6.0;
                                } else if row_pinned {
                                    let pr = egui::Rect::from_center_size(
                                        pos2(right_pad - 8.0, rect.top() + 49.0),
                                        vec2(13.0, 13.0),
                                    );
                                    paint_icon(ui.painter(), pr, Icon::Pin, palette.dim);
                                    badge_left = pr.left() - 6.0;
                                }
                                if c.favorite {
                                    let fr = egui::Rect::from_center_size(
                                        pos2(badge_left - 7.0, rect.top() + 49.0),
                                        vec2(13.0, 13.0),
                                    );
                                    paint_icon(ui.painter(), fr, Icon::Star, fav_gold);
                                    badge_left = fr.left() - 6.0;
                                }
                                if c.muted {
                                    let mr = egui::Rect::from_center_size(
                                        pos2(badge_left - 7.0, rect.top() + 49.0),
                                        vec2(13.0, 13.0),
                                    );
                                    paint_icon(ui.painter(), mr, Icon::BellOff, palette.dim);
                                    badge_left = mr.left() - 6.0;
                                }
                                if multi_wa && mobile_inbox_account.is_none() {
                                    let acc_tag: String = if acc.name.chars().count() > 10 {
                                        let mut s: String = acc.name.chars().take(9).collect();
                                        s.push('…');
                                        s
                                    } else {
                                        acc.name.clone()
                                    };
                                    let tag_g = ui.painter().layout_no_wrap(
                                        acc_tag,
                                        FontId::proportional(10.0),
                                        acc_color,
                                    );
                                    let tw = (tag_g.size().x + 10.0).clamp(24.0, 82.0);
                                    let tr = egui::Rect::from_min_size(
                                        pos2(badge_left - tw, rect.top() + 40.0),
                                        vec2(tw, 19.0),
                                    );
                                    ui.painter().rect_filled(
                                        tr,
                                        CornerRadius::same(9),
                                        Color32::from_rgba_unmultiplied(
                                            acc_color.r(),
                                            acc_color.g(),
                                            acc_color.b(),
                                            34,
                                        ),
                                    );
                                    ui.painter().galley(
                                        pos2(
                                            tr.center().x - tag_g.size().x * 0.5,
                                            tr.center().y - tag_g.size().y * 0.5,
                                        ),
                                        tag_g,
                                        acc_color,
                                    );
                                    badge_left = tr.left() - 6.0;
                                }
                                if merged_count > 1 {
                                    let m_txt = format!("+{}", merged_count - 1);
                                    let bw = (m_txt.len() as f32 * 6.8 + 10.0).max(22.0);
                                    let mr = egui::Rect::from_min_size(
                                        pos2(badge_left - bw, rect.top() + 40.0),
                                        vec2(bw, 19.0),
                                    );
                                    ui.painter().rect_filled(
                                        mr,
                                        CornerRadius::same(9),
                                        palette.surface_active,
                                    );
                                    ui.painter().text(
                                        mr.center(),
                                        Align2::CENTER_CENTER,
                                        m_txt,
                                        FontId::proportional(10.5),
                                        palette.secondary,
                                    );
                                    badge_left = mr.left() - 6.0;
                                }
                                if multi_wa && mobile_inbox_account.is_none() {
                                    let acc_tag: String = if acc.name.chars().count() > 10 {
                                        let mut s: String = acc.name.chars().take(9).collect();
                                        s.push('…');
                                        s
                                    } else {
                                        acc.name.clone()
                                    };
                                    let tag_g = ui.painter().layout_no_wrap(
                                        acc_tag,
                                        FontId::proportional(10.0),
                                        acc_color,
                                    );
                                    let tw = (tag_g.size().x + 10.0).clamp(24.0, 82.0);
                                    let tr = egui::Rect::from_min_size(
                                        pos2(badge_left - tw, rect.top() + 40.0),
                                        vec2(tw, 19.0),
                                    );
                                    ui.painter().rect_filled(
                                        tr,
                                        CornerRadius::same(9),
                                        Color32::from_rgba_unmultiplied(
                                            acc_color.r(),
                                            acc_color.g(),
                                            acc_color.b(),
                                            34,
                                        ),
                                    );
                                    ui.painter().galley(
                                        pos2(
                                            tr.center().x - tag_g.size().x * 0.5,
                                            tr.center().y - tag_g.size().y * 0.5,
                                        ),
                                        tag_g,
                                        acc_color,
                                    );
                                    badge_left = tr.left() - 6.0;
                                }

                                let has_draft = !c.draft.trim().is_empty();
                                let mut prev_x = text_left;
                                if !has_draft {
                                    if let Some(status) = c.last_outgoing_status() {
                                        let (ic, col) = match status {
                                            DeliveryStatus::Read | DeliveryStatus::Played => {
                                                (Icon::CheckDouble, palette.read)
                                            }
                                            DeliveryStatus::Delivered => {
                                                (Icon::CheckDouble, palette.secondary)
                                            }
                                            DeliveryStatus::Sent => {
                                                (Icon::CheckSingle, palette.secondary)
                                            }
                                            DeliveryStatus::Pending => (Icon::Clock, palette.dim),
                                        };
                                        let tr = egui::Rect::from_center_size(
                                            pos2(prev_x + 7.0, rect.top() + 49.0),
                                            vec2(14.0, 14.0),
                                        );
                                        paint_icon(ui.painter(), tr, ic, col);
                                        prev_x += 18.0;
                                    }
                                }
                                let prev_max_w = (badge_left - prev_x - 4.0).max(40.0);
                                let prev_col = if c.typing_text.is_some() || has_draft {
                                    palette.accent
                                } else {
                                    palette.secondary
                                };
                                if blur_row {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            pos2(prev_x, rect.top() + 43.0),
                                            vec2((prev_max_w * 0.72).clamp(60.0, 175.0), 12.0),
                                        ),
                                        CornerRadius::same(5),
                                        palette.surface,
                                    );
                                } else {
                                    let preview = if has_draft {
                                        format!("Draft: {}", c.draft.trim().replace('\n', " "))
                                    } else {
                                        c.last_preview()
                                    };
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pos2(prev_x, rect.top() + 41.0),
                                        prev_max_w,
                                        &preview,
                                        FontId::proportional(13.5),
                                        prev_col,
                                    );
                                }
                            }

                            if allow_row_gestures {
                                let (focused, primary_down, primary_released, press_origin, latest_pos) =
                                    ui.ctx().input(|i| {
                                        (
                                            i.focused,
                                            i.pointer.primary_down(),
                                            i.pointer.primary_released(),
                                            i.pointer.press_origin(),
                                            i.pointer.latest_pos(),
                                        )
                                    });
                                if !focused {
                                    long_press_state = None;
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp::<Option<u64>>(lp_consumed_id, None);
                                        d.insert_temp::<Option<(u64, u64, i8)>>(row_swipe_id, None);
                                    });
                                }
                                if focused && primary_down {
                                    if let (Some(start), Some(cur)) = (press_origin, latest_pos) {
                                        if start.x > 36.0 && rect.contains(start) {
                                            let dx = cur.x - start.x;
                                            let dy = (cur.y - start.y).abs();
                                            if dx.abs() >= 16.0 && dx.abs() > dy * 1.4 {
                                                long_press_state = None;
                                                let action_dir: i8 = if dx <= -56.0 {
                                                    -1
                                                } else if dx >= 56.0 {
                                                    1
                                                } else {
                                                    0
                                                };
                                                let banner_col = if dx < 0.0 {
                                                    Color32::from_rgba_unmultiplied(
                                                        220, 140, 45, 55,
                                                    )
                                                } else {
                                                    Color32::from_rgba_unmultiplied(
                                                        palette.accent.r(),
                                                        palette.accent.g(),
                                                        palette.accent.b(),
                                                        55,
                                                    )
                                                };
                                                ui.painter().rect_filled(
                                                    rect,
                                                    CornerRadius::ZERO,
                                                    banner_col,
                                                );
                                                let label = if dx < 0.0 {
                                                    if c.archived {
                                                        "Unarchive"
                                                    } else {
                                                        "Archive"
                                                    }
                                                } else if c.pinned {
                                                    "Unpin"
                                                } else {
                                                    "Pin"
                                                };
                                                let lbl_pos = if dx < 0.0 {
                                                    pos2(rect.right() - 48.0, rect.center().y)
                                                } else {
                                                    pos2(rect.left() + 42.0, rect.center().y)
                                                };
                                                ui.painter().text(
                                                    lbl_pos,
                                                    Align2::CENTER_CENTER,
                                                    label,
                                                    FontId::proportional(12.5),
                                                    palette.text,
                                                );
                                                ui.ctx().data_mut(|d| {
                                                    d.insert_temp(
                                                        row_swipe_id,
                                                        Some((acc.id, c.id, action_dir)),
                                                    );
                                                });
                                            } else {
                                                let prev: Option<(u64, u64, i8)> =
                                                    ui.ctx().data(|d| d.get_temp(row_swipe_id)).flatten();
                                                if prev.is_some_and(|(sa, sc, _)| sa == acc.id && sc == c.id) {
                                                    ui.ctx().data_mut(|d| {
                                                        d.insert_temp::<Option<(u64, u64, i8)>>(
                                                            row_swipe_id,
                                                            None,
                                                        );
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                                if focused && primary_released {
                                    let recorded: Option<(u64, u64, i8)> =
                                        ui.ctx().data(|d| d.get_temp(row_swipe_id)).flatten();
                                    if let Some((said, scid, dir)) = recorded {
                                        if said == acc.id && scid == c.id {
                                            if dir == -1 {
                                                toggle_archive = Some((acc.id, c.id));
                                                consumed_click_cid = Some(c.id);
                                            } else if dir == 1 {
                                                toggle_pin = Some((acc.id, c.id));
                                                consumed_click_cid = Some(c.id);
                                            }
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp::<Option<(u64, u64, i8)>>(
                                                    row_swipe_id,
                                                    None,
                                                );
                                            });
                                        }
                                    }
                                }

                                if resp.is_pointer_button_down_on() {
                                    if consumed_click_cid != Some(c.id) {
                                        if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                                            match long_press_state {
                                                Some((lid, start_t, start_pos)) if lid == c.id => {
                                                    if ptr.distance(start_pos) > 10.0 {
                                                        long_press_state = None;
                                                    } else if start_t.elapsed().as_secs_f32()
                                                        >= 0.36
                                                    {
                                                        open_chat_sheet = Some((acc.id, c.id));
                                                        consumed_click_cid = Some(c.id);
                                                        ui.ctx().data_mut(|d| {
                                                            d.insert_temp(
                                                                lp_consumed_id,
                                                                Some(c.id),
                                                            );
                                                        });
                                                        long_press_state = None;
                                                    } else {
                                                        ui.ctx().request_repaint_after(
                                                            std::time::Duration::from_millis(80),
                                                        );
                                                    }
                                                }
                                                _ => {
                                                    long_press_state = Some((
                                                        c.id,
                                                        std::time::Instant::now(),
                                                        ptr,
                                                    ));
                                                    ui.ctx().request_repaint_after(
                                                        std::time::Duration::from_millis(80),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    if long_press_state.is_some_and(|(lid, _, _)| lid == c.id) {
                                        long_press_state = None;
                                    }
                                    if resp.secondary_clicked() {
                                        open_chat_sheet = Some((acc.id, c.id));
                                    } else if resp.clicked() && consumed_click_cid != Some(c.id) {
                                        let best_target = if c.unread_count == 0 && row_unread > 0 {
                                            row.merged_targets
                                                .iter()
                                                .filter_map(|&(ta, tc)| {
                                                    let ta_chat = accounts
                                                        .iter()
                                                        .find(|a| a.id == ta)
                                                        .and_then(|a| {
                                                            a.chats.iter().find(|x| x.id == tc)
                                                        })?;
                                                    (ta_chat.unread_count > 0).then_some((
                                                        ta_chat.last_timestamp_secs,
                                                        ta,
                                                        tc,
                                                    ))
                                                })
                                                .max_by_key(|t| t.0)
                                                .map(|(_, ta, tc)| (ta, tc))
                                                .unwrap_or((acc.id, c.id))
                                        } else {
                                            (acc.id, c.id)
                                        };
                                        clicked = Some(best_target);
                                    }
                                }
                            }
                        }
                    });
                    if ui.ctx().input(|i| !i.focused || !i.pointer.primary_down()) {
                        long_press_state = None;
                        ui.ctx().data_mut(|d| {
                            d.insert_temp::<Option<u64>>(lp_consumed_id, None);
                            d.insert_temp::<Option<(u64, u64, i8)>>(row_swipe_id, None);
                        });
                    }
                    app.mobile_long_press = long_press_state;
                    if let Some(target) = open_chat_sheet {
                        app.mobile_chat_sheet = Some(target);
                    }
                }
                if !mobile_contact_hits.is_empty() || !mobile_msg_hits.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("mobile-inbox-msg-hits")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::new()
                                .inner_margin(Margin::symmetric(14, 8))
                                .show(ui, |ui| {
                                    if !mobile_contact_hits.is_empty() {
                                        ui.label(
                                            RichText::new(format!(
                                                "Phone Contacts ({})",
                                                mobile_contact_hits.len()
                                            ))
                                            .size(12.0)
                                            .strong()
                                            .color(palette.accent),
                                        );
                                        ui.add_space(6.0);
                                        for c in &mobile_contact_hits {
                                            let card = Frame::new()
                                                .fill(palette.panel)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(10))
                                                .inner_margin(Margin::symmetric(12, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&c.name)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new(&c.phone)
                                                                        .size(10.5)
                                                                        .color(palette.dim),
                                                                );
                                                            },
                                                        );
                                                    });
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if card.clicked() {
                                                picked_mobile_contact = Some((
                                                    c.account_id,
                                                    c.jid.clone(),
                                                    c.name.clone(),
                                                ));
                                            }
                                            ui.add_space(4.0);
                                        }
                                        if !mobile_msg_hits.is_empty() {
                                            ui.add_space(6.0);
                                        }
                                    }
                                    if !mobile_msg_hits.is_empty() {
                                        ui.label(
                                            RichText::new(format!(
                                                "Matching Messages ({})",
                                                mobile_msg_hits.len()
                                            ))
                                            .size(12.0)
                                            .strong()
                                            .color(palette.accent),
                                        );
                                        ui.add_space(6.0);
                                        for (aid, cid, mid, cname, aname, ts, snip) in
                                            &mobile_msg_hits
                                        {
                                            let card = Frame::new()
                                                .fill(palette.panel)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(10))
                                                .inner_margin(Margin::symmetric(12, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(cname)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{aname} · {ts}"
                                                                    ))
                                                                    .size(10.5)
                                                                    .color(palette.accent),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.label(
                                                        RichText::new(snip)
                                                            .size(12.0)
                                                            .color(palette.secondary),
                                                    );
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if card.clicked() {
                                                jump_mobile_msg = Some((*aid, *cid, *mid));
                                            }
                                            ui.add_space(4.0);
                                        }
                                    }
                                });
                        });
                }
            }
            for path in missing_avatars {
                let _ = app.avatar_texture(ui.ctx(), &path);
            }

            if let Some((aid, jid, cname)) = picked_mobile_contact {
                app.open_or_start_chat_with_contact(aid, &jid, &cname);
                app.chat_search.clear();
                app.mobile_search_open = false;
            }

            if let Some((aid, cid, mid)) = jump_mobile_msg {
                app.open_mobile_chat(aid, cid);
                app.scroll_to_msg_id = Some(mid);
                app.highlight_msg = Some((mid, std::time::Instant::now()));
            }
            if let Some((aid, cid)) = clicked {
                app.open_mobile_chat(aid, cid);
            }

            // Material 3 Long-Press Chat Action Bottom Sheet
            if let Some((sheet_aid, sheet_cid)) = app.mobile_chat_sheet {
                let fav_sheet_pos = fav_entries.iter().position(|&(ai, ci)| {
                    app.accounts[ai].id == sheet_aid && app.accounts[ai].chats[ci].id == sheet_cid
                });
                let snap = app
                    .accounts
                    .iter()
                    .find(|a| a.id == sheet_aid)
                    .and_then(|a| a.chats.iter().find(|c| c.id == sheet_cid))
                    .map(|c| {
                        (
                            c.display_name().to_owned(),
                            c.pinned,
                            c.favorite,
                            c.muted,
                            c.muted_until_secs,
                            c.archived,
                            c.unread_count,
                            c.folders.clone(),
                            c.read_receipt_mode,
                        )
                    });
                if let Some((
                    cname,
                    is_pinned,
                    is_favorite,
                    is_muted,
                    muted_until,
                    is_archived,
                    unread_n,
                    folders,
                    cur_receipt_mode,
                )) = snap
                {
                    let merged_accounts: Vec<(u64, u64, String, usize)> = if app
                        .mobile_inbox_account
                        .is_none()
                        && app.settings.merge_unified_contacts
                    {
                        app.accounts
                            .iter()
                            .find(|a| a.id == sheet_aid)
                            .and_then(|a| a.chats.iter().find(|c| c.id == sheet_cid))
                            .and_then(crate::search::normalized_contact_key)
                            .map(|key| {
                                app.accounts
                                    .iter()
                                    .filter(|a| a.enabled && !a.provider.is_web_app())
                                    .filter_map(|a| {
                                        a.chats
                                            .iter()
                                            .find(|c| {
                                                crate::search::normalized_contact_key(c)
                                                    .as_deref()
                                                    == Some(key.as_str())
                                            })
                                            .map(|c| {
                                                (a.id, c.id, a.name.clone(), c.unread_count)
                                            })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    let screen = ui.ctx().content_rect();
                    let scrim_resp = egui::Area::new(egui::Id::unique("mobile-chat-sheet-scrim"))
                        .order(egui::Order::Middle)
                        .fixed_pos(screen.min)
                        .show(ui.ctx(), |ui| {
                            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(0, 0, 0, 145),
                            );
                            resp
                        })
                        .inner;
                    if scrim_resp.clicked() {
                        app.mobile_chat_sheet = None;
                    }

                    let (_, safe_bottom) =
                        crate::android_bridge::safe_insets_dp(ui.ctx().pixels_per_point());
                    let sheet_w = (screen.width() - 16.0).min(460.0).max(200.0);
                    let mut close_sheet = false;
                    egui::Area::new(egui::Id::unique("mobile-chat-sheet-card"))
                        .order(egui::Order::Foreground)
                        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(safe_bottom + 8.0)))
                        .show(ui.ctx(), |ui| {
                            Frame::new()
                                .fill(palette.overlay)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(22))
                                .inner_margin(Margin::symmetric(16, 12))
                                .show(ui, |ui| {
                                    ui.set_width((sheet_w - 34.0).max(160.0));
                                    ui.vertical_centered(|ui| {
                                        let (hr, _) =
                                            ui.allocate_exact_size(vec2(38.0, 6.0), Sense::hover());
                                        ui.painter().rect_filled(
                                            egui::Rect::from_center_size(
                                                hr.center(),
                                                vec2(36.0, 4.0),
                                            ),
                                            CornerRadius::same(2),
                                            palette.outline_strong,
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let title_w = (sheet_w - 90.0).max(80.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(title_w, 0.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_max_width(title_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&cname)
                                                            .size(17.5)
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
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    Icon::Close,
                                                    36.0,
                                                    false,
                                                    "Close",
                                                )
                                                .clicked()
                                                {
                                                    close_sheet = true;
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(6.0);

                                    let sheet_btn = |ui: &mut Ui, label: &str, col: Color32| {
                                        ui.add_sized(
                                            vec2(ui.available_width(), 44.0),
                                            egui::Button::new(
                                                RichText::new(label).size(15.0).color(col),
                                            )
                                            .fill(palette.surface)
                                            .corner_radius(CornerRadius::same(12)),
                                        )
                                        .clicked()
                                    };

                                    if sheet_btn(
                                        ui,
                                        if is_pinned { "Unpin conversation" } else { "Pin conversation" },
                                        palette.text,
                                    ) {
                                        toggle_pin = Some((sheet_aid, sheet_cid));
                                        close_sheet = true;
                                    }
                                    ui.add_space(5.0);
                                    if sheet_btn(
                                        ui,
                                        if is_favorite {
                                            "Remove from favorites"
                                        } else {
                                            "Add to favorites"
                                        },
                                        if is_favorite { fav_gold } else { palette.text },
                                    ) {
                                        toggle_favorite = Some((sheet_aid, sheet_cid));
                                        close_sheet = true;
                                    }
                                    if is_favorite && fav_len > 1 {
                                        ui.add_space(5.0);
                                        ui.horizontal(|ui| {
                                            let can_left = fav_sheet_pos.is_some_and(|p| p > 0);
                                            let can_right =
                                                fav_sheet_pos.is_some_and(|p| p + 1 < fav_len);
                                            let half_w =
                                                ((ui.available_width() - 8.0) * 0.5).max(80.0);
                                            if ui
                                                .add_enabled(
                                                    can_left,
                                                    egui::Button::new(
                                                        RichText::new("Move left")
                                                            .size(14.0)
                                                            .color(palette.text),
                                                    )
                                                    .fill(palette.surface)
                                                    .corner_radius(CornerRadius::same(10))
                                                    .min_size(vec2(half_w, 38.0)),
                                                )
                                                .clicked()
                                            {
                                                move_favorite = Some((sheet_aid, sheet_cid, -1));
                                                close_sheet = true;
                                            }
                                            if ui
                                                .add_enabled(
                                                    can_right,
                                                    egui::Button::new(
                                                        RichText::new("Move right")
                                                            .size(14.0)
                                                            .color(palette.text),
                                                    )
                                                    .fill(palette.surface)
                                                    .corner_radius(CornerRadius::same(10))
                                                    .min_size(vec2(half_w, 38.0)),
                                                )
                                                .clicked()
                                            {
                                                move_favorite = Some((sheet_aid, sheet_cid, 1));
                                                close_sheet = true;
                                            }
                                        });
                                    }
                                    ui.add_space(5.0);
                                    if is_muted {
                                        let mute_lbl = if let Some(until) = muted_until {
                                            let rem_m =
                                                ((until - chrono::Utc::now().timestamp()) / 60).max(1);
                                            format!("Unmute notifications ({rem_m}m left)")
                                        } else {
                                            "Unmute notifications".to_owned()
                                        };
                                        if sheet_btn(ui, &mute_lbl, palette.text) {
                                            mute_action = Some((sheet_aid, sheet_cid, false, None));
                                            close_sheet = true;
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new("Mute notifications")
                                                .size(12.5)
                                                .color(palette.secondary),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for (lbl, dur) in [
                                                ("1 hour", Some(3600i64)),
                                                ("8 hours", Some(8 * 3600)),
                                                ("1 week", Some(7 * 24 * 3600)),
                                                ("Always", None),
                                            ] {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lbl)
                                                                .size(13.5)
                                                                .color(palette.text),
                                                        )
                                                        .min_size(vec2(72.0, 38.0))
                                                        .fill(palette.surface)
                                                        .corner_radius(CornerRadius::same(10)),
                                                    )
                                                    .clicked()
                                                {
                                                    mute_action =
                                                        Some((sheet_aid, sheet_cid, true, dur));
                                                    close_sheet = true;
                                                }
                                            }
                                        });
                                    }
                                    if !custom_folders_menu.is_empty() {
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new("Folders")
                                                .size(12.5)
                                                .color(palette.secondary),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for f in &custom_folders_menu {
                                                let has = folders.iter().any(|rf| rf == f);
                                                let lbl = if has {
                                                    format!("* {f}")
                                                } else {
                                                    f.clone()
                                                };
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lbl).size(13.5).color(
                                                                if has {
                                                                    palette.on_accent
                                                                } else {
                                                                    palette.text
                                                                },
                                                            ),
                                                        )
                                                        .min_size(vec2(72.0, 38.0))
                                                        .fill(if has {
                                                            palette.accent
                                                        } else {
                                                            palette.surface
                                                        })
                                                        .corner_radius(CornerRadius::same(10)),
                                                    )
                                                    .clicked()
                                                {
                                                    toggle_folder =
                                                        Some((sheet_aid, sheet_cid, f.clone()));
                                                    close_sheet = true;
                                                }
                                            }
                                        });
                                    }
                                    ui.add_space(5.0);
                                    ui.label(
                                        RichText::new("Read ticks sent to this chat")
                                            .size(12.5)
                                            .color(palette.secondary),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        use crate::model::ReadReceiptMode;
                                        for (mode, lbl) in [
                                            (ReadReceiptMode::Default, "Default"),
                                            (ReadReceiptMode::AlwaysSend, "Blue ticks"),
                                            (ReadReceiptMode::NeverSend, "Gray only"),
                                        ] {
                                            let active = cur_receipt_mode == mode;
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lbl).size(13.5).color(
                                                            if active {
                                                                palette.on_accent
                                                            } else {
                                                                palette.text
                                                            },
                                                        ),
                                                    )
                                                    .min_size(vec2(84.0, 38.0))
                                                    .fill(if active {
                                                        palette.accent
                                                    } else {
                                                        palette.surface
                                                    })
                                                    .corner_radius(CornerRadius::same(10)),
                                                )
                                                .clicked()
                                            {
                                                set_receipt_mode =
                                                    Some((sheet_aid, sheet_cid, mode));
                                                close_sheet = true;
                                            }
                                        }
                                    });
                                    ui.label(
                                        RichText::new("You still see their colored ticks even when set to Gray only.")
                                            .size(11.2)
                                            .color(palette.dim),
                                    );
                                    ui.add_space(5.0);
                                    if sheet_btn(
                                        ui,
                                        if unread_n > 0 { "Mark as read" } else { "Mark as unread" },
                                        palette.text,
                                    ) {
                                        toggle_unread = Some((sheet_aid, sheet_cid));
                                        close_sheet = true;
                                    }
                                    ui.add_space(5.0);
                                    if sheet_btn(
                                        ui,
                                        if is_archived {
                                            "Unarchive conversation"
                                        } else {
                                            "Archive conversation"
                                        },
                                        palette.warning,
                                    ) {
                                        toggle_archive = Some((sheet_aid, sheet_cid));
                                        close_sheet = true;
                                    }
                                    if merged_accounts.len() > 1 {
                                        ui.add_space(6.0);
                                        for &(ma_id, mc_id, ref ma_name, ma_unread) in
                                            &merged_accounts
                                        {
                                            let lbl = if ma_unread > 0 {
                                                format!("Open in {ma_name} ({ma_unread} unread)")
                                            } else {
                                                format!("Open in {ma_name}")
                                            };
                                            if sheet_btn(ui, &lbl, palette.accent) {
                                                clicked = Some((ma_id, mc_id));
                                                close_sheet = true;
                                            }
                                            ui.add_space(4.0);
                                        }
                                    }
                                });
                        });
                    if close_sheet {
                        app.mobile_chat_sheet = None;
                    }
                } else {
                    app.mobile_chat_sheet = None;
                }
            }

            if let Some((aid, cid)) = toggle_pin {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.pinned = !c.pinned;
                    app.dirty = true;
                }
            }
            if let Some((aid, cid)) = toggle_favorite {
                app.toggle_chat_favorite(aid, cid);
            }
            if let Some((aid, cid, delta)) = move_favorite {
                app.move_favorite_chat(aid, cid, delta, app.mobile_inbox_account);
            }
            if let Some((aid, cid, should_mute, dur)) = mute_action {
                if should_mute {
                    app.mute_chat_for_account(aid, cid, dur);
                } else {
                    app.unmute_chat_for_account(aid, cid);
                }
            }
            if let Some((aid, cid, folder)) = toggle_folder {
                app.toggle_chat_folder_for_account(aid, cid, &folder);
            }
            if let Some((aid, cid, mode)) = set_receipt_mode {
                app.set_chat_read_receipt_mode(aid, cid, mode);
            }
            if let Some((aid, cid)) = toggle_unread {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.unread_count = if c.unread_count > 0 { 0 } else { 1 };
                    app.dirty = true;
                }
            }
            if let Some((aid, cid)) = toggle_archive {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.archived = !c.archived;
                    app.dirty = true;
                }
            }
        });

    // Floating Compose FAB above the bottom nav bar (Material 3 Rounded Square FAB)
    if !is_mobile_modal_blocking(app) {
        let (_, safe_bottom) = crate::android_bridge::safe_insets_dp(ui.ctx().pixels_per_point());
        egui::Area::new(egui::Id::unique("mobile-compose-fab"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -(84.0 + safe_bottom)))
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect_filled(
                    rect.translate(vec2(0.0, 2.0)),
                    CornerRadius::same(16),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                );
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(16), palette.accent);
                paint_icon(
                    ui.painter(),
                    rect.shrink(15.0),
                    Icon::Compose,
                    palette.on_accent,
                );
                if resp.on_hover_text("Contacts & New Chat").clicked() {
                    app.phone_dialog_tab = 0;
                    app.phone_dialog.open = true;
                }
            });
    }
}

/// Full-screen mobile Starred Messages screen.
pub fn show_starred(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    struct StarRow {
        acc_id: u64,
        chat_id: u64,
        msg_id: u64,
        acc_name: String,
        chat_name: String,
        sender: String,
        ts: String,
        body: String,
    }

    let q = app.starred_query.trim().to_lowercase();
    let mut items: Vec<StarRow> = Vec::new();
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
                    && !chat.display_name().to_lowercase().contains(&q)
                    && !chat.name.to_lowercase().contains(&q)
                    && !m.sender.to_lowercase().contains(&q)
                {
                    continue;
                }
                items.push(StarRow {
                    acc_id: acc.id,
                    chat_id: chat.id,
                    msg_id: m.id,
                    acc_name: acc.name.clone(),
                    chat_name: chat.display_name().to_owned(),
                    sender: m.sender.clone(),
                    ts: m.timestamp.clone(),
                    body: text,
                });
            }
        }
    }

    let mut open_msg: Option<(u64, u64, u64)> = None;
    let mut unstar: Option<(u64, u64, u64)> = None;

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| {
            ui.label(
                RichText::new("Starred Messages")
                    .size(21.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(8.0);
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut app.starred_query)
                            .frame(Frame::NONE)
                            .hint_text("Search starred messages…")
                            .desired_width(ui.available_width()),
                    );
                });
            ui.add_space(10.0);

            if items.is_empty() {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No starred messages")
                            .size(15.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.label(
                        RichText::new("Long-press any message and tap Star to keep it handy here.")
                            .size(12.5)
                            .color(palette.secondary),
                    );
                });
            } else {
                ScrollArea::vertical()
                    .id_salt("mobile-starred-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_max_width(avail_w);
                        for it in &items {
                            let card = Frame::new()
                                .fill(palette.panel)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width((avail_w - 26.0).max(100.0));
                                    ui.horizontal(|ui| {
                                        ui.scope(|ui| {
                                            ui.set_max_width((avail_w - 104.0).max(60.0));
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "{} in {}",
                                                        it.sender, it.chat_name
                                                    ))
                                                    .size(13.0)
                                                    .strong()
                                                    .color(palette.text),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(
                                                        RichText::new("Unstar")
                                                            .size(11.0)
                                                            .color(palette.secondary),
                                                    )
                                                    .clicked()
                                                {
                                                    unstar =
                                                        Some((it.acc_id, it.chat_id, it.msg_id));
                                                }
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!("{} · {}", it.acc_name, it.ts))
                                            .size(11.0)
                                            .color(palette.accent),
                                    );
                                    ui.add_space(4.0);
                                    let pw = (ui.available_width() - 4.0).max(140.0);
                                    let (pr, _) =
                                        ui.allocate_exact_size(vec2(pw, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        pw,
                                        &it.body,
                                        FontId::proportional(13.0),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if card.clicked() {
                                open_msg = Some((it.acc_id, it.chat_id, it.msg_id));
                            }
                            ui.add_space(8.0);
                        }
                    });
            }
        });

    if let Some((aid, cid, mid)) = unstar {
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
    if let Some((aid, cid, mid)) = open_msg {
        app.open_mobile_chat(aid, cid);
        app.scroll_to_msg_id = Some(mid);
        app.highlight_msg = Some((mid, std::time::Instant::now()));
    }
}

/// Full-screen Beeper-style Networks / Isolated Accounts manager for mobile.
pub fn show_networks(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut open_acc: Option<(u64, AccountProvider)> = None;
    let mut link_acc: Option<u64> = None;
    let mut edit_acc: Option<u64> = None;
    let mut changed = false;

    let teams_statuses: std::collections::HashMap<u64, crate::teams::TeamsStatus> = app
        .accounts
        .iter()
        .filter(|a| a.provider.is_web_app())
        .map(|a| (a.id, app.teams_status(a.id)))
        .collect();
    let link_statuses = app.link_statuses.clone();

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| {
            let hdr_text_w = (ui.available_width() - 88.0).max(140.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(hdr_text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(hdr_text_w);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Networks")
                                .size(21.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("Local on-device sessions · No relay servers")
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Add")
                                    .size(13.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(10)),
                        )
                        .clicked()
                    {
                        app.open_new_account_modal();
                    }
                });
            });

            ui.add_space(12.0);
            ScrollArea::vertical()
                .id_salt("mobile-networks-list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_max_width(avail_w);
                    for acc in &mut app.accounts {
                        let unread = acc.unread_total();
                        let col = acc.color();
                        let status_text = if acc.provider.is_web_app() {
                            teams_statuses
                                .get(&acc.id)
                                .map(|s| s.label().to_owned())
                                .unwrap_or_else(|| "Web App".to_owned())
                        } else {
                            link_statuses
                                .get(&acc.id)
                                .map(|s| s.label().to_owned())
                                .unwrap_or_else(|| "Offline".to_owned())
                        };

                        let card_inner_w = (avail_w - 28.0).max(160.0);
                        Frame::new()
                            .fill(palette.panel)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(card_inner_w);
                                ui.set_max_width(card_inner_w);
                                ui.horizontal(|ui| {
                                    let (ar, _) =
                                        ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                                    paint_provider_badge(
                                        ui.painter(),
                                        ar.center(),
                                        17.5,
                                        acc.provider,
                                        col,
                                        acc.enabled,
                                    );
                                    ui.add_space(6.0);
                                    let mid_w = (avail_w - 110.0).max(120.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(mid_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_max_width(mid_w);
                                            ui.style_mut().wrap_mode =
                                                Some(egui::TextWrapMode::Wrap);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&acc.name)
                                                    .size(15.5)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {status_text}",
                                                    acc.provider.label()
                                                ))
                                                .size(12.0)
                                                .color(palette.secondary),
                                            );
                                        },
                                    );
                                    if unread > 0 && acc.enabled {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                Frame::new()
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(10))
                                                    .inner_margin(Margin::symmetric(8, 3))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(format!("{unread}"))
                                                                .size(11.5)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                        );
                                                    });
                                            },
                                        );
                                    }
                                });

                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("Enabled")
                                            .size(12.5)
                                            .color(palette.secondary),
                                    );
                                    if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                        changed = true;
                                    }
                                    ui.add_space(12.0);
                                    ui.label(
                                        RichText::new("Mute").size(12.5).color(palette.secondary),
                                    );
                                    if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                        changed = true;
                                    }
                                });

                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                    if ui
                                        .add_enabled(
                                            acc.enabled,
                                            egui::Button::new(
                                                RichText::new("Open").size(12.5).strong().color(
                                                    if acc.enabled {
                                                        palette.on_accent
                                                    } else {
                                                        palette.dim
                                                    },
                                                ),
                                            )
                                            .fill(if acc.enabled {
                                                palette.accent
                                            } else {
                                                palette.surface
                                            })
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        open_acc = Some((acc.id, acc.provider));
                                    }
                                    if !acc.provider.is_web_app()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Link / Reconnect")
                                                        .size(12.5)
                                                        .color(palette.text),
                                                )
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(8)),
                                            )
                                            .clicked()
                                    {
                                        link_acc = Some(acc.id);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Edit")
                                                    .size(12.5)
                                                    .color(palette.secondary),
                                            )
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        edit_acc = Some(acc.id);
                                    }
                                });
                            });
                        ui.add_space(10.0);
                    }
                });
        });

    if changed {
        app.dirty = true;
    }
    if let Some((aid, _prov)) = open_acc {
        app.mobile_inbox_account = Some(aid);
        app.select_account(aid);
        app.mobile_tab = MobileTab::Inbox;
        app.mobile_show_conversation = false;
    }
    if let Some(aid) = link_acc {
        app.start_live_connect(aid, true);
    }
    if let Some(aid) = edit_acc {
        app.open_edit_account_modal(aid);
    }
}
