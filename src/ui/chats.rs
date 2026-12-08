use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{ChatFilter, DeliveryStatus};
use crate::theme::{
    Icon, Palette, click_ripple, icon_button, lerp_color, paint_avatar, paint_icon, pill_chip,
};

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    egui::Panel::left("chats-sidebar")
        .resizable(true)
        .default_size(276.0)
        .size_range(235.0..=390.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [panel_rect.right_top(), panel_rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );
            show_contents(app, ui, palette);
        });
}

fn show_contents(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let unified = app.settings.unified_chat;
    let active_is_webapp = app
        .active_account()
        .is_some_and(|a| a.provider.is_web_app());

    // Compact header (Chats / Unified + connection badge & actions)
    Frame::new()
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let title = if app.chat_filter == ChatFilter::Starred {
                    "Starred"
                } else if unified {
                    "Unified"
                } else {
                    "Chats"
                };
                ui.label(RichText::new(title).size(19.0).strong().color(palette.text));

                // Subtle live connection badge / one-click QR link pill
                let active_id = app.active_account_id;
                let (pill_text, pill_col, pill_bg) = if unified {
                    let live_cnt = app
                        .accounts
                        .iter()
                        .filter(|a| {
                            a.enabled
                                && !a.provider.is_web_app()
                                && app.link_status(a.id).is_connected()
                        })
                        .count();
                    if live_cnt > 0 {
                        (
                            format!("{live_cnt} Live"),
                            palette.accent,
                            palette.accent_dim,
                        )
                    } else {
                        ("All Chats".to_owned(), palette.secondary, palette.surface)
                    }
                } else {
                    let link_status = app.link_status(active_id);
                    let sync_pct = app.sync_progress.get(&active_id).copied();
                    match (&link_status, sync_pct) {
                        (crate::live::LiveLinkStatus::Connected { .. }, Some(pct)) => {
                            (format!("Sync {pct}%"), palette.accent, palette.accent_dim)
                        }
                        (crate::live::LiveLinkStatus::Connected { .. }, None) => {
                            ("Live".to_owned(), palette.accent, palette.accent_dim)
                        }
                        (crate::live::LiveLinkStatus::Connecting, _)
                        | (crate::live::LiveLinkStatus::RequestingPairCode { .. }, _)
                        | (crate::live::LiveLinkStatus::Paired { .. }, _) => (
                            link_status.label().to_owned(),
                            palette.warning,
                            palette.surface,
                        ),
                        (crate::live::LiveLinkStatus::QrCode(_), _)
                        | (crate::live::LiveLinkStatus::PairCode { .. }, _) => {
                            ("Link QR".to_owned(), palette.accent, palette.accent_dim)
                        }
                        (crate::live::LiveLinkStatus::Disconnected(_), _) => {
                            ("Reconnecting".to_owned(), palette.warning, palette.surface)
                        }
                        _ => ("Link Live".to_owned(), palette.secondary, palette.surface),
                    }
                };
                ui.add_space(4.0);
                let link_btn = ui
                    .add(
                        egui::Button::new(RichText::new(pill_text).size(10.5).color(pill_col))
                            .fill(pill_bg)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(10)),
                    )
                    .on_hover_text(if unified {
                        "Manage all connected accounts"
                    } else {
                        "Link or manage live WhatsApp connection for this account"
                    });
                if link_btn.clicked() {
                    if unified {
                        app.set_view(crate::model::MainView::AccountsGrid);
                    } else {
                        let link_status = app.link_status(active_id);
                        if matches!(
                            link_status,
                            crate::live::LiveLinkStatus::Offline
                                | crate::live::LiveLinkStatus::LoggedOut
                                | crate::live::LiveLinkStatus::Error(_)
                        ) {
                            app.start_live_connect(active_id, true);
                        } else {
                            app.link_modal_account_id = Some(active_id);
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_button(
                        ui,
                        palette,
                        Icon::Compose,
                        24.0,
                        false,
                        "Contacts & New Chat (Ctrl+M)",
                    )
                    .clicked()
                    {
                        app.phone_dialog_tab = 0;
                        app.phone_dialog.open = true;
                    }
                    let connected_wa_ids: Vec<u64> = if unified {
                        app.accounts
                            .iter()
                            .filter(|a| {
                                a.enabled
                                    && !a.provider.is_web_app()
                                    && app.link_status(a.id).is_connected()
                            })
                            .map(|a| a.id)
                            .collect()
                    } else if app.link_status(active_id).is_connected() {
                        vec![active_id]
                    } else {
                        Vec::new()
                    };
                    if !connected_wa_ids.is_empty() {
                        let any_syncing = connected_wa_ids
                            .iter()
                            .any(|id| app.contacts_sync_inflight.contains(id));
                        if icon_button(
                            ui,
                            palette,
                            Icon::Refresh,
                            24.0,
                            any_syncing,
                            "Sync all contacts & full message history from phone",
                        )
                        .clicked()
                        {
                            for (idx, id) in connected_wa_ids.into_iter().enumerate() {
                                app.start_full_phone_sync(id, idx == 0);
                            }
                        }
                    }
                    if icon_button(
                        ui,
                        palette,
                        Icon::Users,
                        24.0,
                        false,
                        "Create a new WhatsApp group",
                    )
                    .clicked()
                    {
                        app.new_group_modal_open = true;
                    }
                    if icon_button(
                        ui,
                        palette,
                        Icon::Pin,
                        24.0,
                        false,
                        "Saved Messages (Note to Self)",
                    )
                    .clicked()
                    {
                        app.open_or_create_saved_messages();
                    }
                    if icon_button(
                        ui,
                        palette,
                        Icon::SidebarToggle,
                        24.0,
                        false,
                        "Hide chat list",
                    )
                    .clicked()
                    {
                        app.settings.show_chat_sidebar = false;
                        app.dirty = true;
                    }
                    let sched_cnt = app.scheduled_messages.len() + app.reminders.len();
                    if sched_cnt > 0
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("⏰ {sched_cnt}"))
                                        .size(10.0)
                                        .strong()
                                        .color(palette.accent),
                                )
                                .fill(palette.accent_dim)
                                .stroke(Stroke::new(1.0, palette.accent))
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .on_hover_text("Scheduled messages & reminders")
                            .clicked()
                    {
                        app.scheduled_modal_open = true;
                    }
                });
            });

            // Beeper-style Integrated Account Switcher pills (All Unified + per-account + Web Apps)
            let enabled_acc_cnt = app.accounts.iter().filter(|a| a.enabled).count();
            if enabled_acc_cnt > 1 || app.settings.integrated_account_selector {
                ui.add_space(6.0);
                ScrollArea::horizontal()
                    .id_salt("integrated-acc-selector")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let all_unread: usize = app
                                .accounts
                                .iter()
                                .filter(|a| a.enabled && !a.provider.is_web_app())
                                .map(|a| a.unread_total())
                                .sum();
                            if pill_chip(
                                ui,
                                palette,
                                "All",
                                Some(all_unread),
                                unified && !active_is_webapp,
                            )
                            .clicked()
                            {
                                app.open_unified_inbox();
                            }
                            let list: Vec<(u64, String, Color32, bool, usize)> = app
                                .accounts
                                .iter()
                                .filter(|a| a.enabled)
                                .map(|a| {
                                    let is_web = a.provider.is_web_app();
                                    let unread = if is_web {
                                        app.teams.unread_count(a.id)
                                    } else {
                                        a.unread_total()
                                    };
                                    (a.id, a.name.clone(), a.color(), is_web, unread)
                                })
                                .collect();
                            let mut switch_to_wa: Option<u64> = None;
                            let mut switch_to_web: Option<u64> = None;
                            for (id, name, col, is_web, unread) in list {
                                let active = if is_web {
                                    app.active_account_id == id
                                } else {
                                    !unified && app.active_account_id == id
                                };
                                let pill_label = format!("  {name}");
                                let resp = pill_chip(ui, palette, &pill_label, Some(unread), active);
                                ui.painter().circle_filled(
                                    pos2(resp.rect.left() + 10.0, resp.rect.center().y),
                                    2.5,
                                    col,
                                );
                                if resp.clicked() {
                                    if is_web {
                                        switch_to_web = Some(id);
                                    } else {
                                        switch_to_wa = Some(id);
                                    }
                                }
                            }
                            if let Some(id) = switch_to_wa {
                                app.set_unified_chat(false);
                                app.select_account(id);
                            }
                            if let Some(id) = switch_to_web {
                                app.select_account(id);
                            }
                        });
                    });
            }

            ui.add_space(8.0);

            // Compact ZapFast Pill Search Bar (picture-2.png)
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ic_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        paint_icon(ui.painter(), ic_rect, Icon::Search, palette.dim);
                        ui.add_space(3.0);
                        let is_empty = app.chat_search.is_empty();
                        ui.add(
                            TextEdit::singleline(&mut app.chat_search)
                                .frame(Frame::NONE)
                                .hint_text(RichText::new("Search").size(13.0).color(palette.dim))
                                .desired_width(
                                    (ui.available_width() - if is_empty { 52.0 } else { 20.0 })
                                        .max(60.0),
                                ),
                        );
                        if !is_empty {
                            let (clr_r, clr_resp) =
                                ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
                            paint_icon(ui.painter(), clr_r, Icon::Close, palette.secondary);
                            if clr_resp.clicked() {
                                app.chat_search.clear();
                            }
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Ctrl+K").size(9.8).color(palette.dim),
                                )
                                .fill(palette.panel)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .on_hover_text("Open Global Search across all accounts (Ctrl+K)")
                            .clicked()
                        {
                            app.quick_switcher_open = true;
                            app.quick_switcher_query.clear();
                            app.quick_switcher_selected = 0;
                            app.quick_switcher_tab = 0;
                        }
                    });
                });

            ui.add_space(8.0);

            let has_wa_session = app.accounts.iter().any(|a| {
                a.enabled
                    && !a.provider.is_web_app()
                    && (app.link_status(a.id).is_connected() || !a.chats.is_empty())
            });
            if has_wa_session
                && !app.settings.run_in_background
                && !app.settings.bg_permission_dismissed
                && app.screenshot_path.is_none()
            {
                let mut enable_bg = false;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 22.0).max(150.0));
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            RichText::new("Receive messages in background?")
                                .size(12.5)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new(
                                "Allow OnyxHub to stay connected and start on login so messages arrive before you open it.",
                            )
                            .size(11.2)
                            .color(palette.secondary),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Allow")
                                            .size(11.5)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                enable_bg = true;
                            }
                            if ui.small_button("Not Now").clicked() {
                                app.settings.bg_permission_dismissed = true;
                                app.dirty = true;
                            }
                        });
                    });
                if enable_bg {
                    app.set_run_in_background(true);
                }
                ui.add_space(6.0);
            }

            // Collect scoped non-web-app accounts for Unified vs single-account sidebar counts
            let scoped_accounts: Vec<&crate::model::Account> = if unified {
                app.accounts
                    .iter()
                    .filter(|a| {
                        a.enabled
                            && !a.provider.is_web_app()
                            && !matches!(
                                app.link_status(a.id),
                                crate::live::LiveLinkStatus::LoggedOut
                            )
                    })
                    .collect()
            } else {
                app.active_account()
                    .filter(|_| {
                        !matches!(
                            app.link_status(app.active_account_id),
                            crate::live::LiveLinkStatus::LoggedOut
                        )
                    })
                    .into_iter()
                    .collect()
            };

            let (mut unread_n, mut priv_n, mut fav_n, mut grp_n, mut drafts_n, mut arch_n) =
                (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
            for a in &scoped_accounts {
                for c in &a.chats {
                    if c.archived {
                        arch_n += 1;
                    } else {
                        if c.unread_count > 0 {
                            unread_n += 1;
                        }
                        if !c.is_group {
                            priv_n += 1;
                        } else {
                            grp_n += 1;
                        }
                        if c.favorite {
                            fav_n += 1;
                        }
                        if !c.draft.trim().is_empty() {
                            drafts_n += 1;
                        }
                    }
                }
            }

            let custom_folders_snap: Vec<(String, usize)> = app
                .settings
                .custom_folders
                .iter()
                .map(|f| {
                    let cnt: usize = scoped_accounts
                        .iter()
                        .flat_map(|a| a.chats.iter())
                        .filter(|c| !c.archived && c.folders.iter().any(|cf| cf == f))
                        .count();
                    (f.clone(), cnt)
                })
                .collect();
            let mut delete_folder: Option<String> = None;

            ScrollArea::horizontal()
                .id_salt("chat-filter-chips")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let chips = [
                            (ChatFilter::All, None),
                            (ChatFilter::Unread, Some(unread_n)),
                            (ChatFilter::Private, Some(priv_n)),
                            (ChatFilter::Favorites, Some(fav_n)),
                            (ChatFilter::Groups, Some(grp_n)),
                            (ChatFilter::Drafts, Some(drafts_n)),
                            (ChatFilter::Archived, Some(arch_n)),
                        ];
                        for (filter, cnt) in chips {
                            let active =
                                app.active_custom_folder.is_none() && app.chat_filter == filter;
                            if pill_chip(ui, palette, filter.label(), cnt, active).clicked() {
                                app.chat_filter = filter;
                                app.active_custom_folder = None;
                            }
                        }
                        for (fname, cnt) in &custom_folders_snap {
                            let active =
                                app.active_custom_folder.as_deref() == Some(fname.as_str());
                            let resp = pill_chip(ui, palette, fname, Some(*cnt), active);
                            if resp.clicked() {
                                app.active_custom_folder =
                                    if active { None } else { Some(fname.clone()) };
                            }
                            resp.context_menu(|ui| {
                                if ui
                                    .button(RichText::new("Delete folder").color(palette.danger))
                                    .clicked()
                                {
                                    delete_folder = Some(fname.clone());
                                    ui.close();
                                }
                            });
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Folder").size(11.0).color(palette.accent),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(12)),
                            )
                            .on_hover_text("Create a custom chat folder tab")
                            .clicked()
                        {
                            app.folder_creator_open = !app.folder_creator_open;
                        }
                    });
                });
            if let Some(df) = delete_folder {
                app.delete_custom_folder(&df);
            }
            if app.chat_filter == ChatFilter::Unread && unread_n > 0 {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Mark all read")
                                    .size(11.0)
                                    .strong()
                                    .color(palette.accent),
                            )
                            .fill(palette.accent_dim)
                            .stroke(Stroke::new(1.0, palette.accent))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        if unified {
                            app.mark_all_chats_read_all_accounts();
                        } else {
                            app.mark_all_chats_read_active_account();
                        }
                    }
                });
            }
            if app.folder_creator_open {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let r = ui.add(
                        TextEdit::singleline(&mut app.new_folder_input)
                            .desired_width((ui.available_width() - 56.0).max(90.0))
                            .hint_text("Folder name (e.g. Clients)…"),
                    );
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Add")
                                    .size(11.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(7)),
                        )
                        .clicked()
                        || enter
                    {
                        let name = app.new_folder_input.clone();
                        app.create_custom_folder(&name);
                    }
                });
            }
        });

    // Compact Dense Chat Rows
    let mut clicked_chat: Option<(u64, u64)> = None;
    let mut toggle_pin: Option<(u64, u64)> = None;
    let mut toggle_favorite: Option<(u64, u64)> = None;
    let mut move_favorite: Option<(u64, u64, isize)> = None;
    let mut reorder_favorite: Option<(u64, u64, usize)> = None;
    let mut mute_action: Option<(u64, u64, bool, Option<i64>)> = None;
    let mut toggle_archive: Option<(u64, u64)> = None;
    let mut toggle_unread: Option<(u64, u64)> = None;
    let mut toggle_folder: Option<(u64, u64, String)> = None;
    let mut open_split_chat: Option<(u64, u64)> = None;
    let mut set_receipt_mode: Option<(u64, u64, crate::model::ReadReceiptMode)> = None;

    let query = app.chat_search.trim().to_lowercase();
    let active_chat_id = app.active_account().and_then(|a| a.active_chat_id);
    let active_folder = app.active_custom_folder.clone();
    let custom_folders = app.settings.custom_folders.clone();

    let is_logged_out = !unified
        && matches!(
            app.link_status(app.active_account_id),
            crate::live::LiveLinkStatus::LoggedOut
        );

    let parsed_q = crate::search::parse_query(&app.chat_search);
    let mut msg_hits: Vec<(u64, u64, u64, String, String, String)> = Vec::new();
    if !is_logged_out
        && query.chars().count() >= 2
        && crate::search::is_active(&parsed_q, crate::search::SearchFilterKind::All)
    {
        'chat_search_loop: for acc in &app.accounts {
            let include_acc = if unified {
                acc.enabled
                    && !acc.provider.is_web_app()
                    && !matches!(
                        app.link_status(acc.id),
                        crate::live::LiveLinkStatus::LoggedOut
                    )
            } else {
                acc.id == app.active_account_id
            };
            if !include_acc {
                continue;
            }
            for c in &acc.chats {
                let mut per_chat_hits = 0usize;
                for m in c.messages.iter().rev() {
                    if crate::search::message_matches(
                        m,
                        &parsed_q,
                        crate::search::SearchFilterKind::All,
                    ) {
                        let snippet: String = if !m.body.trim().is_empty() {
                            m.body.replace('\n', " ").chars().take(54).collect()
                        } else if let Some(att) = &m.attachment {
                            format!("File: {}", att.filename)
                        } else if m.voice_note.is_some() {
                            m.voice_transcript
                                .as_deref()
                                .filter(|t| !t.trim().is_empty())
                                .map(|t| {
                                    format!("Voice: {}", t.chars().take(44).collect::<String>())
                                })
                                .unwrap_or_else(|| "Voice message".to_owned())
                        } else if let Some(p) = &m.poll {
                            format!("Poll: {}", p.question)
                        } else if let Some(loc) = &m.location {
                            format!("Location: {}", loc.name.as_deref().unwrap_or("Shared pin"))
                        } else if let Some(cap) = &m.media_caption {
                            cap.clone()
                        } else {
                            "Media message".to_owned()
                        };
                        msg_hits.push((
                            acc.id,
                            c.id,
                            m.id,
                            c.display_name().to_owned(),
                            m.timestamp.clone(),
                            snippet,
                        ));
                        per_chat_hits += 1;
                        if msg_hits.len() >= 12 {
                            break 'chat_search_loop;
                        }
                        if per_chat_hits >= 4 {
                            break;
                        }
                    }
                }
            }
        }
    }
    let mut jump_msg_hit: Option<(u64, u64, u64)> = None;

    let mut rows: Vec<(usize, usize, bool, i64)> = Vec::new();
    let mut fav_entries: Vec<(usize, usize)> = Vec::new();
    if !is_logged_out {
        for (acc_idx, acc) in app.accounts.iter().enumerate() {
            let include_acc = if unified {
                acc.enabled
                    && !acc.provider.is_web_app()
                    && !matches!(
                        app.link_status(acc.id),
                        crate::live::LiveLinkStatus::LoggedOut
                    )
            } else {
                acc.id == app.active_account_id
            };
            if !include_acc {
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
                        ChatFilter::Starred => c.messages.iter().any(|m| m.starred),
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
    let rows: Vec<crate::search::UnifiedChatRow> = if unified && app.settings.merge_unified_contacts
    {
        crate::search::merge_unified_chat_rows(&app.accounts, rows)
    } else {
        rows.into_iter()
            .map(|(acc_idx, chat_idx, pinned, last_ts)| {
                let (total_unread, target) = app
                    .accounts
                    .get(acc_idx)
                    .and_then(|a| {
                        a.chats
                            .get(chat_idx)
                            .map(|c| (c.unread_count, (a.id, c.id)))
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

    let contact_hits: Vec<crate::app::SyncedContactEntry> =
        if !is_logged_out && query.chars().count() >= 2 {
            let excluded: std::collections::HashSet<(u64, u64)> = rows
                .iter()
                .flat_map(|r| r.merged_targets.iter().copied())
                .collect();
            crate::app::search_synced_contacts(
                &app.accounts,
                (!unified).then_some(app.active_account_id),
                &query,
                &excluded,
                12,
            )
        } else {
            Vec::new()
        };
    let mut picked_contact_hit: Option<(u64, String, String)> = None;

    let multi_wa = app
        .accounts
        .iter()
        .filter(|a| a.enabled && !a.provider.is_web_app())
        .count()
        > 1;
    let mut add_fav_candidates: Vec<(u64, u64, String)> = Vec::new();
    for r in &rows {
        let acc = &app.accounts[r.acc_idx];
        let c = &acc.chats[r.chat_idx];
        if !c.archived && !c.favorite {
            let lbl = if unified && multi_wa {
                format!("{} · {}", c.display_name(), acc.name)
            } else {
                c.display_name().to_owned()
            };
            add_fav_candidates.push((acc.id, c.id, lbl));
            if add_fav_candidates.len() >= 15 {
                break;
            }
        }
    }

    let mut selected_row_rect: Option<egui::Rect> = None;
    let mut missing_avatars: Vec<String> = Vec::new();

    if !is_logged_out
        && query.is_empty()
        && active_folder.is_none()
        && !matches!(app.chat_filter, ChatFilter::Archived | ChatFilter::Favorites)
        && (!fav_entries.is_empty() || !rows.is_empty())
    {
        let privacy_blur = app.settings.privacy_blur;
        let fav_gold = Color32::from_rgb(0xf5, 0xb8, 0x3d);
        let fav_len = fav_entries.len();
        let mut drag_fav = app.dragging_favorite;
        let mut drag_fav_start_x = app.dragging_favorite_start_x;
        let accounts = &app.accounts;
        let avatar_textures = &app.avatar_textures;
        Frame::new()
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    let (sr, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
                    paint_icon(ui.painter(), sr, Icon::Star, fav_gold);
                    ui.label(
                        RichText::new("Favorites")
                            .size(10.5)
                            .strong()
                            .color(palette.secondary),
                    );
                    if fav_len > 0 {
                        ui.label(
                            RichText::new(fav_len.to_string())
                                .size(10.0)
                                .color(palette.dim),
                        );
                    } else {
                        ui.label(
                            RichText::new("Pin top chats")
                                .size(10.0)
                                .color(palette.dim),
                        );
                    }
                    if !add_fav_candidates.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button(
                                RichText::new("+ Add").size(10.2).color(palette.accent),
                                |ui| {
                                    render_add_favorite_menu(
                                        ui,
                                        &add_fav_candidates,
                                        &mut toggle_favorite,
                                    );
                                },
                            );
                        });
                    }
                });
                if !fav_entries.is_empty() {
                    let mut slot_rects: Vec<egui::Rect> = Vec::with_capacity(fav_len);
                    let mut drag_visual: Option<(usize, u64, u64)> = None;
                    ScrollArea::horizontal()
                        .id_salt("desktop-favorites-bar")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for (fav_idx, &(acc_idx, chat_idx)) in
                                    fav_entries.iter().enumerate()
                                {
                                    let acc = &accounts[acc_idx];
                                    let c = &acc.chats[chat_idx];
                                    let selected = !active_is_webapp
                                        && active_chat_id.is_some_and(|cid| {
                                            acc.id == app.active_account_id && cid == c.id
                                        });
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(56.0, 68.0),
                                        Sense::click_and_drag(),
                                    );
                                    slot_rects.push(rect);

                                    if resp.drag_started() {
                                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                                            drag_fav_start_x = p.x;
                                        }
                                    }
                                    if resp.dragged() && fav_len > 1 {
                                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                                            if drag_fav == Some((acc.id, c.id))
                                                || (p.x - drag_fav_start_x).abs() >= 6.0
                                            {
                                                drag_fav = Some((acc.id, c.id));
                                            }
                                        }
                                    }
                                    let is_dragged = drag_fav == Some((acc.id, c.id));
                                    if is_dragged {
                                        drag_visual = Some((fav_idx, acc.id, c.id));
                                        ui.painter().rect_filled(
                                            rect.shrink(2.0),
                                            CornerRadius::same(10),
                                            Color32::from_rgba_unmultiplied(
                                                palette.surface.r(),
                                                palette.surface.g(),
                                                palette.surface.b(),
                                                90,
                                            ),
                                        );
                                        ui.painter().rect_stroke(
                                            rect.shrink(2.0),
                                            CornerRadius::same(10),
                                            Stroke::new(1.0, palette.accent),
                                            egui::StrokeKind::Inside,
                                        );
                                    } else if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(10),
                                            palette.surface_active,
                                        );
                                    } else if resp.hovered() && drag_fav.is_none() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(10),
                                            palette.surface_hover,
                                        );
                                    }

                                    let av_c = pos2(rect.center().x, rect.top() + 24.0);
                                    let av_r = 20.0_f32;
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
                                    if selected || (c.unread_count > 0 && !c.muted) {
                                        ui.painter().circle_stroke(
                                            av_c,
                                            av_r + 1.5,
                                            Stroke::new(
                                                if selected { 2.0 } else { 1.6 },
                                                palette.accent,
                                            ),
                                        );
                                    }
                                    if unified {
                                        let badge_c =
                                            pos2(av_c.x + av_r * 0.72, av_c.y + av_r * 0.72);
                                        ui.painter().circle_filled(badge_c, 5.5, palette.panel);
                                        ui.painter().circle_filled(badge_c, 3.8, acc.color());
                                    }
                                    if c.unread_count > 0 {
                                        let badge_txt = if c.unread_count > 99 {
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
                                        let g = ui.painter().layout_no_wrap(
                                            badge_txt,
                                            FontId::proportional(9.5),
                                            fg,
                                        );
                                        let bw = (g.size().x + 8.0).max(15.0);
                                        let br = egui::Rect::from_center_size(
                                            pos2(av_c.x + av_r * 0.68, av_c.y - av_r * 0.68),
                                            vec2(bw, 15.0),
                                        );
                                        ui.painter().rect_filled(br, CornerRadius::same(8), bg);
                                        ui.painter().galley(
                                            pos2(
                                                br.center().x - g.size().x * 0.5,
                                                br.center().y - g.size().y * 0.5,
                                            ),
                                            g,
                                            fg,
                                        );
                                    }

                                    let name_max_w = 52.0_f32;
                                    let blur_tile = privacy_blur && !resp.hovered();
                                    if blur_tile {
                                        ui.painter().rect_filled(
                                            egui::Rect::from_center_size(
                                                pos2(rect.center().x, rect.top() + 55.0),
                                                vec2(38.0, 9.0),
                                            ),
                                            CornerRadius::same(4),
                                            palette.surface_hover,
                                        );
                                    } else {
                                        let name_font = FontId::proportional(10.5);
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
                                        let name_col = if selected || c.unread_count > 0 {
                                            palette.text
                                        } else {
                                            palette.secondary
                                        };
                                        crate::emoji::paint_singleline_with_emoji(
                                            ui.painter(),
                                            ui.ctx(),
                                            pos2(text_x, rect.top() + 48.0),
                                            name_max_w,
                                            c.display_name(),
                                            name_font,
                                            name_col,
                                        );
                                    }

                                    if drag_fav.is_none() && resp.clicked() {
                                        clicked_chat = Some((acc.id, c.id));
                                    }
                                    let acc_id_menu = acc.id;
                                    let cid_menu = c.id;
                                    let unread_menu = c.unread_count;
                                    let tip_txt = if fav_len > 1 {
                                        format!(
                                            "{} — Click to open · Drag to reorder · Right-click to manage",
                                            c.display_name()
                                        )
                                    } else {
                                        format!(
                                            "{} — Click to open · Right-click to manage",
                                            c.display_name()
                                        )
                                    };
                                    resp.on_hover_text(tip_txt).context_menu(|ui| {
                                        if ui.button("Open in Split Screen").clicked() {
                                            open_split_chat = Some((acc_id_menu, cid_menu));
                                            ui.close();
                                        }
                                        if fav_idx > 0 && ui.button("Move left").clicked() {
                                            move_favorite = Some((acc_id_menu, cid_menu, -1));
                                            ui.close();
                                        }
                                        if fav_idx + 1 < fav_len
                                            && ui.button("Move right").clicked()
                                        {
                                            move_favorite = Some((acc_id_menu, cid_menu, 1));
                                            ui.close();
                                        }
                                        if ui
                                            .button(if unread_menu > 0 {
                                                "Mark as read"
                                            } else {
                                                "Mark as unread"
                                            })
                                            .clicked()
                                        {
                                            toggle_unread = Some((acc_id_menu, cid_menu));
                                            ui.close();
                                        }
                                        if ui
                                            .button(
                                                RichText::new("Remove from favorites")
                                                    .color(fav_gold),
                                            )
                                            .clicked()
                                        {
                                            toggle_favorite = Some((acc_id_menu, cid_menu));
                                            ui.close();
                                        }
                                    });
                                }

                                if !add_fav_candidates.is_empty() {
                                    let (plus_rect, plus_resp) =
                                        ui.allocate_exact_size(vec2(48.0, 68.0), Sense::click());
                                    if plus_resp.hovered() {
                                        ui.painter().rect_filled(
                                            plus_rect,
                                            CornerRadius::same(10),
                                            palette.surface_hover,
                                        );
                                    }
                                    let pc = pos2(plus_rect.center().x, plus_rect.top() + 24.0);
                                    ui.painter().circle_filled(pc, 18.5, palette.surface);
                                    ui.painter().circle_stroke(
                                        pc,
                                        18.5,
                                        Stroke::new(1.0, palette.outline_strong),
                                    );
                                    ui.painter().text(
                                        pc,
                                        egui::Align2::CENTER_CENTER,
                                        "+",
                                        FontId::proportional(18.0),
                                        palette.accent,
                                    );
                                    ui.painter().text(
                                        pos2(plus_rect.center().x, plus_rect.top() + 54.0),
                                        egui::Align2::CENTER_CENTER,
                                        "Add",
                                        FontId::proportional(10.0),
                                        palette.dim,
                                    );
                                    egui::Popup::menu(
                                        &plus_resp.on_hover_text("Add a chat to Favorites"),
                                    )
                                    .show(|ui| {
                                        render_add_favorite_menu(
                                            ui,
                                            &add_fav_candidates,
                                            &mut toggle_favorite,
                                        );
                                    });
                                }
                            });
                        });

                    if let Some((from_idx, aid, cid)) = drag_visual {
                        if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                            let insert_at = slot_rects
                                .iter()
                                .filter(|r| r.center().x < pointer.x)
                                .count();
                            let bar_x = if insert_at == 0 {
                                slot_rects[0].left() - 2.0
                            } else if insert_at >= slot_rects.len() {
                                slot_rects[slot_rects.len() - 1].right() + 2.0
                            } else {
                                (slot_rects[insert_at - 1].right() + slot_rects[insert_at].left())
                                    * 0.5
                            };
                            let bar_top = slot_rects[0].top() + 4.0;
                            let bar_bot = slot_rects[0].bottom() - 4.0;
                            let fg_painter = ui.ctx().layer_painter(egui::LayerId::new(
                                egui::Order::Foreground,
                                egui::Id::unique("desktop-fav-drag-overlay"),
                            ));
                            fg_painter.line_segment(
                                [pos2(bar_x, bar_top), pos2(bar_x, bar_bot)],
                                Stroke::new(2.5, palette.accent),
                            );
                            fg_painter.circle_filled(pos2(bar_x, bar_top), 3.0, palette.accent);
                            fg_painter.circle_filled(pos2(bar_x, bar_bot), 3.0, palette.accent);

                            if !ui.ctx().input(|i| i.pointer.primary_down()) {
                                let target_idx = if insert_at > from_idx {
                                    insert_at.saturating_sub(1)
                                } else {
                                    insert_at
                                };
                                if target_idx != from_idx {
                                    reorder_favorite = Some((aid, cid, target_idx));
                                }
                                drag_fav = None;
                            }
                        } else if !ui.ctx().input(|i| i.pointer.primary_down()) {
                            drag_fav = None;
                        }
                    } else if drag_fav.is_some()
                        && !ui.ctx().input(|i| i.pointer.primary_down())
                    {
                        drag_fav = None;
                    }
                }
            });
        app.dragging_favorite = drag_fav;
        app.dragging_favorite_start_x = drag_fav_start_x;
        let sep_y = ui.cursor().top();
        let (rx0, rx1) = (ui.max_rect().left() + 10.0, ui.max_rect().right() - 10.0);
        if rx1 > rx0 {
            ui.painter()
                .line_segment([pos2(rx0, sep_y), pos2(rx1, sep_y)], Stroke::new(1.0, palette.outline));
        }
        ui.add_space(3.0);
    }

    if rows.is_empty() && contact_hits.is_empty() && msg_hits.is_empty() {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if is_logged_out {
                    "Logged out"
                } else if app.chat_filter == ChatFilter::Favorites
                    && app.active_custom_folder.is_none()
                    && query.is_empty()
                {
                    "No favorite chats yet"
                } else {
                    "No conversations yet"
                })
                .size(13.0)
                .color(palette.secondary),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if is_logged_out {
                    "All local chats were cleared. Link again to sync."
                } else if app.chat_filter == ChatFilter::Favorites
                    && app.active_custom_folder.is_none()
                    && query.is_empty()
                {
                    "Click the star on any chat (or right-click) to add it to Favorites."
                } else {
                    "Link your WhatsApp account to sync chats"
                })
                .size(11.5)
                .color(palette.dim),
            );
            if app.chat_filter == ChatFilter::Favorites
                && app.active_custom_folder.is_none()
                && query.is_empty()
                && !add_fav_candidates.is_empty()
            {
                ui.add_space(8.0);
                ui.menu_button(
                    RichText::new("+ Add favorite")
                        .size(11.5)
                        .strong()
                        .color(palette.accent),
                    |ui| {
                        render_add_favorite_menu(
                            ui,
                            &add_fav_candidates,
                            &mut toggle_favorite,
                        );
                    },
                );
            }
        });
    } else {
        if !rows.is_empty() {
            let compact = app.settings.compact_density;
            let privacy_blur = app.settings.privacy_blur;
            let active_account_id = app.active_account_id;
            let accounts = &app.accounts;
            let avatar_textures = &app.avatar_textures;
            let row_h = if compact { 44.0 } else { 56.0 };
            let base_av_r = if compact { 15.5 } else { 19.0 };
            let has_extra_hits = !contact_hits.is_empty() || !msg_hits.is_empty();
            ScrollArea::vertical()
                .id_salt("chat-list-scroll")
                .auto_shrink([false, has_extra_hits])
                .max_height(if !has_extra_hits {
                    ui.available_height().max(120.0)
                } else {
                    (ui.available_height() * 0.54).max(110.0)
                })
                .show_rows(ui, row_h, rows.len(), |ui, row_range| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(6, 0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = if compact { 1.0 } else { 2.0 };
                            for row in &rows[row_range] {
                                let acc = &accounts[row.acc_idx];
                                let row_account_id = acc.id;
                                let row_account_color = acc.color();
                                let c = &acc.chats[row.chat_idx];
                                let row_unread = row.total_unread;
                                let row_pinned = row.pinned;
                                let merged_count = row.merged_count;
                                let avatar_tex = c.avatar_path.as_deref().and_then(|p| {
                                    match avatar_textures.get(p) {
                                        Some(Some(tex)) => Some(tex),
                                        Some(None) => None,
                                        None => {
                                            missing_avatars.push(p.to_owned());
                                            None
                                        }
                                    }
                                });
                                let selected = !active_is_webapp
                                    && active_chat_id.is_some_and(|aid_chat| {
                                        row.merged_targets.iter().any(|&(ta, tc)| {
                                            ta == active_account_id && tc == aid_chat
                                        })
                                    });
                                let width = ui.available_width();
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(width, row_h), Sense::click());
                                if selected {
                                    selected_row_rect = Some(rect);
                                }
                                let mut row_star_rect: Option<egui::Rect> = None;

                                if ui.is_rect_visible(rect) {
                                    let ctx = ui.ctx();
                                    let hover_t = ctx.animate_bool_with_time(
                                        resp.id.with("hover"),
                                        resp.hovered(),
                                        0.13,
                                    );
                                    let sel_t = ctx.animate_bool_with_time(
                                        resp.id.with("sel"),
                                        selected,
                                        0.18,
                                    );
                                    let press_t = ctx.animate_bool_with_time(
                                        resp.id.with("press"),
                                        resp.is_pointer_button_down_on(),
                                        0.08,
                                    );
                                    let ripple = click_ripple(ctx, resp.id, resp.clicked());

                                    let draw_rect =
                                        rect.shrink2(vec2(press_t * 2.0, press_t * 1.0));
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
                                            draw_rect,
                                            CornerRadius::same(10),
                                            bg,
                                        );
                                    }
                                    if let Some(rt) = ripple {
                                        let ease = 1.0 - (1.0 - rt).powi(3);
                                        let alpha = ((1.0 - ease) * 115.0) as u8;
                                        let ring_col = Color32::from_rgba_unmultiplied(
                                            palette.accent.r(),
                                            palette.accent.g(),
                                            palette.accent.b(),
                                            alpha,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(10),
                                            Stroke::new(1.4, ring_col),
                                            egui::StrokeKind::Inside,
                                        );
                                    }

                                    // Real circular WhatsApp profile photo (or monogram fallback) with subtle hover pop
                                    let av_r = base_av_r + hover_t * 0.9 - press_t * 0.8;
                                    let av_c = pos2(
                                        draw_rect.left() + if compact { 22.0 } else { 26.0 },
                                        draw_rect.center().y,
                                    );
                                    if let Some(tex) = &avatar_tex {
                                        let img_rect = egui::Rect::from_center_size(
                                            av_c,
                                            vec2(av_r * 2.0, av_r * 2.0),
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            img_rect,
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
                                    if unified {
                                        let badge_c =
                                            pos2(av_c.x + av_r * 0.72, av_c.y + av_r * 0.72);
                                        ui.painter().circle_filled(badge_c, 6.2, palette.panel);
                                        ui.painter().circle_filled(badge_c, 4.4, row_account_color);
                                    }

                                    let text_left = rect.left() + if compact { 44.0 } else { 53.0 };
                                    let right_pad = rect.right() - 10.0;
                                    let top_y = rect.top() + if compact { 5.0 } else { 10.0 };
                                    let bot_y = rect.bottom() - if compact { 18.0 } else { 23.0 };

                                    // Top row: Name + Timestamp
                                    let time_color = if row_unread > 0 && !c.muted {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    };
                                    let time_galley = ui.painter().layout_no_wrap(
                                        c.last_time.clone(),
                                        FontId::proportional(10.8),
                                        time_color,
                                    );
                                    let time_x = right_pad - time_galley.size().x;
                                    ui.painter().galley(
                                        pos2(time_x, top_y + 1.0),
                                        time_galley,
                                        time_color,
                                    );

                                    let name_max_w = (time_x - text_left - 6.0).max(40.0);
                                    let blur_row = privacy_blur && !resp.hovered();
                                    if blur_row {
                                        let mask_w = (name_max_w * 0.62).clamp(48.0, 128.0);
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_size(
                                                pos2(text_left, top_y + 2.0),
                                                vec2(mask_w, 12.0),
                                            ),
                                            CornerRadius::same(6),
                                            palette.surface_hover,
                                        );
                                    } else {
                                        crate::emoji::paint_singleline_with_emoji(
                                            ui.painter(),
                                            ui.ctx(),
                                            pos2(text_left, top_y),
                                            name_max_w,
                                            c.display_name(),
                                            FontId::proportional(if compact { 12.8 } else { 13.5 }),
                                            palette.text,
                                        );
                                    }

                                    // Bottom row: Status ticks / preview + right badges
                                    let mut badge_right = right_pad;

                                    if row_unread > 0 {
                                        let badge_text = row_unread.to_string();
                                        let badge_bg = if c.muted {
                                            palette.surface_hover
                                        } else {
                                            palette.accent
                                        };
                                        let badge_fg = if c.muted {
                                            palette.secondary
                                        } else {
                                            palette.on_accent
                                        };
                                        let g = ui.painter().layout_no_wrap(
                                            badge_text,
                                            FontId::proportional(10.0),
                                            badge_fg,
                                        );
                                        let bw = (g.size().x + 10.0).max(17.0);
                                        let br = egui::Rect::from_min_size(
                                            pos2(badge_right - bw, rect.bottom() - 23.0),
                                            vec2(bw, 17.0),
                                        );
                                        ui.painter().rect_filled(
                                            br,
                                            CornerRadius::same(9),
                                            badge_bg,
                                        );
                                        ui.painter().galley(
                                            pos2(
                                                br.center().x - g.size().x * 0.5,
                                                br.center().y - g.size().y * 0.5,
                                            ),
                                            g,
                                            badge_fg,
                                        );
                                        badge_right -= bw + 5.0;
                                    }

                                    if c.favorite || resp.hovered() {
                                        let fr = egui::Rect::from_min_size(
                                            pos2(badge_right - 13.0, rect.bottom() - 21.0),
                                            vec2(13.0, 13.0),
                                        );
                                        let star_hovered = ui
                                            .ctx()
                                            .pointer_latest_pos()
                                            .is_some_and(|p| fr.expand(3.0).contains(p));
                                        let star_col = if c.favorite || star_hovered {
                                            Color32::from_rgb(0xf5, 0xb8, 0x3d)
                                        } else {
                                            palette.dim
                                        };
                                        paint_icon(ui.painter(), fr, Icon::Star, star_col);
                                        if star_hovered {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        row_star_rect = Some(fr);
                                        badge_right -= 16.0;
                                    }

                                    if row_pinned {
                                        let pr = egui::Rect::from_min_size(
                                            pos2(badge_right - 13.0, rect.bottom() - 21.0),
                                            vec2(13.0, 13.0),
                                        );
                                        paint_icon(ui.painter(), pr, Icon::Pin, palette.dim);
                                        badge_right -= 16.0;
                                    }

                                    if c.muted {
                                        let mr = egui::Rect::from_min_size(
                                            pos2(badge_right - 13.0, rect.bottom() - 21.0),
                                            vec2(13.0, 13.0),
                                        );
                                        paint_icon(ui.painter(), mr, Icon::BellOff, palette.dim);
                                        badge_right -= 16.0;
                                    }

                                    if merged_count > 1 {
                                        let m_txt = format!("+{}", merged_count - 1);
                                        let mg = ui.painter().layout_no_wrap(
                                            m_txt,
                                            FontId::proportional(9.5),
                                            palette.secondary,
                                        );
                                        let mw = (mg.size().x + 8.0).max(20.0);
                                        let mr = egui::Rect::from_min_size(
                                            pos2(badge_right - mw, rect.bottom() - 22.0),
                                            vec2(mw, 15.0),
                                        );
                                        ui.painter().rect_filled(
                                            mr,
                                            CornerRadius::same(7),
                                            palette.surface_active,
                                        );
                                        ui.painter().galley(
                                            pos2(
                                                mr.center().x - mg.size().x * 0.5,
                                                mr.center().y - mg.size().y * 0.5,
                                            ),
                                            mg,
                                            palette.secondary,
                                        );
                                        badge_right -= mw + 5.0;
                                    }

                                    if unified && multi_wa {
                                        let acc_tag: String = if acc.name.chars().count() > 9 {
                                            let mut s: String = acc.name.chars().take(8).collect();
                                            s.push('…');
                                            s
                                        } else {
                                            acc.name.clone()
                                        };
                                        let ag = ui.painter().layout_no_wrap(
                                            acc_tag,
                                            FontId::proportional(9.2),
                                            row_account_color,
                                        );
                                        let aw = (ag.size().x + 8.0).clamp(22.0, 68.0);
                                        let ar = egui::Rect::from_min_size(
                                            pos2(badge_right - aw, rect.bottom() - 22.0),
                                            vec2(aw, 15.0),
                                        );
                                        ui.painter().rect_filled(
                                            ar,
                                            CornerRadius::same(7),
                                            Color32::from_rgba_unmultiplied(
                                                row_account_color.r(),
                                                row_account_color.g(),
                                                row_account_color.b(),
                                                34,
                                            ),
                                        );
                                        ui.painter().galley(
                                            pos2(
                                                ar.center().x - ag.size().x * 0.5,
                                                ar.center().y - ag.size().y * 0.5,
                                            ),
                                            ag,
                                            row_account_color,
                                        );
                                        badge_right -= aw + 5.0;
                                    }

                                    let mut preview_x = text_left;
                                    let is_typing = c.typing_text.is_some();
                                    if !is_typing {
                                        if let Some(st) = c.last_outgoing_status() {
                                            let tick_r = egui::Rect::from_min_size(
                                                pos2(preview_x, rect.bottom() - 21.0),
                                                vec2(15.0, 12.0),
                                            );
                                            let (icon, col) = match st {
                                                DeliveryStatus::Pending => {
                                                    (Icon::Clock, palette.dim)
                                                }
                                                DeliveryStatus::Sent => {
                                                    (Icon::CheckSingle, palette.secondary)
                                                }
                                                DeliveryStatus::Delivered => {
                                                    (Icon::CheckDouble, palette.secondary)
                                                }
                                                DeliveryStatus::Read
                                                | DeliveryStatus::Played => {
                                                    (Icon::CheckDouble, palette.read)
                                                }
                                            };
                                            paint_icon(ui.painter(), tick_r, icon, col);
                                            preview_x += 18.0;
                                        }
                                    }

                                    let prev_max_w = (badge_right - preview_x - 4.0).max(28.0);
                                    let has_draft = !c.draft.trim().is_empty();
                                    let prev_color = if is_typing || has_draft {
                                        palette.accent
                                    } else {
                                        palette.secondary
                                    };
                                    if blur_row {
                                        let mask_w = (prev_max_w * 0.78).clamp(54.0, 160.0);
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_size(
                                                pos2(preview_x, bot_y + 2.0),
                                                vec2(mask_w, 10.0),
                                            ),
                                            CornerRadius::same(5),
                                            palette.surface,
                                        );
                                    } else {
                                        let preview_owned;
                                        let preview_str: &str = if has_draft {
                                            preview_owned = format!(
                                                "Draft: {}",
                                                c.draft.trim().replace('\n', " ")
                                            );
                                            &preview_owned
                                        } else {
                                            preview_owned = c.last_preview();
                                            &preview_owned
                                        };
                                        crate::emoji::paint_singleline_with_emoji(
                                            ui.painter(),
                                            ui.ctx(),
                                            pos2(preview_x, bot_y),
                                            prev_max_w,
                                            preview_str,
                                            FontId::proportional(if compact { 11.2 } else { 11.8 }),
                                            prev_color,
                                        );
                                    }
                                }

                                if resp.clicked() {
                                    let clicked_star = ui
                                        .ctx()
                                        .pointer_interact_pos()
                                        .is_some_and(|p| {
                                            row_star_rect
                                                .is_some_and(|sr| sr.expand(4.0).contains(p))
                                        });
                                    if clicked_star {
                                        toggle_favorite = Some((row_account_id, c.id));
                                    } else {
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
                                                .unwrap_or((row_account_id, c.id))
                                        } else {
                                            (row_account_id, c.id)
                                        };
                                        clicked_chat = Some(best_target);
                                    }
                                }
                                resp.context_menu(|ui| {
                                    if row.merged_targets.len() > 1 {
                                        ui.menu_button("Open in account…", |ui| {
                                            for &(ta, tc) in &row.merged_targets {
                                                if let Some(tacc) =
                                                    accounts.iter().find(|a| a.id == ta)
                                                {
                                                    let tunread = tacc
                                                        .chats
                                                        .iter()
                                                        .find(|x| x.id == tc)
                                                        .map(|x| x.unread_count)
                                                        .unwrap_or(0);
                                                    let lbl = if tunread > 0 {
                                                        format!("{} ({tunread} unread)", tacc.name)
                                                    } else {
                                                        tacc.name.clone()
                                                    };
                                                    if ui.button(lbl).clicked() {
                                                        clicked_chat = Some((ta, tc));
                                                        ui.close();
                                                    }
                                                }
                                            }
                                        });
                                    }
                                    if ui.button("Open in Split Screen").clicked() {
                                        open_split_chat = Some((row_account_id, c.id));
                                        ui.close();
                                    }
                                    if ui
                                        .button(if c.pinned { "Unpin chat" } else { "Pin chat" })
                                        .clicked()
                                    {
                                        toggle_pin = Some((row_account_id, c.id));
                                        ui.close();
                                    }
                                    if ui
                                        .button(if c.favorite {
                                            "Remove from favorites"
                                        } else {
                                            "Add to favorites"
                                        })
                                        .clicked()
                                    {
                                        toggle_favorite = Some((row_account_id, c.id));
                                        ui.close();
                                    }
                                    if c.muted {
                                        if ui.button("Unmute notifications").clicked() {
                                            mute_action = Some((row_account_id, c.id, false, None));
                                            ui.close();
                                        }
                                        if let Some(until) = c.muted_until_secs {
                                            let rem_mins =
                                                ((until - chrono::Utc::now().timestamp()) / 60)
                                                    .max(1);
                                            let rem_txt = if rem_mins >= 60 * 24 {
                                                format!("Muted · {}d left", rem_mins / (60 * 24))
                                            } else if rem_mins >= 60 {
                                                format!("Muted · {}h left", rem_mins / 60)
                                            } else {
                                                format!("Muted · {rem_mins}m left")
                                            };
                                            ui.label(
                                                RichText::new(rem_txt)
                                                    .size(10.5)
                                                    .color(palette.dim),
                                            );
                                        }
                                    } else {
                                        ui.menu_button("Mute notifications…", |ui| {
                                            for (lbl, dur) in [
                                                ("For 1 hour", Some(3600i64)),
                                                ("For 8 hours", Some(8 * 3600)),
                                                ("For 1 week", Some(7 * 24 * 3600)),
                                                ("Always", None),
                                            ] {
                                                if ui.button(lbl).clicked() {
                                                    mute_action =
                                                        Some((row_account_id, c.id, true, dur));
                                                    ui.close();
                                                }
                                            }
                                        });
                                    }
                                    if !custom_folders.is_empty() {
                                        ui.menu_button("Folders…", |ui| {
                                            for f in &custom_folders {
                                                let has = c.folders.iter().any(|rf| rf == f);
                                                let lbl = if has {
                                                    format!("[x] {f}")
                                                } else {
                                                    format!("[ ] {f}")
                                                };
                                                if ui.button(lbl).clicked() {
                                                    toggle_folder =
                                                        Some((row_account_id, c.id, f.clone()));
                                                    ui.close();
                                                }
                                            }
                                        });
                                    }
                                    let cur_receipt_mode = c.read_receipt_mode;
                                    ui.menu_button("Read ticks…", |ui| {
                                        use crate::model::ReadReceiptMode;
                                        for (mode, lbl) in [
                                            (ReadReceiptMode::Default, "Default (use global)"),
                                            (ReadReceiptMode::AlwaysSend, "Always Blue ticks"),
                                            (ReadReceiptMode::NeverSend, "Gray ticks only"),
                                        ] {
                                            let active = cur_receipt_mode == mode;
                                            let btn_lbl = if active {
                                                format!("[x] {lbl}")
                                            } else {
                                                format!("[ ] {lbl}")
                                            };
                                            if ui.button(btn_lbl).clicked() {
                                                set_receipt_mode =
                                                    Some((row_account_id, c.id, mode));
                                                ui.close();
                                            }
                                        }
                                    });
                                    if ui
                                        .button(if c.unread_count > 0 {
                                            "Mark as read"
                                        } else {
                                            "Mark as unread"
                                        })
                                        .clicked()
                                    {
                                        toggle_unread = Some((row_account_id, c.id));
                                        ui.close();
                                    }
                                    if ui
                                        .button(if c.archived {
                                            "Unarchive chat"
                                        } else {
                                            "Archive chat"
                                        })
                                        .clicked()
                                    {
                                        toggle_archive = Some((row_account_id, c.id));
                                        ui.close();
                                    }
                                });
                            }

                            // Smoothly gliding emerald indicator pill along the active contact row
                            if let Some(sr) = selected_row_rect {
                                let anim_y = ui.ctx().animate_value_with_time(
                                    egui::Id::unique("chat-list-active-pill-y"),
                                    sr.center().y,
                                    0.18,
                                );
                                let pill = egui::Rect::from_center_size(
                                    pos2(sr.left() + 2.5, anim_y),
                                    vec2(3.2, 26.0),
                                );
                                ui.painter().rect_filled(
                                    pill,
                                    CornerRadius::same(2),
                                    palette.accent,
                                );
                            }
                        });
                });
        }
        for path in missing_avatars {
            let _ = app.avatar_texture(ui.ctx(), &path);
        }
        if !contact_hits.is_empty() || !msg_hits.is_empty() {
            ui.add_space(4.0);
            ui.separator();
            ScrollArea::vertical()
                .id_salt("chat-list-msg-hits")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            if !contact_hits.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "Phone Contacts ({})",
                                        contact_hits.len()
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(palette.accent),
                                );
                                ui.add_space(4.0);
                                for c in &contact_hits {
                                    let hit = Frame::new()
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(9, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&c.name)
                                                        .size(12.0)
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
                                                                .size(10.0)
                                                                .color(palette.dim),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(Sense::click());
                                    if hit.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if hit.clicked() {
                                        picked_contact_hit =
                                            Some((c.account_id, c.jid.clone(), c.name.clone()));
                                    }
                                    ui.add_space(3.0);
                                }
                                if !msg_hits.is_empty() {
                                    ui.add_space(6.0);
                                }
                            }
                            if !msg_hits.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "Matching Messages ({})",
                                        msg_hits.len()
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(palette.accent),
                                );
                                ui.add_space(4.0);
                                for (aid, cid, mid, cname, ts, snip) in &msg_hits {
                                    let hit = Frame::new()
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(9, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(cname)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(ts)
                                                                .size(10.0)
                                                                .color(palette.dim),
                                                        );
                                                    },
                                                );
                                            });
                                            ui.label(
                                                RichText::new(snip)
                                                    .size(11.2)
                                                    .color(palette.secondary),
                                            );
                                        })
                                        .response
                                        .interact(Sense::click());
                                    if hit.clicked() {
                                        jump_msg_hit = Some((*aid, *cid, *mid));
                                    }
                                    ui.add_space(3.0);
                                }
                            }
                        });
                });
        }
    }

    if let Some((aid, jid, cname)) = picked_contact_hit {
        app.open_or_start_chat_with_contact(aid, &jid, &cname);
        app.chat_search.clear();
    }

    if let Some((aid, cid, mid)) = jump_msg_hit {
        app.jump_to_account_chat_msg(aid, cid, mid);
    }

    if let Some((aid, id)) = clicked_chat {
        if app.active_account_id != aid {
            app.select_account(aid);
        }
        app.select_chat(id);
    }
    if let Some((aid, id)) = toggle_pin {
        if let Some(chat) = app
            .accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
        {
            chat.pinned = !chat.pinned;
            app.dirty = true;
        }
    }
    if let Some((aid, id)) = toggle_favorite {
        app.toggle_chat_favorite(aid, id);
    }
    if let Some((aid, id, delta)) = move_favorite {
        app.move_favorite_chat(aid, id, delta, (!unified).then_some(app.active_account_id));
    }
    if let Some((aid, id, target_idx)) = reorder_favorite {
        app.reorder_favorite_chat(
            aid,
            id,
            target_idx,
            (!unified).then_some(app.active_account_id),
        );
    }
    if let Some((aid, id, should_mute, dur)) = mute_action {
        if should_mute {
            app.mute_chat_for_account(aid, id, dur);
        } else {
            app.unmute_chat_for_account(aid, id);
        }
    }
    if let Some((aid, id, fname)) = toggle_folder {
        app.toggle_chat_folder_for_account(aid, id, &fname);
    }
    if let Some((aid, id)) = toggle_unread {
        if let Some(chat) = app
            .accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
        {
            chat.unread_count = if chat.unread_count > 0 { 0 } else { 1 };
            app.dirty = true;
        }
    }
    if let Some((aid, id)) = toggle_archive {
        if let Some(chat) = app
            .accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
        {
            chat.archived = !chat.archived;
            app.dirty = true;
        }
    }
    if let Some((aid, id)) = open_split_chat {
        app.open_in_split_pane(aid, id);
    }
    if let Some((aid, id, mode)) = set_receipt_mode {
        app.set_chat_read_receipt_mode(aid, id, mode);
    }
}

fn render_add_favorite_menu(
    ui: &mut Ui,
    candidates: &[(u64, u64, String)],
    toggle_favorite: &mut Option<(u64, u64)>,
) {
    ui.set_min_width(180.0);
    for (aid, cid, label) in candidates {
        if ui.button(label).clicked() {
            *toggle_favorite = Some((*aid, *cid));
            ui.close();
        }
    }
}
