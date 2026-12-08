use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{DeliveryStatus, Message, QuotedReply};
use crate::theme::{
    BubbleStyle, Icon, Palette, icon_button, paint_avatar, paint_doodle_wallpaper, paint_icon,
    pill_chip,
};

type DocDownloadAction = (
    Option<String>,
    Option<crate::model::MediaDownloadSpec>,
    Option<String>,
    String,
    u64,
    bool,
    Option<String>,
);

type InlineMediaLoadAction = (
    String,
    crate::model::MediaDownloadSpec,
    bool,
    Option<String>,
);

type SharedFileRow = (
    Option<String>,
    Option<crate::model::MediaDownloadSpec>,
    Option<String>,
    String,
    String,
    u64,
    String,
    bool,
    Option<String>,
);

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let chat_ease = app.anim_progress(
        ui.ctx(),
        app.chat_anim_start.max(app.account_anim_start),
        0.19,
    );
    let slide_offset = (1.0 - chat_ease) * 14.0 * app.chat_slide_dir;
    ui.multiply_opacity(0.28 + 0.72 * chat_ease);

    let Some(acc) = app.active_account() else {
        show_no_accounts_pane(app, ui, palette);
        return;
    };
    if matches!(
        app.link_status(acc.id),
        crate::live::LiveLinkStatus::LoggedOut
    ) {
        crate::ui::login::show(app, ui, palette);
        return;
    }
    let Some(chat_id) = acc.active_chat_id else {
        crate::ui::login::show(app, ui, palette);
        return;
    };

    struct ChatHeaderMeta {
        name: String,
        initials: String,
        avatar_seed: u32,
        avatar_path: Option<String>,
        subtitle: String,
        about: Option<String>,
        presence_text: Option<String>,
        typing_text: Option<String>,
        pinned: bool,
        muted: bool,
        favorite: bool,
        is_group: bool,
        wa_jid: Option<String>,
        custom_wallpaper_path: Option<String>,
        disappearing_secs: u32,
    }

    let Some(chat_meta) = acc
        .chats
        .iter()
        .find(|c| c.id == chat_id)
        .map(|c| ChatHeaderMeta {
            name: c.display_name().to_owned(),
            initials: c.initials.clone(),
            avatar_seed: c.avatar_seed,
            avatar_path: c.avatar_path.clone(),
            subtitle: c.subtitle.clone(),
            about: c.about.clone(),
            presence_text: c.presence_text.clone(),
            typing_text: c.typing_text.clone(),
            pinned: c.pinned,
            muted: c.muted,
            favorite: c.favorite,
            is_group: c.is_group,
            wa_jid: c.wa_jid.clone(),
            custom_wallpaper_path: c.custom_wallpaper_path.clone(),
            disappearing_secs: c.disappearing_secs,
        })
    else {
        return;
    };

    let header_avatar_tex = chat_meta
        .avatar_path
        .as_deref()
        .and_then(|p| app.avatar_texture(ui.ctx(), p));

    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    let other_account_match: Option<(u64, u64, String)> = if app.settings.merge_unified_contacts
        && ((app.settings.unified_chat && !is_mobile)
            || (is_mobile && app.mobile_inbox_account.is_none()))
    {
        app.active_account()
            .and_then(|acc| acc.chats.iter().find(|c| c.id == chat_id))
            .and_then(|cur| {
                let key = crate::search::normalized_contact_key(cur)?;
                app.accounts
                    .iter()
                    .filter(|a| {
                        a.enabled && !a.provider.is_web_app() && a.id != app.active_account_id
                    })
                    .find_map(|a| {
                        a.chats
                            .iter()
                            .find(|c| {
                                crate::search::normalized_contact_key(c).as_deref()
                                    == Some(key.as_str())
                            })
                            .map(|c| (a.id, c.id, a.name.clone()))
                    })
            })
    } else {
        None
    };

    // On mobile, Contact Info takes the full screen instead of squeezing the chat pane.
    if is_mobile && app.contact_info_open {
        let drawer_chat = app
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .cloned();
        if let Some(chat_snap) = &drawer_chat {
            egui::CentralPanel::no_frame()
                .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
                .show(ui, |ui| {
                    show_contact_info_panel(
                        app,
                        ui,
                        palette,
                        chat_snap,
                        header_avatar_tex.as_ref(),
                    );
                });
        } else {
            app.contact_info_open = false;
        }
        return;
    }

    // Smoothly animated right-side Contact / Group Info drawer (desktop only; slides open/closed!)
    let info_open_t = if is_mobile {
        0.0
    } else {
        ui.ctx().animate_bool_with_time(
            egui::Id::unique("contact-info-drawer-w"),
            app.contact_info_open,
            0.20,
        )
    };
    if info_open_t > 0.02 {
        let target_w = 288.0_f32.min((ui.available_width() * 0.45).max(200.0));
        let drawer_w = (info_open_t * target_w).max(16.0);
        let drawer_chat = if drawer_w >= 160.0 {
            app.active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .cloned()
        } else {
            None
        };
        egui::Panel::right("contact-info-drawer")
            .resizable(false)
            .exact_size(drawer_w)
            .show_separator_line(false)
            .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.multiply_opacity(info_open_t);
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [rect.left_top(), rect.left_bottom()],
                    Stroke::new(1.0, palette.outline),
                );
                if let Some(chat_snap) = &drawer_chat {
                    show_contact_info_panel(
                        app,
                        ui,
                        palette,
                        chat_snap,
                        header_avatar_tex.as_ref(),
                    );
                }
            });
    }

    // Compact ZapFast Conversation Header (picture-2.png: clickable avatar+name; Search, Video, Phone, Info, More)
    egui::Panel::top("conversation-header")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(14, 8)),
        )
        .show(ui, |ui| {
            let hrect = ui.max_rect();
            ui.painter().line_segment(
                [hrect.left_bottom(), hrect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            ui.horizontal(|ui| {
                if is_mobile {
                    if icon_button(ui, palette, Icon::ArrowLeft, 40.0, false, "Back to Inbox")
                        .clicked()
                    {
                        app.mobile_show_conversation = false;
                        app.contact_info_open = false;
                        app.mobile_msg_sheet = None;
                        app.chat_anim_start = app.last_time_sec;
                    }
                    ui.add_space(2.0);
                } else if !app.settings.show_chat_sidebar {
                    if icon_button(
                        ui,
                        palette,
                        Icon::SidebarToggle,
                        28.0,
                        false,
                        "Show chats sidebar",
                    )
                    .clicked()
                    {
                        app.settings.show_chat_sidebar = true;
                        app.dirty = true;
                    }
                    ui.add_space(4.0);
                }

                // Clickable contact avatar + name opens/closes the Contact Info panel
                let av_size = if is_mobile { 40.0 } else { 34.0 };
                let (av_rect, av_resp) =
                    ui.allocate_exact_size(vec2(av_size, av_size), Sense::click());
                if let Some(tex) = &header_avatar_tex {
                    ui.painter().image(
                        tex.id(),
                        av_rect,
                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_avatar(
                        ui.painter(),
                        av_rect.center(),
                        if is_mobile { 19.5 } else { 16.5 },
                        chat_meta.avatar_seed,
                        &chat_meta.initials,
                        false,
                    );
                }
                ui.add_space(6.0);

                let right_cluster_w = if is_mobile { 96.0 } else { 228.0 };
                let header_name_max_w = (ui.available_width() - right_cluster_w).max(80.0);
                let name_resp = ui
                    .vertical(|ui| {
                        ui.set_max_width(header_name_max_w);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let name_max_w = if chat_meta.disappearing_secs > 0 {
                            (header_name_max_w - 44.0).max(60.0)
                        } else {
                            header_name_max_w
                        };
                        ui.horizontal(|ui| {
                            render_singleline_emoji_strong(
                                ui,
                                &chat_meta.name,
                                if is_mobile { 16.0 } else { 14.5 },
                                palette.text,
                                name_max_w,
                            );
                            if chat_meta.disappearing_secs > 0 {
                                let d_lbl = match chat_meta.disappearing_secs {
                                    86_400 => "24h",
                                    604_800 => "7d",
                                    7_776_000 => "90d",
                                    _ => "Timer",
                                };
                                Frame::new()
                                    .fill(palette.accent_dim)
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(d_lbl)
                                                .size(9.5)
                                                .strong()
                                                .color(palette.accent),
                                        );
                                    });
                            }
                        });
                        let status_line = chat_meta
                            .typing_text
                            .as_deref()
                            .or(chat_meta.presence_text.as_deref())
                            .or(chat_meta.about.as_deref())
                            .unwrap_or(&chat_meta.subtitle);
                        let sub_col = if chat_meta.typing_text.is_some()
                            || chat_meta.presence_text.as_deref() == Some("online")
                        {
                            palette.accent
                        } else {
                            palette.secondary
                        };
                        render_singleline_emoji_label(
                            ui,
                            status_line,
                            if is_mobile { 12.0 } else { 11.0 },
                            sub_col,
                            header_name_max_w,
                        );
                    })
                    .response
                    .interact(Sense::click());

                if av_resp.on_hover_text("View contact info").clicked()
                    || name_resp.on_hover_text("View contact info").clicked()
                {
                    app.contact_info_open = !app.contact_info_open;
                    if app.contact_info_open {
                        app.fetch_active_contact_details();
                    }
                }

                // ZapFast header right cluster: Search, Info, Video Call, Voice Call, More (...)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let hdr_btn_sz = if is_mobile { 40.0 } else { 28.0 };
                    let more = icon_button(
                        ui,
                        palette,
                        Icon::MoreDots,
                        hdr_btn_sz,
                        false,
                        "Chat options",
                    );
                    egui::Popup::menu(&more).show(|ui| {
                        ui.set_min_width(175.0);
                        if ui.button("Contact / Group Info").clicked() {
                            app.contact_info_open = true;
                            app.fetch_active_contact_details();
                            ui.close();
                        }
                        if ui.button("Sync Missed & Older Messages").clicked() {
                            app.fetch_active_contact_details();
                            app.request_group_history_repair(app.active_account_id, chat_id, true);
                            app.push_toast(
                                "Syncing Chat History",
                                "Requesting missed and older messages from your phone…",
                                "WhatsApp",
                            );
                            ui.close();
                        }
                        if ui.button("Export Chat (.txt)").clicked() {
                            app.export_chat_transcript(chat_id);
                            ui.close();
                        }
                        if ui.button("Export Chat (.md)").clicked() {
                            app.export_chat_markdown(chat_id);
                            ui.close();
                        }
                        if ui.button("Export Chat (.json)").clicked() {
                            app.export_chat_json(chat_id);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Saved Messages (Note to Self)").clicked() {
                            app.open_or_create_saved_messages();
                            ui.close();
                        }
                        if ui.button("Scheduled & Reminders").clicked() {
                            app.scheduled_modal_open = true;
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(if chat_meta.pinned {
                                "Unpin conversation"
                            } else {
                                "Pin conversation"
                            })
                            .clicked()
                        {
                            if let Some(c) = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                            {
                                c.pinned = !c.pinned;
                                app.dirty = true;
                            }
                            ui.close();
                        }
                        if ui
                            .button(if chat_meta.muted {
                                "Unmute conversation"
                            } else {
                                "Mute conversation"
                            })
                            .clicked()
                        {
                            if let Some(c) = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                            {
                                c.muted = !c.muted;
                                app.dirty = true;
                            }
                            ui.close();
                        }
                        if ui
                            .button(if chat_meta.favorite {
                                "Remove from favorites"
                            } else {
                                "Add to favorites"
                            })
                            .clicked()
                        {
                            let aid = app.active_account_id;
                            app.toggle_chat_favorite(aid, chat_id);
                            ui.close();
                        }
                    });

                    if !is_mobile {
                        let focus_lit = app.focus_mode;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Focus").size(11.0).strong().color(
                                        if focus_lit {
                                            palette.on_accent
                                        } else {
                                            palette.secondary
                                        },
                                    ),
                                )
                                .fill(if focus_lit {
                                    palette.accent
                                } else {
                                    palette.surface
                                })
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .on_hover_text("Toggle Focus Mode (Ctrl+Shift+F)")
                            .clicked()
                        {
                            app.toggle_focus_mode();
                        }
                        let split_lit = app.split_pane.is_some();
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Split").size(11.0).strong().color(
                                        if split_lit {
                                            palette.on_accent
                                        } else {
                                            palette.secondary
                                        },
                                    ),
                                )
                                .fill(if split_lit {
                                    palette.accent
                                } else {
                                    palette.surface
                                })
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .on_hover_text("Toggle side-by-side Split Screen (Ctrl+\\)")
                            .clicked()
                        {
                            app.toggle_split_pane();
                        }

                        {
                            let (star_r, star_resp) =
                                ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            let fav_gold = Color32::from_rgb(0xf5, 0xb8, 0x3d);
                            if chat_meta.favorite || star_resp.hovered() {
                                ui.painter().rect_filled(
                                    star_r,
                                    CornerRadius::same(7),
                                    if chat_meta.favorite {
                                        Color32::from_rgba_unmultiplied(0xf5, 0xb8, 0x3d, 28)
                                    } else {
                                        palette.surface_hover
                                    },
                                );
                            }
                            let star_col = if chat_meta.favorite || star_resp.hovered() {
                                fav_gold
                            } else {
                                palette.secondary
                            };
                            paint_icon(ui.painter(), star_r.shrink(7.0), Icon::Star, star_col);
                            if star_resp
                                .on_hover_text(if chat_meta.favorite {
                                    "Remove from Favorites"
                                } else {
                                    "Add to Favorites"
                                })
                                .clicked()
                            {
                                let aid = app.active_account_id;
                                app.toggle_chat_favorite(aid, chat_id);
                            }
                        }

                        if icon_button(
                            ui,
                            palette,
                            Icon::Info,
                            28.0,
                            app.contact_info_open,
                            "Contact info",
                        )
                        .clicked()
                        {
                            app.contact_info_open = !app.contact_info_open;
                            if app.contact_info_open {
                                app.fetch_active_contact_details();
                            }
                        }

                        if icon_button(
                            ui,
                            palette,
                            Icon::PhoneCall,
                            28.0,
                            false,
                            "Start voice call",
                        )
                        .clicked()
                        {
                            app.push_toast(
                                "Voice Call",
                                format!("Calling {}…", chat_meta.name),
                                "Calls",
                            );
                        }

                        if icon_button(
                            ui,
                            palette,
                            Icon::VideoCall,
                            28.0,
                            false,
                            "Start video call",
                        )
                        .clicked()
                        {
                            app.push_toast(
                                "Video Call",
                                format!("Starting video with {}…", chat_meta.name),
                                "Calls",
                            );
                        }
                    }

                    if icon_button(
                        ui,
                        palette,
                        Icon::Search,
                        hdr_btn_sz,
                        app.conv_search_open,
                        "Search in conversation (Ctrl+F)",
                    )
                    .clicked()
                    {
                        app.conv_search_open = !app.conv_search_open;
                        if !app.conv_search_open {
                            app.conv_search_query.clear();
                        }
                    }
                    if let Some((other_aid, other_cid, other_acc_name)) = &other_account_match {
                        let short_name: String = other_acc_name.chars().take(12).collect();
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("Switch: {short_name}"))
                                        .size(10.8)
                                        .strong()
                                        .color(palette.accent),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.accent))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .on_hover_text(format!("Switch to {other_acc_name} for this contact"))
                            .clicked()
                        {
                            app.jump_to_account_chat(*other_aid, Some(*other_cid));
                        }
                    }
                });
            });

            if app.conv_search_open {
                ui.add_space(6.0);
                let parsed_conv = crate::search::parse_query(&app.conv_search_query);
                let search_active_conv =
                    crate::search::is_active(&parsed_conv, app.conv_search_filter);
                let matched_ids: Vec<u64> = if search_active_conv {
                    app.active_account()
                        .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                        .map(|c| {
                            c.messages
                                .iter()
                                .filter(|m| {
                                    crate::search::message_matches(
                                        m,
                                        &parsed_conv,
                                        app.conv_search_filter,
                                    )
                                })
                                .map(|m| m.id)
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let search_key = format!(
                    "{chat_id}:{}|{:?}",
                    app.conv_search_query, app.conv_search_filter
                );
                let mut step_delta: isize = 0;
                if app.conv_search_last_key != search_key {
                    app.conv_search_last_key = search_key;
                    app.conv_search_match_idx = matched_ids.len().saturating_sub(1);
                    if let Some(&mid) = matched_ids.get(app.conv_search_match_idx) {
                        app.scroll_to_msg_id = Some(mid);
                        app.highlight_msg = Some((mid, std::time::Instant::now()));
                    }
                } else if !matched_ids.is_empty() && app.conv_search_match_idx >= matched_ids.len()
                {
                    app.conv_search_match_idx = matched_ids.len() - 1;
                }

                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Find:").size(11.5).color(palette.secondary));
                            let controls_w = if is_mobile { 145.0 } else { 205.0 };
                            let sresp = ui.add(
                                TextEdit::singleline(&mut app.conv_search_query)
                                    .frame(Frame::NONE)
                                    .hint_text("Search (from:, has:link, has:file, is:starred)…")
                                    .desired_width((ui.available_width() - controls_w).max(80.0)),
                            );
                            if (sresp.has_focus() || sresp.lost_focus())
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                let shift = ui.input(|i| i.modifiers.shift);
                                step_delta = if shift { -1 } else { 1 };
                                sresp.request_focus();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        20.0,
                                        false,
                                        "Close search (Esc)",
                                    )
                                    .clicked()
                                    {
                                        app.conv_search_open = false;
                                        app.conv_search_query.clear();
                                        app.conv_search_filter =
                                            crate::search::SearchFilterKind::All;
                                        app.conv_search_last_key.clear();
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Filter").size(10.5).color(
                                                    if app.conv_search_filter_only {
                                                        palette.on_accent
                                                    } else {
                                                        palette.secondary
                                                    },
                                                ),
                                            )
                                            .fill(if app.conv_search_filter_only {
                                                palette.accent
                                            } else {
                                                palette.panel
                                            })
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .on_hover_text(
                                            "Hide non-matching messages instead of jumping",
                                        )
                                        .clicked()
                                    {
                                        app.conv_search_filter_only = !app.conv_search_filter_only;
                                    }
                                    if !matched_ids.is_empty() {
                                        if ui
                                            .small_button("v")
                                            .on_hover_text("Next match (Enter)")
                                            .clicked()
                                        {
                                            step_delta = 1;
                                        }
                                        if ui
                                            .small_button("^")
                                            .on_hover_text("Previous match (Shift+Enter)")
                                            .clicked()
                                        {
                                            step_delta = -1;
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "{}/{}",
                                                app.conv_search_match_idx + 1,
                                                matched_ids.len()
                                            ))
                                            .size(11.0)
                                            .color(palette.accent),
                                        );
                                    } else if search_active_conv {
                                        ui.label(RichText::new("0").size(11.0).color(palette.dim));
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ScrollArea::horizontal()
                            .id_salt(("conv-search-chips", chat_id))
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for &kind in crate::search::SearchFilterKind::all() {
                                        let active = app.conv_search_filter == kind;
                                        if pill_chip(ui, palette, kind.label(), None, active)
                                            .clicked()
                                        {
                                            app.conv_search_filter = kind;
                                        }
                                    }
                                });
                            });
                    });

                if step_delta != 0 && !matched_ids.is_empty() {
                    let len = matched_ids.len() as isize;
                    let cur = app.conv_search_match_idx as isize;
                    let next = (cur + step_delta).rem_euclid(len) as usize;
                    app.conv_search_match_idx = next;
                    if let Some(&mid) = matched_ids.get(next) {
                        app.scroll_to_msg_id = Some(mid);
                        app.highlight_msg = Some((mid, std::time::Instant::now()));
                    }
                }
            }

            // Pinned Message Banner (click to jump, × to unpin)
            let pinned_info: Option<(u64, String, String)> = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| {
                    let pid = c.pinned_message_id?;
                    c.messages.iter().find(|m| m.id == pid).map(|m| {
                        let prev = if !m.body.trim().is_empty() {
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
                        (pid, m.sender.clone(), prev)
                    })
                });
            if let Some((pid, sender, prev)) = pinned_info {
                ui.add_space(5.0);
                let mut jump_pinned = false;
                let mut clear_pinned = false;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (bar, _) = ui.allocate_exact_size(vec2(3.0, 24.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar, CornerRadius::same(2), palette.accent);
                            let avail_w = (ui.available_width() - 30.0).max(80.0);
                            let body_resp = ui
                                .vertical(|ui| {
                                    ui.set_max_width(avail_w);
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(
                                        RichText::new(format!("Pinned · {sender}"))
                                            .size(10.8)
                                            .strong()
                                            .color(palette.accent),
                                    );
                                    render_singleline_emoji_label(
                                        ui,
                                        &prev,
                                        11.5,
                                        palette.secondary,
                                        avail_w,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if body_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if body_resp.clicked() {
                                jump_pinned = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        18.0,
                                        false,
                                        "Unpin message",
                                    )
                                    .clicked()
                                    {
                                        clear_pinned = true;
                                    }
                                },
                            );
                        });
                    });
                if jump_pinned {
                    app.scroll_to_msg_id = Some(pid);
                    app.highlight_msg = Some((pid, std::time::Instant::now()));
                }
                if clear_pinned {
                    if let Some(c) = app
                        .active_account_mut()
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                    {
                        c.pinned_message_id = None;
                        app.dirty = true;
                    }
                }
            }
        });

    // Sleek Bottom Composer Area
    egui::Panel::bottom("conversation-composer")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.chat)
                .inner_margin(Margin::symmetric(14, 8)),
        )
        .show(ui, |ui| {
            if let Some(reply) = app.replying_to.clone() {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (bar, _) = ui.allocate_exact_size(vec2(3.0, 26.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar, CornerRadius::same(2), palette.accent);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(format!("Replying to {}", reply.author))
                                        .size(11.5)
                                        .strong()
                                        .color(palette.accent),
                                );
                                render_singleline_emoji_label(
                                    ui,
                                    &reply.preview,
                                    11.5,
                                    palette.secondary,
                                    (ui.available_width() - 34.0).max(80.0),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(ui, palette, Icon::Close, 22.0, false, "Cancel")
                                        .clicked()
                                    {
                                        app.replying_to = None;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            } else if app.editing_message_id.is_some() {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Editing message")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(ui, palette, Icon::Close, 22.0, false, "Cancel (Esc)")
                                        .clicked()
                                    {
                                        app.editing_message_id = None;
                                        if let Some(c) = app
                                            .active_account_mut()
                                            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                        {
                                            c.draft.clear();
                                            crate::android_bridge::sync_ime_text("", 0);
                                        }
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            }

            if app.emoji_picker_open {
                let saved_stickers = app
                    .active_account()
                    .map(|a| a.saved_stickers.clone())
                    .unwrap_or_default();
                let mut picked_sticker: Option<String> = None;
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(8, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if app.emoji_react_target_msg.is_some() {
                                ui.label(
                                    RichText::new("React to message")
                                        .size(11.2)
                                        .strong()
                                        .color(palette.accent),
                                );
                                if ui
                                    .small_button(RichText::new("Cancel").size(10.8).color(palette.secondary))
                                    .clicked()
                                {
                                    app.emoji_react_target_msg = None;
                                    app.emoji_picker_open = false;
                                }
                            } else {
                                for (idx, lbl) in [
                                    (0usize, "Emoji".to_owned()),
                                    (1usize, format!("Stickers ({})", saved_stickers.len())),
                                ] {
                                    let active = app.emoji_picker_tab == idx;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(lbl).size(11.2).strong().color(
                                                    if active {
                                                        palette.on_accent
                                                    } else {
                                                        palette.secondary
                                                    },
                                                ),
                                            )
                                            .fill(if active {
                                                palette.accent
                                            } else {
                                                palette.surface
                                            })
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        app.emoji_picker_tab = idx;
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        if app.emoji_picker_tab == 0 || app.emoji_react_target_msg.is_some() {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.emoji_search_query)
                                        .desired_width((ui.available_width() - 34.0).max(60.0))
                                        .hint_text("Search emojis… (e.g. fire, kalp, flag)"),
                                );
                                if !app.emoji_search_query.is_empty()
                                    && ui.small_button("×").clicked()
                                {
                                    app.emoji_search_query.clear();
                                }
                            });
                            ui.add_space(5.0);

                            let searching = !app.emoji_search_query.trim().is_empty();
                            if !searching {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                    let rec_active = app.emoji_category_idx == 0;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Recent").size(10.8).color(
                                                    if rec_active {
                                                        palette.on_accent
                                                    } else {
                                                        palette.secondary
                                                    },
                                                ),
                                            )
                                            .fill(if rec_active {
                                                palette.accent
                                            } else {
                                                palette.surface
                                            })
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        app.emoji_category_idx = 0;
                                    }
                                    for (c_idx, cat) in
                                        crate::emoji::EmojiCategory::ALL.iter().enumerate()
                                    {
                                        let slot = c_idx + 1;
                                        let active = app.emoji_category_idx == slot;
                                        if crate::emoji::emoji_button(
                                            ui,
                                            cat.icon(),
                                            25.0,
                                            if active {
                                                palette.accent_dim
                                            } else {
                                                palette.surface
                                            },
                                            palette.surface_hover,
                                            if active {
                                                palette.accent
                                            } else {
                                                palette.outline
                                            },
                                            cat.label(),
                                        )
                                        .clicked()
                                        {
                                            app.emoji_category_idx = slot;
                                        }
                                    }
                                });
                                ui.add_space(5.0);
                            }

                            let mut items: Vec<(String, &'static str)> = Vec::new();
                            if searching {
                                for entry in crate::emoji::search_emojis(&app.emoji_search_query, 48) {
                                    items.push((entry.emoji.to_owned(), entry.name));
                                }
                            } else if app.emoji_category_idx == 0 {
                                for em in &app.settings.recent_emojis {
                                    items.push((em.clone(), "Recent"));
                                }
                                for &(em, lbl) in crate::emoji::PICKER_EMOJIS {
                                    if !items.iter().any(|(existing, _)| existing == em) {
                                        items.push((em.to_owned(), lbl));
                                    }
                                }
                            } else if let Some(&cat) =
                                crate::emoji::EmojiCategory::ALL.get(app.emoji_category_idx - 1)
                            {
                                for entry in crate::emoji::EMOJI_CATALOG
                                    .iter()
                                    .filter(|e| e.category == cat)
                                {
                                    items.push((entry.emoji.to_owned(), entry.name));
                                }
                            }

                            let mut picked_emoji: Option<String> = None;
                            if items.is_empty() {
                                ui.label(
                                    RichText::new("No matching emojis found.")
                                        .size(11.5)
                                        .color(palette.dim),
                                );
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("emoji-grid-scroll")
                                    .max_height(if is_mobile { 175.0 } else { 205.0 })
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                            for (emoji, label) in &items {
                                                if crate::emoji::emoji_button(
                                                    ui,
                                                    emoji,
                                                    30.0,
                                                    palette.surface,
                                                    palette.surface_hover,
                                                    palette.outline,
                                                    label,
                                                )
                                                .clicked()
                                                {
                                                    picked_emoji = Some(emoji.clone());
                                                }
                                            }
                                        });
                                    });
                            }
                            if let Some(emoji) = picked_emoji {
                                app.record_recent_emoji(&emoji);
                                if let Some(target_mid) = app.emoji_react_target_msg.take() {
                                    app.react_to_message(chat_id, target_mid, &emoji);
                                    app.emoji_picker_open = false;
                                } else {
                                    let synced = app
                                        .active_account_mut()
                                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                        .map(|c| {
                                            c.draft.push_str(&emoji);
                                            (c.draft.clone(), c.draft.encode_utf16().count())
                                        });
                                    if let Some((txt, cur)) = synced {
                                        crate::android_bridge::sync_ime_text(&txt, cur);
                                    }
                                }
                            }
                        } else if saved_stickers.is_empty() {
                            ui.label(
                                RichText::new("No stickers cached yet — stickers you receive will appear here for one-click reuse.")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        } else {
                            ScrollArea::vertical()
                                .id_salt("stickers-grid-scroll")
                                .max_height(170.0)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                        for st_path in &saved_stickers {
                                            let tex = app.media_texture(ui.ctx(), st_path);
                                            let (r, resp) = ui.allocate_exact_size(
                                                vec2(52.0, 52.0),
                                                Sense::click(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(8),
                                                if resp.hovered() {
                                                    palette.surface_hover
                                                } else {
                                                    palette.surface
                                                },
                                            );
                                            if let Some(t) = tex {
                                                ui.painter().image(
                                                    t.id(),
                                                    r.shrink(4.0),
                                                    egui::Rect::from_min_max(
                                                        pos2(0.0, 0.0),
                                                        pos2(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            } else {
                                                ui.painter().text(
                                                    r.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "Sticker",
                                                    FontId::proportional(10.0),
                                                    palette.secondary,
                                                );
                                            }
                                            if resp.on_hover_text("Send sticker").clicked() {
                                                picked_sticker = Some(st_path.clone());
                                            }
                                        }
                                    });
                                });
                        }
                    });
                if let Some(st) = picked_sticker {
                    app.send_sticker_file(st);
                }
                ui.add_space(5.0);
            }

            // Inline `:shortcode:` emoji autocomplete strip while typing
            let shortcode_suggestions: Option<(usize, Vec<&'static crate::emoji::EmojiEntry>)> = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| {
                    let (colon_idx, q) = crate::emoji::extract_colon_shortcode(&c.draft)?;
                    let hits = crate::emoji::search_emojis(q, 7);
                    (!hits.is_empty()).then_some((colon_idx, hits))
                });
            if let Some((colon_idx, hits)) = shortcode_suggestions {
                let mut chosen_sc: Option<&'static str> = None;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ScrollArea::horizontal()
                            .id_salt("emoji-shortcode-strip")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for entry in hits {
                                        let clicked = crate::emoji::emoji_button(
                                            ui,
                                            entry.emoji,
                                            26.0,
                                            palette.panel,
                                            palette.surface_hover,
                                            palette.outline,
                                            entry.name,
                                        )
                                        .clicked();
                                        let lbl_clicked = ui
                                            .small_button(
                                                RichText::new(entry.name)
                                                    .size(11.0)
                                                    .color(palette.secondary),
                                            )
                                            .clicked();
                                        if clicked || lbl_clicked {
                                            chosen_sc = Some(entry.emoji);
                                        }
                                    }
                                });
                            });
                    });
                if let Some(em) = chosen_sc {
                    app.record_recent_emoji(em);
                    let synced = app
                        .active_account_mut()
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                        .and_then(|c| {
                            if colon_idx <= c.draft.len() && c.draft.is_char_boundary(colon_idx) {
                                c.draft.replace_range(colon_idx.., &format!("{em} "));
                                Some((c.draft.clone(), c.draft.encode_utf16().count()))
                            } else {
                                None
                            }
                        });
                    if let Some((txt, cur)) = synced {
                        crate::android_bridge::sync_ime_text(&txt, cur);
                    }
                }
                ui.add_space(4.0);
            }

            // Inline Group `@mention` autocomplete strip while typing `@`
            let at_mention_state: Option<(usize, Vec<String>)> = if chat_meta.is_group {
                app.active_account()
                    .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                    .and_then(|c| {
                        let (at_idx, q) = crate::search::extract_at_mention(&c.draft)?;
                        let ql = q.to_lowercase();
                        let mut seen = std::collections::HashSet::new();
                        let mut candidates = Vec::new();
                        for p in &c.participant_entries {
                            let label = p
                                .display_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .unwrap_or_else(|| crate::live::friendly_jid_name(&p.jid));
                            let low = label.to_lowercase();
                            if (ql.is_empty() || low.contains(&ql)) && seen.insert(low) {
                                candidates.push(label);
                            }
                        }
                        for p in &c.participants {
                            let trimmed = p.trim();
                            if !trimmed.is_empty() {
                                let low = trimmed.to_lowercase();
                                if (ql.is_empty() || low.contains(&ql)) && seen.insert(low) {
                                    candidates.push(trimmed.to_owned());
                                }
                            }
                        }
                        for m in c.messages.iter().rev().take(60) {
                            if !m.outgoing && !m.sender.trim().is_empty() {
                                let low = m.sender.to_lowercase();
                                if (ql.is_empty() || low.contains(&ql)) && seen.insert(low) {
                                    candidates.push(m.sender.clone());
                                }
                            }
                        }
                        candidates.truncate(8);
                        (!candidates.is_empty()).then_some((at_idx, candidates))
                    })
            } else {
                None
            };
            if let Some((at_idx, candidates)) = &at_mention_state {
                let mut chosen_mention: Option<String> = None;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ScrollArea::horizontal()
                            .id_salt("at-mention-strip")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for name in candidates {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("@{name}"))
                                                        .size(11.5)
                                                        .color(palette.accent),
                                                )
                                                .fill(palette.accent_dim)
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                        {
                                            chosen_mention = Some(name.clone());
                                        }
                                    }
                                });
                            });
                    });
                if let Some(mname) = chosen_mention {
                    let synced = app
                        .active_account_mut()
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                        .and_then(|c| {
                            if *at_idx <= c.draft.len() && c.draft.is_char_boundary(*at_idx) {
                                c.draft.replace_range(*at_idx.., &format!("@{mname} "));
                                Some((c.draft.clone(), c.draft.encode_utf16().count()))
                            } else {
                                None
                            }
                        });
                    if let Some((txt, cur)) = synced {
                        crate::android_bridge::sync_ime_text(&txt, cur);
                    }
                }
                ui.add_space(4.0);
            }

            // Show a crisp full-color preview bar whenever the draft contains emojis on desktop so the
            // user sees their actual emojis live (Android EditText already renders system color emoji).
            let draft_has_emoji = if cfg!(target_os = "android") {
                None
            } else {
                app.active_account()
                    .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                    .and_then(|c| {
                        if crate::emoji::contains_emoji(&c.draft) {
                            Some(c.draft.clone())
                        } else {
                            None
                        }
                    })
            };
            if let Some(draft_preview) = draft_has_emoji {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        let max_prev_w = (ui.available_width() - 8.0).max(80.0);
                        crate::emoji::paint_multiline_with_emoji(
                            ui,
                            &draft_preview,
                            FontId::proportional(13.0),
                            palette.text,
                            max_prev_w,
                        );
                    });
                ui.add_space(4.0);
            }

            if app.attach_menu_open {
                if is_mobile {
                    Frame::new()
                        .fill(palette.overlay)
                        .stroke(Stroke::new(1.0, palette.outline_strong))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Share & Tools")
                                        .size(13.0)
                                        .strong()
                                        .color(palette.secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            palette,
                                            Icon::Close,
                                            32.0,
                                            false,
                                            "Close",
                                        )
                                        .clicked()
                                        {
                                            app.attach_menu_open = false;
                                        }
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            let tile_w = ((ui.available_width() - 16.0) / 3.0).max(76.0);
                            let mut picked: Option<u8> = None;
                            egui::Grid::new("mobile-attach-grid")
                                .num_columns(3)
                                .spacing(vec2(8.0, 8.0))
                                .show(ui, |ui| {
                                    let tiles: [(u8, &str, Color32); 7] = [
                                        (0, "Photo / File", palette.accent),
                                        (1, "GIFs", Color32::from_rgb(0x29, 0xa9, 0xeb)),
                                        (2, "Poll", Color32::from_rgb(0xf5, 0x9e, 0x0b)),
                                        (3, "Location", Color32::from_rgb(0x22, 0xc5, 0x5e)),
                                        (4, "Schedule", Color32::from_rgb(0x62, 0x64, 0xa7)),
                                        (5, "Snippets (/)", Color32::from_rgb(0xe1, 0x30, 0x6c)),
                                        (6, "Format (Aa)", palette.secondary),
                                    ];
                                    for (idx, (id, lbl, tint)) in tiles.into_iter().enumerate() {
                                        let btn = ui.add_sized(
                                            vec2(tile_w, 54.0),
                                            egui::Button::new(
                                                RichText::new(lbl).size(12.5).strong().color(
                                                    palette.text,
                                                ),
                                            )
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, tint))
                                            .corner_radius(CornerRadius::same(12)),
                                        );
                                        if btn.clicked() {
                                            picked = Some(id);
                                        }
                                        if (idx + 1) % 3 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            match picked {
                                Some(0) => {
                                    app.open_file_picker();
                                    app.attach_menu_open = false;
                                }
                                Some(1) => {
                                    app.gif_picker_open = !app.gif_picker_open;
                                    app.attach_menu_open = false;
                                    if app.gif_picker_open
                                        && app.gif_results.is_empty()
                                        && !app.gif_loading
                                    {
                                        app.search_gifs();
                                    }
                                }
                                Some(2) => {
                                    app.poll_modal_open = true;
                                    app.attach_menu_open = false;
                                }
                                Some(3) => {
                                    app.location_modal_open = true;
                                    app.attach_menu_open = false;
                                }
                                Some(4) => {
                                    app.schedule_picker_open = !app.schedule_picker_open;
                                    app.attach_menu_open = false;
                                }
                                Some(5) => {
                                    app.quick_replies_open = !app.quick_replies_open;
                                    app.attach_menu_open = false;
                                }
                                Some(6) => {
                                    app.format_bar_open = !app.format_bar_open;
                                    app.attach_menu_open = false;
                                }
                                _ => {}
                            }
                        });
                } else {
                    Frame::new()
                        .fill(palette.overlay)
                        .stroke(Stroke::new(1.0, palette.outline_strong))
                        .corner_radius(CornerRadius::same(11))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Attach Photo or File…")
                                                .size(12.2)
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    app.open_file_picker();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Paste Clipboard Image")
                                                .size(12.0)
                                                .color(palette.text),
                                        )
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    if !app.attach_clipboard_image() {
                                        app.push_toast(
                                            "No Image in Clipboard",
                                            "Copy an image or screenshot first, or drop a file onto the window.",
                                            "Media",
                                        );
                                    }
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Create Poll")
                                                .size(12.0)
                                                .color(palette.text),
                                        )
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    app.poll_modal_open = true;
                                    app.attach_menu_open = false;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Share Location")
                                                .size(12.0)
                                                .color(palette.text),
                                        )
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    app.location_modal_open = true;
                                    app.attach_menu_open = false;
                                }
                                ui.label(
                                    RichText::new(
                                        "Tip: drag & drop files here or press Ctrl+V for images",
                                    )
                                    .size(11.0)
                                    .color(palette.dim),
                                );
                                if icon_button(ui, palette, Icon::Close, 20.0, false, "Close")
                                    .clicked()
                                {
                                    app.attach_menu_open = false;
                                }
                            });
                        });
                }
                ui.add_space(5.0);
            }

            if let Some(pending) = app.pending_attachment.clone() {
                let preview_tex = pending
                    .preview_path
                    .as_deref()
                    .and_then(|p| app.media_texture(ui.ctx(), p));
                let sz = pending.bytes.len() as u64;
                let size_lbl = if sz >= 1_048_576 {
                    format!("{:.1} MB", sz as f64 / 1_048_576.0)
                } else {
                    format!("{} KB", (sz / 1024).max(1))
                };
                let mut clear_pending = false;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(tex) = preview_tex {
                                let tsize = tex.size_vec2();
                                let aspect = (tsize.x / tsize.y.max(1.0)).clamp(0.5, 2.0);
                                let h = 44.0;
                                let w = h * aspect;
                                ui.add(
                                    egui::Image::new((tex.id(), vec2(w, h)))
                                        .corner_radius(CornerRadius::same(6)),
                                );
                            } else {
                                let (ic_r, _) =
                                    ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(ic_r.center(), 16.0, palette.accent_dim);
                                paint_icon(
                                    ui.painter(),
                                    ic_r.shrink(8.0),
                                    Icon::FileDoc,
                                    palette.accent,
                                );
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(&pending.filename)
                                        .size(12.5)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · Ready to send",
                                        if pending.is_image { "Photo" } else { "File" },
                                        size_lbl
                                    ))
                                    .size(11.0)
                                    .color(palette.accent),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        22.0,
                                        false,
                                        "Remove attachment",
                                    )
                                    .clicked()
                                    {
                                        clear_pending = true;
                                    }
                                },
                            );
                        });
                    });
                if clear_pending {
                    app.pending_attachment = None;
                }
                ui.add_space(5.0);
            }

            // Multi-select bulk action bar (Copy, Forward, Star, Delete)
            if app.multi_select_mode {
                let count = app.selected_msg_ids.len();
                let mut do_copy_all = false;
                let mut do_forward_all = false;
                let mut do_star_all = false;
                let mut do_delete_all = false;
                let mut do_cancel_select = false;

                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(format!("{count} selected"))
                                    .size(12.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            if ui
                                .add_enabled(
                                    count > 0,
                                    egui::Button::new(RichText::new("Copy").size(11.5).color(palette.text))
                                        .fill(palette.surface)
                                        .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                do_copy_all = true;
                            }
                            if ui
                                .add_enabled(
                                    count > 0,
                                    egui::Button::new(RichText::new("Forward").size(11.5).color(palette.text))
                                        .fill(palette.surface)
                                        .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                do_forward_all = true;
                            }
                            if ui
                                .add_enabled(
                                    count > 0,
                                    egui::Button::new(RichText::new("Star").size(11.5).color(palette.text))
                                        .fill(palette.surface)
                                        .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                do_star_all = true;
                            }
                            if ui
                                .add_enabled(
                                    count > 0,
                                    egui::Button::new(
                                        RichText::new("Delete").size(11.5).color(palette.danger),
                                    )
                                    .fill(palette.surface)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                do_delete_all = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(
                                            RichText::new("Done (Esc)")
                                                .size(11.0)
                                                .color(palette.secondary),
                                        )
                                        .clicked()
                                    {
                                        do_cancel_select = true;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);

                if do_copy_all {
                    let text = app.copy_selected_messages_text(chat_id);
                    if !text.is_empty() {
                        crate::android_bridge::copy_to_clipboard(&text);
                        ui.ctx().copy_text(text);
                        app.push_toast(
                            "Copied",
                            format!("Copied {count} message(s) to clipboard."),
                            "Chat",
                        );
                    }
                    app.multi_select_mode = false;
                    app.selected_msg_ids.clear();
                } else if do_forward_all {
                    let ids: Vec<u64> = app.selected_msg_ids.iter().copied().collect();
                    if let Some(&first_id) = ids.first() {
                        app.multi_forward_msgs = ids;
                        app.forward_target = Some((chat_id, first_id));
                        app.forward_query.clear();
                    }
                } else if do_star_all {
                    app.star_selected_messages(chat_id);
                } else if do_delete_all {
                    app.delete_selected_messages_for_me(chat_id);
                } else if do_cancel_select {
                    app.multi_select_mode = false;
                    app.selected_msg_ids.clear();
                }
            }

            // Pending scheduled messages for this conversation
            let chat_scheduled: Vec<(u64, String, i64)> = app
                .scheduled_messages
                .iter()
                .filter(|s| s.account_id == app.active_account_id && s.chat_id == chat_id)
                .map(|s| (s.id, s.body.clone(), s.send_at_secs))
                .collect();
            if !chat_scheduled.is_empty() {
                let mut send_sched_now: Option<u64> = None;
                let mut cancel_sched_id: Option<u64> = None;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        for (sid, body, send_at) in &chat_scheduled {
                            let when = chrono::TimeZone::timestamp_opt(&chrono::Local, *send_at, 0)
                                .single()
                                .map(|dt| dt.format("%H:%M (%b %d)").to_string())
                                .unwrap_or_else(|| "Soon".to_owned());
                            let short: String = body.replace('\n', " ").chars().take(46).collect();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Scheduled · {when}"))
                                        .size(11.0)
                                        .strong()
                                        .color(palette.accent),
                                );
                                ui.label(RichText::new(short).size(11.5).color(palette.secondary));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button(RichText::new("×").size(11.0).color(palette.danger))
                                            .on_hover_text("Cancel scheduled message")
                                            .clicked()
                                        {
                                            cancel_sched_id = Some(*sid);
                                        }
                                        if ui
                                            .small_button(
                                                RichText::new("Send now")
                                                    .size(10.5)
                                                    .color(palette.accent),
                                            )
                                            .clicked()
                                        {
                                            send_sched_now = Some(*sid);
                                        }
                                    },
                                );
                            });
                        }
                    });
                ui.add_space(4.0);
                if let Some(sid) = send_sched_now {
                    app.send_scheduled_now(sid);
                } else if let Some(sid) = cancel_sched_id {
                    app.cancel_scheduled(sid);
                }
            }

            // Schedule Picker Popover
            if app.schedule_picker_open {
                let mut chosen_send_at: Option<i64> = None;
                let now_utc = chrono::Utc::now().timestamp();
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("Schedule message:")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            for (label, secs) in [
                                ("In 15m", now_utc + 15 * 60),
                                ("In 1h", now_utc + 3600),
                                ("In 3h", now_utc + 3 * 3600),
                                ("Tomorrow 09:00", tomorrow_at_9am_secs()),
                            ] {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label).size(11.0).color(palette.text),
                                        )
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline))
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .clicked()
                                {
                                    chosen_send_at = Some(secs);
                                }
                            }
                            ui.add(
                                TextEdit::singleline(&mut app.schedule_custom_time)
                                    .desired_width(54.0)
                                    .hint_text("HH:MM"),
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Set")
                                            .size(11.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                if let Some(ts) = parse_custom_hhmm_secs(&app.schedule_custom_time) {
                                    chosen_send_at = Some(ts);
                                }
                            }
                        });
                    });
                ui.add_space(5.0);
                if let Some(ts) = chosen_send_at {
                    app.schedule_draft(chat_id, ts);
                }
            }

            let draft_now = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .map(|c| c.draft.clone())
                .unwrap_or_default();

            // Group @Mentions Autocomplete Picker (triggers whenever typing `@` or `@name` in a group)
            if chat_meta.is_group {
                let mention_token: Option<(usize, String)> = draft_now.rfind('@').and_then(|pos| {
                    let prev_ok = pos == 0
                        || draft_now[..pos]
                            .chars()
                            .last()
                            .is_some_and(|ch| ch.is_whitespace());
                    let after = &draft_now[pos + 1..];
                    if prev_ok && !after.contains(char::is_whitespace) && after.len() <= 24 {
                        Some((pos, after.to_lowercase()))
                    } else {
                        None
                    }
                });
                if let Some((at_pos, filter)) = mention_token {
                    let members: Vec<String> = app
                        .active_account()
                        .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                        .map(|c| {
                            app.resolve_group_participants(c)
                                .into_iter()
                                .map(|(name, _, _)| name)
                                .filter(|n| filter.is_empty() || n.to_lowercase().contains(&filter))
                                .take(8)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !members.is_empty() {
                        let mut picked_member: Option<String> = None;
                        Frame::new()
                            .fill(palette.overlay)
                            .stroke(Stroke::new(1.0, palette.accent))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                                    ui.label(
                                        RichText::new("Mention:")
                                            .size(11.0)
                                            .strong()
                                            .color(palette.accent),
                                    );
                                    for name in &members {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("@{name}"))
                                                        .size(11.5)
                                                        .color(palette.text),
                                                )
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                        {
                                            picked_member = Some(name.clone());
                                        }
                                    }
                                });
                            });
                        ui.add_space(4.0);
                        if let Some(mname) = picked_member {
                            let synced = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                .and_then(|c| {
                                    if at_pos <= c.draft.len() && c.draft.is_char_boundary(at_pos) {
                                        c.draft.truncate(at_pos);
                                        c.draft.push('@');
                                        c.draft.push_str(&mname);
                                        c.draft.push(' ');
                                        Some((c.draft.clone(), c.draft.encode_utf16().count()))
                                    } else {
                                        None
                                    }
                                });
                            if let Some((txt, cur)) = synced {
                                crate::android_bridge::sync_ime_text(&txt, cur);
                            }
                        }
                    }
                }
            }
            let slash_query: Option<String> = draft_now
                .strip_prefix('/')
                .filter(|s| !s.contains(' ') && !s.contains('\n'))
                .map(|s| s.to_lowercase());
            let show_quick_replies = app.quick_replies_open || slash_query.is_some();

            if show_quick_replies {
                let filter_q = slash_query.as_deref().unwrap_or("");
                let mut insert_text: Option<String> = None;
                let mut remove_idx: Option<usize> = None;
                let mut add_snippet = false;

                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Quick Replies")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.label(
                                RichText::new("Type /shortcut or click to insert")
                                    .size(10.5)
                                    .color(palette.dim),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        20.0,
                                        false,
                                        "Close quick replies",
                                    )
                                    .clicked()
                                    {
                                        app.quick_replies_open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);

                        let mut any_shown = false;
                        for (idx, snip) in app.settings.quick_replies.iter().enumerate() {
                            let sc_l = snip.shortcut.to_lowercase();
                            let txt_l = snip.text.to_lowercase();
                            if !filter_q.is_empty()
                                && !sc_l.contains(filter_q)
                                && !txt_l.contains(filter_q)
                            {
                                continue;
                            }
                            any_shown = true;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!("/{}", snip.shortcut))
                                                .size(11.0)
                                                .strong()
                                                .color(palette.accent),
                                        )
                                        .fill(palette.accent_dim)
                                        .corner_radius(CornerRadius::same(6)),
                                    )
                                    .clicked()
                                {
                                    insert_text = Some(snip.text.clone());
                                }
                                let preview_w = (ui.available_width() - 32.0).max(80.0);
                                let resp = ui
                                    .scope(|ui| {
                                        render_singleline_emoji_label(
                                            ui,
                                            &snip.text,
                                            11.8,
                                            palette.text,
                                            preview_w,
                                        );
                                    })
                                    .response
                                    .interact(Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    insert_text = Some(snip.text.clone());
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button(
                                                RichText::new("×")
                                                    .size(11.0)
                                                    .color(palette.dim),
                                            )
                                            .on_hover_text("Remove snippet")
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        }
                        if !any_shown {
                            ui.label(
                                RichText::new("No matching snippets — add a new one below")
                                    .size(11.0)
                                    .color(palette.dim),
                            );
                        }
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.add(
                                TextEdit::singleline(&mut app.new_snippet_shortcut)
                                    .desired_width(72.0)
                                    .hint_text("shortcut"),
                            );
                            let txt_w = (ui.available_width() - 62.0).max(90.0);
                            let r_txt = ui.add(
                                TextEdit::singleline(&mut app.new_snippet_text)
                                    .desired_width(txt_w)
                                    .hint_text("New quick reply text…"),
                            );
                            let add_clicked = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Add")
                                            .size(11.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                                || (r_txt.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                            if add_clicked {
                                add_snippet = true;
                            }
                        });
                    });

                if let Some(txt) = insert_text {
                    let synced = app
                        .active_account_mut()
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                        .map(|c| {
                            if slash_query.is_some() {
                                c.draft = txt;
                            } else if c.draft.is_empty() || c.draft.ends_with(' ') {
                                c.draft.push_str(&txt);
                            } else {
                                c.draft.push(' ');
                                c.draft.push_str(&txt);
                            }
                            (c.draft.clone(), c.draft.encode_utf16().count())
                        });
                    if let Some((draft_txt, cur)) = synced {
                        crate::android_bridge::sync_ime_text(&draft_txt, cur);
                    }
                    app.quick_replies_open = false;
                }
                if let Some(idx) = remove_idx {
                    if idx < app.settings.quick_replies.len() {
                        app.settings.quick_replies.remove(idx);
                        app.dirty = true;
                    }
                }
                if add_snippet {
                    let sc = app
                        .new_snippet_shortcut
                        .trim()
                        .trim_start_matches('/')
                        .replace(' ', "");
                    let txt = app.new_snippet_text.trim().to_owned();
                    if !sc.is_empty() && !txt.is_empty() {
                        app.settings.quick_replies.push(crate::model::QuickReplySnippet {
                            shortcut: sc,
                            text: txt,
                        });
                        app.new_snippet_shortcut.clear();
                        app.new_snippet_text.clear();
                        app.dirty = true;
                    }
                }
                ui.add_space(5.0);
            }

            // Formatting toolbar (*bold*, _italic_, ~strikethrough~, `code`)
            if app.format_bar_open && !app.voice_recorder.is_recording() && app.recorded_voice_preview.is_none() {
                let mut apply_marker: Option<&str> = None;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new("Format:").size(11.0).color(palette.dim));
                            for (label, marker, tip) in [
                                ("B", "*", "Bold (*text*)"),
                                ("I", "_", "Italic (_text_)"),
                                ("S", "~", "Strikethrough (~text~)"),
                                ("</>", "`", "Monospace (`text`)"),
                            ] {
                                let rt = match marker {
                                    "*" => RichText::new(label).size(11.5).strong(),
                                    "_" => RichText::new(label).size(11.5).italics(),
                                    "~" => RichText::new(label).size(11.5).strikethrough(),
                                    _ => RichText::new(label).size(11.0).monospace(),
                                };
                                if ui
                                    .add(
                                        egui::Button::new(rt.color(palette.text))
                                            .fill(palette.panel)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(6)),
                                    )
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    apply_marker = Some(marker);
                                }
                            }
                        });
                    });
                ui.add_space(4.0);
                if let Some(marker) = apply_marker {
                    let synced = app
                        .active_account_mut()
                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                        .map(|c| {
                            let trimmed = c.draft.trim();
                            if trimmed.is_empty() {
                                c.draft.push_str(marker);
                                c.draft.push_str("text");
                                c.draft.push_str(marker);
                            } else {
                                c.draft = format!("{marker}{trimmed}{marker}");
                            }
                            (c.draft.clone(), c.draft.encode_utf16().count())
                        });
                    if let Some((draft_txt, cur)) = synced {
                        crate::android_bridge::sync_ime_text(&draft_txt, cur);
                    }
                }
            }

            // GIF Search Picker panel
            if app.gif_picker_open
                && !app.voice_recorder.is_recording()
                && app.recorded_voice_preview.is_none()
            {
                let mut trigger_gif_search = false;
                let mut picked_gif: Option<crate::desktop_services::GifSearchItem> = None;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let search_resp = ui.add(
                                TextEdit::singleline(&mut app.gif_search_query)
                                    .hint_text("Search Tenor GIFs…")
                                    .desired_width((ui.available_width() - 104.0).max(60.0)),
                            );
                            if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                trigger_gif_search = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Search").size(11.5).color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                trigger_gif_search = true;
                            }
                            if icon_button(ui, palette, Icon::Close, 22.0, false, "Close GIF picker")
                                .clicked()
                            {
                                app.gif_picker_open = false;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (label, q) in [
                                ("Trending", ""),
                                ("Thumbs Up", "thumbs up"),
                                ("Laugh", "laugh"),
                                ("Cat", "cat"),
                                ("Heart", "heart"),
                                ("Party", "party"),
                            ] {
                                let selected = app.gif_search_query.eq_ignore_ascii_case(q);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label).size(10.5).color(if selected {
                                                palette.on_accent
                                            } else {
                                                palette.secondary
                                            }),
                                        )
                                        .fill(if selected {
                                            palette.accent
                                        } else {
                                            palette.panel
                                        })
                                        .corner_radius(CornerRadius::same(6)),
                                    )
                                    .clicked()
                                {
                                    app.gif_search_query = q.to_owned();
                                    trigger_gif_search = true;
                                }
                            }
                            if app.gif_sending {
                                ui.label(
                                    RichText::new("Sending GIF…")
                                        .size(11.0)
                                        .color(palette.accent),
                                );
                            }
                        });
                        ui.add_space(6.0);
                        if app.gif_loading && app.gif_results.is_empty() {
                            ui.label(
                                RichText::new("Loading GIFs…")
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        } else if app.gif_results.is_empty() {
                            ui.label(
                                RichText::new("No GIFs loaded yet — search above or pick a tag.")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        } else {
                            let items = app.gif_results.clone();
                            let thumb_paths = app.gif_thumb_paths.clone();
                            ScrollArea::vertical()
                                .id_salt("gif_picker_scroll")
                                .max_height(185.0)
                                .show(ui, |ui| {
                                    let avail = ui.available_width().max(140.0);
                                    let cols = ((avail / 118.0).floor() as usize).clamp(2, 4);
                                    let cell_w = ((avail - (cols as f32 - 1.0) * 6.0) / cols as f32).max(60.0);
                                    let cell_h = 74.0;
                                    for row in items.chunks(cols) {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            for item in row {
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    vec2(cell_w, cell_h),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect_filled(
                                                    rect,
                                                    CornerRadius::same(8),
                                                    palette.panel,
                                                );
                                                let tex = thumb_paths
                                                    .get(&item.preview_url)
                                                    .and_then(|p| app.media_texture(ui.ctx(), p));
                                                if let Some(tex) = tex {
                                                    let ts = tex.size_vec2();
                                                    let aspect = ts.x / ts.y.max(1.0);
                                                    let box_aspect = cell_w / cell_h;
                                                    let uv = if aspect > box_aspect {
                                                        let c = (1.0 - box_aspect / aspect) * 0.5;
                                                        egui::Rect::from_min_max(pos2(c, 0.0), pos2(1.0 - c, 1.0))
                                                    } else {
                                                        let c = (1.0 - aspect / box_aspect) * 0.5;
                                                        egui::Rect::from_min_max(pos2(0.0, c), pos2(1.0, 1.0 - c))
                                                    };
                                                    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                                                } else {
                                                    ui.painter().text(
                                                        rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        "GIF",
                                                        FontId::proportional(11.5),
                                                        palette.secondary,
                                                    );
                                                }
                                                if resp.hovered() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        CornerRadius::same(8),
                                                        Stroke::new(1.5, palette.accent),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                }
                                                if resp.on_hover_text(&item.title).clicked() {
                                                    picked_gif = Some(item.clone());
                                                }
                                            }
                                        });
                                        ui.add_space(6.0);
                                    }
                                });
                        }
                    });
                ui.add_space(5.0);
                if trigger_gif_search {
                    app.search_gifs();
                }
                if let Some(gif) = picked_gif {
                    app.send_gif_item(gif);
                }
            }

            let draft_non_empty = !draft_now.trim().is_empty() || app.pending_attachment.is_some();
            let mut send_now = false;
            let mut start_voice_rec = false;
            let mut stop_voice_rec = false;
            let mut cancel_voice_rec = false;
            let mut preview_voice_rec = false;
            let mut send_voice_rec = false;

            if app.voice_recorder.is_recording() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(120));
                let secs = app.voice_recorder.elapsed_secs();
                let bars = app.voice_recorder.live_bars();
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.2, palette.danger))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Close,
                                28.0,
                                false,
                                "Cancel recording",
                            )
                            .clicked()
                            {
                                cancel_voice_rec = true;
                            }
                            let (dot_r, _) =
                                ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_r.center(), 4.5, palette.danger);
                            ui.label(
                                RichText::new(format!("{}:{:02}", secs / 60, secs % 60))
                                    .size(13.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            let wave_w = (ui.available_width() - 120.0).clamp(60.0, 260.0);
                            let (wr, _) =
                                ui.allocate_exact_size(vec2(wave_w, 22.0), Sense::hover());
                            let count = bars.len().max(1);
                            let step = wr.width() / count as f32;
                            for (i, &b) in bars.iter().enumerate() {
                                let bh = ((b as f32 / 100.0) * 18.0).max(3.0);
                                let bx = wr.left() + i as f32 * step + step * 0.25;
                                let bar_r = egui::Rect::from_center_size(
                                    pos2(bx, wr.center().y),
                                    vec2((step * 0.52).clamp(2.0, 4.0), bh),
                                );
                                ui.painter().rect_filled(
                                    bar_r,
                                    CornerRadius::same(2),
                                    palette.accent,
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Send,
                                        28.0,
                                        true,
                                        "Send voice message",
                                    )
                                    .clicked()
                                    {
                                        send_voice_rec = true;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Preview")
                                                    .size(11.5)
                                                    .color(palette.text),
                                            )
                                            .fill(palette.surface_hover)
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .on_hover_text("Stop recording & listen before sending")
                                        .clicked()
                                    {
                                        stop_voice_rec = true;
                                    }
                                },
                            );
                        });
                    });
            } else if let Some((_, dur, ref bars)) = app.recorded_voice_preview {
                let bars = bars.clone();
                let is_playing_preview = app.playing_voice_id == Some(u64::MAX);
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.2, palette.accent))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Close,
                                28.0,
                                false,
                                "Discard voice message",
                            )
                            .clicked()
                            {
                                cancel_voice_rec = true;
                            }
                            if icon_button(
                                ui,
                                palette,
                                if is_playing_preview {
                                    Icon::Pause
                                } else {
                                    Icon::Play
                                },
                                28.0,
                                is_playing_preview,
                                "Play / pause voice preview",
                            )
                            .clicked()
                            {
                                preview_voice_rec = true;
                            }
                            ui.label(
                                RichText::new(format!("Voice note · {}:{:02}", dur / 60, dur % 60))
                                    .size(12.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            let wave_w = (ui.available_width() - 48.0).clamp(50.0, 220.0);
                            let (wr, _) =
                                ui.allocate_exact_size(vec2(wave_w, 22.0), Sense::hover());
                            let count = bars.len().max(1);
                            let step = wr.width() / count as f32;
                            for (i, &b) in bars.iter().enumerate() {
                                let bh = ((b as f32 / 100.0) * 18.0).max(3.0);
                                let bx = wr.left() + i as f32 * step + step * 0.25;
                                let bar_r = egui::Rect::from_center_size(
                                    pos2(bx, wr.center().y),
                                    vec2((step * 0.52).clamp(2.0, 4.0), bh),
                                );
                                ui.painter().rect_filled(
                                    bar_r,
                                    CornerRadius::same(2),
                                    if is_playing_preview {
                                        palette.accent
                                    } else {
                                        palette.secondary
                                    },
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Send,
                                        28.0,
                                        true,
                                        "Send voice message",
                                    )
                                    .clicked()
                                    {
                                        send_voice_rec = true;
                                    }
                                },
                            );
                        });
                    });
            } else if is_mobile {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let send_btn_sz = 44.0_f32;
                    let pill_w = (ui.available_width() - send_btn_sz - 6.0).max(120.0);
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline_strong))
                        .corner_radius(CornerRadius::same(24))
                        .inner_margin(Margin::symmetric(6, 5))
                        .show(ui, |ui| {
                            ui.set_width((pill_w - 14.0).max(100.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if icon_button(
                                    ui,
                                    palette,
                                    Icon::Smiley,
                                    38.0,
                                    app.emoji_picker_open,
                                    "Emoji picker",
                                )
                                .clicked()
                                {
                                    app.emoji_picker_open = !app.emoji_picker_open;
                                    app.gif_picker_open = false;
                                    app.attach_menu_open = false;
                                    app.quick_replies_open = false;
                                }

                                let input_w = (ui.available_width() - 42.0).max(48.0);
                                let (typed_send, edit_last) = render_composer_text_edit(
                                    ui,
                                    app,
                                    chat_id,
                                    palette,
                                    input_w,
                                    true,
                                    &at_mention_state,
                                );
                                if typed_send {
                                    send_now = true;
                                }
                                if edit_last {
                                    app.start_edit_last_sent_message(chat_id);
                                }

                                if icon_button(
                                    ui,
                                    palette,
                                    Icon::Plus,
                                    38.0,
                                    app.attach_menu_open,
                                    "Share & tools",
                                )
                                .clicked()
                                {
                                    app.attach_menu_open = !app.attach_menu_open;
                                    app.emoji_picker_open = false;
                                    app.gif_picker_open = false;
                                    app.quick_replies_open = false;
                                }
                            });
                        });

                    let active_send = draft_non_empty || app.pending_attachment.is_some();
                    let (s_rect, s_resp) =
                        ui.allocate_exact_size(vec2(send_btn_sz, send_btn_sz), Sense::click());
                    ui.painter().circle_filled(
                        s_rect.center(),
                        send_btn_sz * 0.5,
                        if active_send {
                            palette.accent
                        } else {
                            palette.surface
                        },
                    );
                    if !active_send {
                        ui.painter().circle_stroke(
                            s_rect.center(),
                            send_btn_sz * 0.5,
                            Stroke::new(1.0, palette.outline_strong),
                        );
                    }
                    paint_icon(
                        ui.painter(),
                        s_rect.shrink(12.0),
                        Icon::Send,
                        if active_send {
                            palette.on_accent
                        } else {
                            palette.dim
                        },
                    );
                    if s_resp.clicked() && active_send {
                        send_now = true;
                    }
                });
            } else {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Plus,
                                28.0,
                                app.attach_menu_open,
                                "Attach photo or document",
                            )
                            .clicked()
                            {
                                app.attach_menu_open = !app.attach_menu_open;
                                app.emoji_picker_open = false;
                                app.gif_picker_open = false;
                                app.quick_replies_open = false;
                            }

                            if icon_button(
                                ui,
                                palette,
                                Icon::Smiley,
                                28.0,
                                app.emoji_picker_open,
                                "Emoji picker",
                            )
                            .clicked()
                            {
                                app.emoji_picker_open = !app.emoji_picker_open;
                                app.gif_picker_open = false;
                                app.attach_menu_open = false;
                                app.quick_replies_open = false;
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("GIF").size(10.8).strong().color(
                                            if app.gif_picker_open {
                                                palette.on_accent
                                            } else {
                                                palette.secondary
                                            },
                                        ),
                                    )
                                    .fill(if app.gif_picker_open {
                                        palette.accent
                                    } else {
                                        palette.panel
                                    })
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .on_hover_text("Search & send animated GIFs")
                                .clicked()
                            {
                                app.gif_picker_open = !app.gif_picker_open;
                                app.emoji_picker_open = false;
                                app.attach_menu_open = false;
                                app.quick_replies_open = false;
                                app.format_bar_open = false;
                                if app.gif_picker_open
                                    && app.gif_results.is_empty()
                                    && !app.gif_loading
                                {
                                    app.search_gifs();
                                }
                            }

                            if icon_button(
                                ui,
                                palette,
                                Icon::Compose,
                                28.0,
                                app.quick_replies_open,
                                "Quick-reply snippets (or type /)",
                            )
                            .clicked()
                            {
                                app.quick_replies_open = !app.quick_replies_open;
                                app.emoji_picker_open = false;
                                app.gif_picker_open = false;
                                app.attach_menu_open = false;
                                app.format_bar_open = false;
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Aa").size(11.2).strong().color(
                                            if app.format_bar_open {
                                                palette.on_accent
                                            } else {
                                                palette.secondary
                                            },
                                        ),
                                    )
                                    .fill(if app.format_bar_open {
                                        palette.accent
                                    } else {
                                        palette.panel
                                    })
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .on_hover_text(
                                    "Formatting toolbar (*bold*, _italic_, ~strike~, `code`)",
                                )
                                .clicked()
                            {
                                app.format_bar_open = !app.format_bar_open;
                                app.emoji_picker_open = false;
                                app.gif_picker_open = false;
                                app.attach_menu_open = false;
                                app.quick_replies_open = false;
                            }

                            let input_w = (ui.available_width()
                                - if draft_non_empty { 90.0 } else { 38.0 })
                            .max(80.0);
                            let (typed_send, edit_last) = render_composer_text_edit(
                                ui,
                                app,
                                chat_id,
                                palette,
                                input_w,
                                false,
                                &at_mention_state,
                            );
                            if typed_send {
                                send_now = true;
                            }
                            if edit_last {
                                app.start_edit_last_sent_message(chat_id);
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if draft_non_empty {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Send,
                                        28.0,
                                        true,
                                        "Send (Enter)",
                                    )
                                    .clicked()
                                    {
                                        send_now = true;
                                    }
                                    if app.pending_attachment.is_none()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Later").size(10.8).color(
                                                        if app.schedule_picker_open {
                                                            palette.on_accent
                                                        } else {
                                                            palette.secondary
                                                        },
                                                    ),
                                                )
                                                .fill(if app.schedule_picker_open {
                                                    palette.accent
                                                } else {
                                                    palette.panel
                                                })
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .on_hover_text("Schedule message to send later")
                                            .clicked()
                                    {
                                        app.schedule_picker_open = !app.schedule_picker_open;
                                        app.emoji_picker_open = false;
                                        app.quick_replies_open = false;
                                    }
                                } else if icon_button(
                                    ui,
                                    palette,
                                    Icon::Mic,
                                    28.0,
                                    false,
                                    "Record voice message",
                                )
                                .clicked()
                                {
                                    start_voice_rec = true;
                                }
                            });
                        });
                    });
            }

            let (draft_words, draft_chars) = crate::search::count_words_and_chars(&draft_now);
            if draft_chars >= 80 {
                ui.add_space(3.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{draft_chars} chars · {draft_words} words"))
                            .size(10.2)
                            .color(palette.dim),
                    );
                });
            }

            if start_voice_rec {
                app.start_voice_recording();
            }
            if stop_voice_rec {
                app.stop_voice_recording();
            }
            if cancel_voice_rec {
                app.cancel_voice_recording();
            }
            if preview_voice_rec {
                app.toggle_preview_voice_recording();
            }
            if send_voice_rec {
                app.send_voice_recording();
            }

            if send_now {
                app.emoji_picker_open = false;
                app.quick_replies_open = false;
                if app.pending_attachment.is_some() {
                    let caption = app
                        .active_account()
                        .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                        .map(|c| c.draft.clone())
                        .unwrap_or_default();
                    app.send_pending_attachment(caption);
                } else {
                    app.send_draft();
                }
                if app
                    .active_account()
                    .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                    .is_some_and(|c| c.draft.is_empty())
                {
                    crate::android_bridge::sync_ime_text("", 0);
                }
            }
        });

    // Central Chat Canvas with Custom Wallpaper or Doodle Pattern, Date Pills & Snug Inline-Time Bubbles
    let wallpaper_path = chat_meta
        .custom_wallpaper_path
        .clone()
        .or_else(|| app.settings.custom_wallpaper_path.clone());
    let wallpaper_dim = app.settings.wallpaper_dim.clamp(0.25, 0.94);
    let show_doodle = app.settings.show_chat_doodle;
    let msg_font_size = if is_mobile {
        (app.settings.font_size_px + 1.5).clamp(14.5, 19.5)
    } else {
        app.settings.font_size_px.clamp(11.0, 18.0)
    };
    let wallpaper_tex = wallpaper_path
        .as_deref()
        .and_then(|p| app.media_texture(ui.ctx(), p));

    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas_rect = ui.max_rect();
            if let Some(tex) = wallpaper_tex.as_ref() {
                let ts = tex.size_vec2();
                let img_aspect = ts.x / ts.y.max(1.0);
                let box_aspect = canvas_rect.width() / canvas_rect.height().max(1.0);
                let uv = if img_aspect > box_aspect {
                    let c = (1.0 - box_aspect / img_aspect) * 0.5;
                    egui::Rect::from_min_max(pos2(c, 0.0), pos2(1.0 - c, 1.0))
                } else {
                    let c = (1.0 - img_aspect / box_aspect) * 0.5;
                    egui::Rect::from_min_max(pos2(0.0, c), pos2(1.0, 1.0 - c))
                };
                ui.painter()
                    .image(tex.id(), canvas_rect, uv, Color32::WHITE);
                ui.painter().rect_filled(
                    canvas_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(8, 9, 12, (wallpaper_dim * 255.0) as u8),
                );
            } else if show_doodle {
                paint_doodle_wallpaper(ui.painter(), canvas_rect, palette.doodle);
            }

            let parsed_conv_search = crate::search::parse_query(&app.conv_search_query);
            let conv_search_filter = app.conv_search_filter;
            let conv_search_active = app.conv_search_open
                && crate::search::is_active(&parsed_conv_search, conv_search_filter);
            let conv_filter_only = app.conv_search_filter_only;
            let double_click_to_reply = app.settings.double_click_to_reply;
            let overlay_blocking = app.locked
                || app.quick_switcher_open
                || app.starred_view_open
                || app.unified_inbox_open
                || app.attachment_preview_open
                || app.shortcuts_open
                || app.downloads_open
                || app.phone_dialog.open
                || app.account_form.open
                || app.link_modal_account_id.is_some()
                || app.message_info_target.is_some()
                || app.forward_target.is_some()
                || app.lightbox_image.is_some()
                || app.floating_monitor_open
                || app.poll_modal_open
                || app.location_modal_open
                || app.new_group_modal_open
                || app.status_modal_open
                || app.scheduled_modal_open
                || app.pending_encrypted_backup_path.is_some()
                || app.pending_incoming_share.is_some()
                || app.mobile_msg_sheet.is_some()
                || app.mobile_chat_sheet.is_some()
                || app.contact_info_open
                || app.screenshot_path.is_some()
                || egui::Popup::is_any_open(ui.ctx());
            let allow_bubble_swipe = is_mobile && !overlay_blocking;
            let mut action_download: Option<DocDownloadAction> = None;
            let mut action_load_inline_media: Option<InlineMediaLoadAction> = None;
            let mut action_open_lightbox: Option<u64> = None;
            let mut action_reply: Option<QuotedReply> = None;
            let mut action_react: Option<(u64, String)> = None;
            let mut action_star: Option<u64> = None;
            let mut action_delete: Option<(u64, bool)> = None;
            let mut action_edit: Option<(u64, String)> = None;
            let mut action_copy: Option<String> = None;
            let mut action_toggle_voice: Option<u64> = None;
            let mut action_seek_voice: Option<(u64, f32)> = None;
            let mut action_cycle_speed = false;
            let mut action_msg_info: Option<u64> = None;
            let mut action_forward: Option<u64> = None;
            let mut action_open_url: Option<String> = None;
            let mut action_message_phone: Option<String> = None;
            let mut action_remind: Option<(u64, i64)> = None;
            let mut action_toggle_select: Option<u64> = None;
            let mut action_pin_msg: Option<u64> = None;
            let mut action_vote_poll: Option<(u64, String)> = None;
            let mut action_translate: Option<(u64, String)> = None;
            let mut action_transcribe: Option<(u64, std::path::PathBuf)> = None;
            let mut action_open_emoji_react: Option<u64> = None;
            let mut action_open_mobile_sheet: Option<u64> = None;
            let mut action_fetch_history: Option<(bool, bool)> = None;
            let multi_select = app.multi_select_mode;
            let selected_ids = app.selected_msg_ids.clone();
            let pinned_msg_id = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| c.pinned_message_id);
            let privacy_blur = app.settings.privacy_blur;
            let scroll_target_id = app.scroll_to_msg_id;
            let mut scrolled_to_target = false;
            let active_highlight: Option<(u64, f32)> = app.highlight_msg.and_then(|(mid, ts)| {
                let elapsed = ts.elapsed().as_secs_f32();
                if elapsed < 2.6 {
                    Some((mid, (1.0 - elapsed / 2.6).clamp(0.0, 1.0)))
                } else {
                    None
                }
            });
            if active_highlight.is_some() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(30));
            } else if app.highlight_msg.is_some() {
                app.highlight_msg = None;
            }

            // Pre-resolve & cache live group sender names (recomputed only when roster/messages change)
            let is_group = chat_meta.is_group;
            let repair_inflight = chat_meta.wa_jid.as_ref().is_some_and(|jid| {
                app.history_repair_inflight
                    .contains(&(app.active_account_id, jid.clone()))
            });
            let (msg_count, contact_names_len, lid_pn_len) = app
                .active_account()
                .map(|a| {
                    let mc = a
                        .chats
                        .iter()
                        .find(|c| c.id == chat_id)
                        .map_or(0, |c| c.messages.len());
                    (mc, a.contact_names.len(), a.lid_pn_map.len())
                })
                .unwrap_or((0, 0, 0));
            let sender_cache_key = (
                chat_id,
                msg_count,
                contact_names_len,
                lid_pn_len,
                repair_inflight,
            );
            let sender_display_map: std::sync::Arc<
                std::collections::HashMap<u64, (String, Color32)>,
            > = if !is_group {
                std::sync::Arc::new(std::collections::HashMap::new())
            } else if let Some((_, map)) = app
                .conv_sender_cache
                .as_ref()
                .filter(|(k, _)| *k == sender_cache_key)
            {
                map.clone()
            } else {
                let map = std::sync::Arc::new(app.resolve_group_senders_for_chat(chat_id));
                app.conv_sender_cache = Some((sender_cache_key, map.clone()));
                map
            };

            let playing_id = app.playing_voice_id;
            let voice_progress = app.voice_progress;
            let voice_speed = app.voice_speed;
            let bubble_style = app.settings.bubble_style;
            let group_others_count: Option<usize> = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| {
                    if !c.is_group {
                        return None;
                    }
                    let total = c
                        .participant_count
                        .map(|n| n as usize)
                        .filter(|&n| n >= 2)
                        .or_else(|| {
                            let n = c.participant_entries.len().max(c.participants.len());
                            (n >= 2).then_some(n)
                        })?;
                    Some(total.saturating_sub(1).max(1))
                });

            let mut missing_media_paths: Vec<String> = Vec::new();
            let mut missing_remote_media: Vec<InlineMediaLoadAction> = Vec::new();
            let mut missing_preview_urls: Vec<String> = Vec::new();
            let active_account_id = app.active_account_id;
            let outer_avail_w = ui.available_width();
            let pad_x = if is_mobile { 10 } else { 16 };
            let pad_y = if is_mobile { 6 } else { 8 };
            let inner_avail_w = (outer_avail_w - pad_x as f32 * 2.0).max(140.0);
            let max_bubble_w = if is_mobile {
                (inner_avail_w * 0.84).min(360.0).max(inner_avail_w.min(160.0))
            } else {
                (inner_avail_w * 0.62).min(500.0).max(inner_avail_w.min(200.0))
            };
            let heights_cache_key = (
                chat_id,
                max_bubble_w.round() as i32,
                (msg_font_size * 10.0).round() as i32,
                bubble_style as u8,
                conv_search_active && conv_filter_only,
            );
            if app.conv_row_heights_key != heights_cache_key {
                app.conv_row_heights_key = heights_cache_key;
                app.conv_row_heights.clear();
            }
            let mut heights_map = std::mem::take(&mut app.conv_row_heights);

            let unread_divider = if !conv_search_active {
                app.open_chat_unread_divider
                    .filter(|(cid, _, _)| *cid == chat_id)
            } else {
                None
            };
            let force_scroll_bottom = app.force_scroll_to_bottom_chat == Some(chat_id);
            let hist_state_opt = chat_meta
                .wa_jid
                .as_ref()
                .and_then(|j| app.history_fetch_meta.get(&(active_account_id, j.clone())));
            let hist_inflight = hist_state_opt.is_some_and(|s| s.inflight_since.is_some());
            let hist_exhausted = hist_state_opt.is_some_and(|s| s.exhausted);
            let is_live_connected = app.link_status(active_account_id).is_connected();
            let conv_scroll_animated = !cfg!(target_os = "android") && !app.settings.reduce_motion;
            let scroll_out = ScrollArea::vertical()
                .id_salt(("conv-scroll", chat_id))
                .auto_shrink([false, false])
                .max_width(outer_avail_w.max(1.0))
                .stick_to_bottom(true)
                .animated(conv_scroll_animated)
                .show_viewport(ui, |ui, viewport| {
                    let scroll_origin_y = ui.cursor().top();
                    Frame::new()
                        .inner_margin(Margin::symmetric(pad_x, pad_y))
                        .show(ui, |ui| {
                            ui.set_min_width(inner_avail_w);
                            ui.set_max_width(inner_avail_w);
                            if slide_offset > 0.1 {
                                ui.add_space(slide_offset);
                            }
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let row_item_spacing = ui.spacing().item_spacing.y;

                            if let Some(messages) = app
                                .accounts
                                .iter()
                                .find(|a| a.id == active_account_id)
                                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                                .map(|c| c.messages.as_slice())
                            {
                                let media_textures = &app.media_textures;
                                let media_auto_inflight = &app.media_auto_inflight;
                                let img_inflight = &app.img_inflight;
                                let link_previews = &app.link_previews;
                                let filtered_indices: Option<Vec<usize>> =
                                    if conv_search_active && conv_filter_only {
                                        Some(
                                            messages
                                                .iter()
                                                .enumerate()
                                                .filter(|(_, m)| {
                                                    crate::search::message_matches(
                                                        m,
                                                        &parsed_conv_search,
                                                        conv_search_filter,
                                                    )
                                                })
                                                .map(|(i, _)| i)
                                                .collect(),
                                        )
                                    } else {
                                        None
                                    };

                                let vis_len =
                                    filtered_indices.as_ref().map_or(messages.len(), Vec::len);
                                let has_history_anchor = messages
                                    .iter()
                                    .any(|m| m.wa_id.as_deref().is_some_and(|id| !id.is_empty()));
                                if !conv_search_active
                                    && has_history_anchor
                                    && chat_meta.wa_jid.is_some()
                                    && is_live_connected
                                {
                                    ui.vertical_centered(|ui| {
                                        if hist_inflight {
                                            ui.label(
                                                RichText::new("Loading older messages from phone…")
                                                    .size(11.0)
                                                    .color(palette.accent),
                                            );
                                        } else if !hist_exhausted {
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Load older messages")
                                                                .size(11.0)
                                                                .color(palette.accent),
                                                        )
                                                        .fill(palette.surface)
                                                        .stroke(Stroke::new(1.0, palette.outline))
                                                        .corner_radius(CornerRadius::same(8)),
                                                    )
                                                    .clicked()
                                                {
                                                    action_fetch_history = Some((false, true));
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Load all history")
                                                                .size(11.0)
                                                                .color(palette.secondary),
                                                        )
                                                        .fill(palette.surface)
                                                        .stroke(Stroke::new(1.0, palette.outline))
                                                        .corner_radius(CornerRadius::same(8)),
                                                    )
                                                    .clicked()
                                                {
                                                    action_fetch_history = Some((true, true));
                                                }
                                            });
                                        } else {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new("Beginning of synced history")
                                                        .size(10.5)
                                                        .color(palette.dim),
                                                );
                                                if ui
                                                    .small_button(
                                                        RichText::new("Check phone again")
                                                            .size(10.5)
                                                            .color(palette.accent),
                                                    )
                                                    .clicked()
                                                {
                                                    action_fetch_history = Some((true, true));
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(6.0);
                                    if viewport.min.y <= 40.0
                                        && vis_len >= 5
                                        && !force_scroll_bottom
                                        && !hist_inflight
                                        && !hist_exhausted
                                        && action_fetch_history.is_none()
                                    {
                                        action_fetch_history = Some((false, false));
                                    }
                                }
                                let mut pending_skip_h = 0.0_f32;

                                for pos in 0..vis_len {
                                    let idx = filtered_indices.as_ref().map_or(pos, |v| v[pos]);
                                    let msg = &messages[idx];
                                    let est_h = *heights_map.entry(msg.id).or_insert_with(|| {
                                        estimate_message_row_height(
                                            msg,
                                            max_bubble_w,
                                            msg_font_size,
                                        )
                                    });
                                    let row_rel_y =
                                        (ui.cursor().top() + pending_skip_h) - scroll_origin_y;
                                    if scroll_target_id != Some(msg.id)
                                        && (row_rel_y + est_h < viewport.min.y - 360.0
                                            || row_rel_y > viewport.max.y + 360.0)
                                    {
                                        pending_skip_h += est_h + row_item_spacing;
                                        continue;
                                    }
                                    if pending_skip_h > 0.0 {
                                        ui.allocate_space(vec2(
                                            1.0,
                                            (pending_skip_h - row_item_spacing).max(0.0),
                                        ));
                                        pending_skip_h = 0.0;
                                    }

                                    let prev_msg = (pos > 0).then(|| {
                                        let pi = filtered_indices
                                            .as_ref()
                                            .map_or(pos - 1, |v| v[pos - 1]);
                                        &messages[pi]
                                    });
                                    let next_msg = (pos + 1 < vis_len).then(|| {
                                        let ni = filtered_indices
                                            .as_ref()
                                            .map_or(pos + 1, |v| v[pos + 1]);
                                        &messages[ni]
                                    });
                                    let same_as_prev_sender = prev_msg.is_some_and(|prev| {
                                        msg.date_header.is_none()
                                            && message_sender_burst_key(
                                                prev,
                                                is_group,
                                                &sender_display_map,
                                            ) == message_sender_burst_key(
                                                msg,
                                                is_group,
                                                &sender_display_map,
                                            )
                                    });
                                    let same_as_next_sender = next_msg.is_some_and(|next| {
                                        next.date_header.is_none()
                                            && message_sender_burst_key(
                                                msg,
                                                is_group,
                                                &sender_display_map,
                                            ) == message_sender_burst_key(
                                                next,
                                                is_group,
                                                &sender_display_map,
                                            )
                                    });

                                    let row_start_y = ui.cursor().top();
                                    // Compact Centered Date Divider Pill
                                    if let Some(date_label) = &msg.date_header {
                                        ui.add_space(6.0);
                                        let row_w = ui.available_width();
                                        let (row_r, _) = ui
                                            .allocate_exact_size(vec2(row_w, 24.0), Sense::hover());
                                        let galley = ui.painter().layout_no_wrap(
                                            date_label.clone(),
                                            FontId::proportional(11.0),
                                            palette.secondary,
                                        );
                                        let pill_r = egui::Rect::from_center_size(
                                            row_r.center(),
                                            vec2(galley.size().x + 22.0, 22.0),
                                        );
                                        ui.painter().rect_filled(
                                            pill_r,
                                            CornerRadius::same(11),
                                            palette.surface,
                                        );
                                        ui.painter().rect_stroke(
                                            pill_r,
                                            CornerRadius::same(11),
                                            Stroke::new(1.0, palette.outline),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().galley(
                                            pos2(
                                                pill_r.center().x - galley.size().x * 0.5,
                                                pill_r.center().y - galley.size().y * 0.5,
                                            ),
                                            galley,
                                            palette.secondary,
                                        );
                                        ui.add_space(6.0);
                                    } else if !same_as_prev_sender && pos > 0 {
                                        ui.add_space(5.0);
                                    }

                                    if let Some((_, unread_mid, unread_cnt)) = unread_divider {
                                        if unread_mid == msg.id {
                                            ui.add_space(4.0);
                                            let row_w = ui.available_width();
                                            let (ur, _) = ui.allocate_exact_size(
                                                vec2(row_w, 24.0),
                                                Sense::hover(),
                                            );
                                            let label = if unread_cnt == 1 {
                                                "1 unread message".to_owned()
                                            } else {
                                                format!("{unread_cnt} unread messages")
                                            };
                                            let g = ui.painter().layout_no_wrap(
                                                label,
                                                FontId::proportional(11.0),
                                                palette.accent,
                                            );
                                            let pill = egui::Rect::from_center_size(
                                                ur.center(),
                                                vec2(g.size().x + 22.0, 20.0),
                                            );
                                            let line_y = ur.center().y;
                                            let line_col = Color32::from_rgba_unmultiplied(
                                                palette.accent.r(),
                                                palette.accent.g(),
                                                palette.accent.b(),
                                                90,
                                            );
                                            if pill.left() - ur.left() > 14.0 {
                                                ui.painter().line_segment(
                                                    [
                                                        pos2(ur.left() + 8.0, line_y),
                                                        pos2(pill.left() - 6.0, line_y),
                                                    ],
                                                    Stroke::new(1.0, line_col),
                                                );
                                            }
                                            if ur.right() - pill.right() > 14.0 {
                                                ui.painter().line_segment(
                                                    [
                                                        pos2(pill.right() + 6.0, line_y),
                                                        pos2(ur.right() - 8.0, line_y),
                                                    ],
                                                    Stroke::new(1.0, line_col),
                                                );
                                            }
                                            ui.painter().rect_filled(
                                                pill,
                                                CornerRadius::same(10),
                                                palette.accent_dim,
                                            );
                                            ui.painter().galley(
                                                pos2(
                                                    pill.center().x - g.size().x * 0.5,
                                                    pill.center().y - g.size().y * 0.5,
                                                ),
                                                g,
                                                palette.accent,
                                            );
                                            ui.add_space(4.0);
                                        }
                                    }

                                    let mut queued_decode_now = false;
                                    let mut path_decode_failed = false;
                                    let media_tex = (msg.voice_note.is_none()
                                        && msg.attachment.is_none())
                                    .then_some(msg.media_path.as_deref())
                                    .flatten()
                                    .and_then(|p| match media_textures.get(p) {
                                        Some(Some(tex)) => Some(tex),
                                        Some(None) => {
                                            path_decode_failed = true;
                                            None
                                        }
                                        None => {
                                            queued_decode_now = true;
                                            missing_media_paths.push(p.to_owned());
                                            None
                                        }
                                    });
                                    let path_is_thumb = msg
                                        .media_path
                                        .as_deref()
                                        .is_some_and(|p| p.contains("_thumb_"));
                                    if msg.voice_note.is_none() && msg.attachment.is_none() {
                                        if let (Some(wid), Some(spec)) =
                                            (msg.wa_id.as_deref(), msg.media_spec.as_ref())
                                        {
                                            if !wid.is_empty()
                                                && matches!(
                                                    spec.kind,
                                                    crate::model::MediaKind::Image
                                                        | crate::model::MediaKind::Sticker
                                                )
                                                && (msg.media_path.is_none()
                                                    || path_decode_failed
                                                    || path_is_thumb)
                                            {
                                                missing_remote_media.push((
                                                    wid.to_owned(),
                                                    spec.clone(),
                                                    msg.outgoing,
                                                    msg.sender_jid.clone(),
                                                ));
                                            }
                                        }
                                    }
                                    let media_is_loading = queued_decode_now
                                        || msg.media_path.as_deref().is_some_and(|p| {
                                            img_inflight.contains(&(false, p.to_owned()))
                                        })
                                        || msg.wa_id.as_deref().is_some_and(|w| {
                                            media_auto_inflight
                                                .contains(&(active_account_id, w.to_owned()))
                                        });
                                    let link_preview = if msg.body.contains("http://")
                                        || msg.body.contains("https://")
                                    {
                                        extract_urls_from_text(&msg.body)
                                            .into_iter()
                                            .next()
                                            .and_then(|url| match link_previews.get(&url) {
                                                Some(Some(lp)) => Some(lp),
                                                Some(None) => None,
                                                None => {
                                                    missing_preview_urls.push(url);
                                                    None
                                                }
                                            })
                                    } else {
                                        None
                                    };

                                    render_message_row(
                                        ui,
                                        palette,
                                        msg,
                                        media_tex,
                                        media_is_loading,
                                        sender_display_map.get(&msg.id),
                                        is_group,
                                        group_others_count,
                                        same_as_prev_sender,
                                        same_as_next_sender,
                                        max_bubble_w,
                                        msg_font_size,
                                        bubble_style,
                                        playing_id,
                                        voice_progress,
                                        voice_speed,
                                        &mut action_download,
                                        &mut action_load_inline_media,
                                        &mut action_open_lightbox,
                                        &mut action_reply,
                                        &mut action_react,
                                        &mut action_star,
                                        &mut action_delete,
                                        &mut action_edit,
                                        &mut action_copy,
                                        &mut action_toggle_voice,
                                        &mut action_seek_voice,
                                        &mut action_cycle_speed,
                                        &mut action_msg_info,
                                        &mut action_forward,
                                        &mut action_open_url,
                                        &mut action_message_phone,
                                        &mut action_remind,
                                        &mut action_toggle_select,
                                        &mut action_pin_msg,
                                        &mut action_vote_poll,
                                        &mut action_translate,
                                        &mut action_transcribe,
                                        &mut action_open_emoji_react,
                                        &mut action_open_mobile_sheet,
                                        is_mobile,
                                        allow_bubble_swipe,
                                        pinned_msg_id == Some(msg.id),
                                        link_preview,
                                        multi_select,
                                        selected_ids.contains(&msg.id),
                                        privacy_blur,
                                        double_click_to_reply,
                                    );
                                    let row_end_y = ui.cursor().top();
                                    let actual_h =
                                        (row_end_y - row_start_y - row_item_spacing).max(16.0);
                                    heights_map.insert(msg.id, actual_h);
                                    if scroll_target_id == Some(msg.id) {
                                        let target_r = egui::Rect::from_min_max(
                                            pos2(ui.min_rect().left(), row_start_y),
                                            pos2(
                                                ui.max_rect().right(),
                                                row_end_y.max(row_start_y + 24.0),
                                            ),
                                        );
                                        ui.scroll_to_rect(target_r, Some(egui::Align::Center));
                                        scrolled_to_target = true;
                                    }
                                    if conv_search_active
                                        && !conv_filter_only
                                        && active_highlight.is_none_or(|(hid, _)| hid != msg.id)
                                        && crate::search::message_matches(
                                            msg,
                                            &parsed_conv_search,
                                            conv_search_filter,
                                        )
                                    {
                                        let m_r = egui::Rect::from_min_max(
                                            pos2(ui.min_rect().left() - 4.0, row_start_y - 1.0),
                                            pos2(ui.max_rect().right() + 4.0, row_end_y + 1.0),
                                        );
                                        let c = palette.accent;
                                        ui.painter().rect_filled(
                                            m_r,
                                            CornerRadius::same(8),
                                            Color32::from_rgba_unmultiplied(
                                                c.r(),
                                                c.g(),
                                                c.b(),
                                                20,
                                            ),
                                        );
                                    }
                                    if let Some((hl_id, alpha)) = active_highlight {
                                        if hl_id == msg.id {
                                            let hl_r = egui::Rect::from_min_max(
                                                pos2(ui.min_rect().left() - 6.0, row_start_y - 2.0),
                                                pos2(ui.max_rect().right() + 6.0, row_end_y + 2.0),
                                            );
                                            let c = palette.accent;
                                            ui.painter().rect_filled(
                                                hl_r,
                                                CornerRadius::same(10),
                                                Color32::from_rgba_unmultiplied(
                                                    c.r(),
                                                    c.g(),
                                                    c.b(),
                                                    (alpha * 56.0) as u8,
                                                ),
                                            );
                                        }
                                    }
                                }
                                if pending_skip_h > 0.0 {
                                    ui.allocate_space(vec2(
                                        1.0,
                                        (pending_skip_h - row_item_spacing).max(0.0),
                                    ));
                                }
                            }
                            if force_scroll_bottom {
                                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                            }
                        });
                });
            app.conv_row_heights = heights_map;

            if force_scroll_bottom {
                app.force_scroll_to_bottom_chat = None;
            }
            let dist_from_bottom = (scroll_out.content_size.y
                - scroll_out.inner_rect.height()
                - scroll_out.state.clamped_offset().y)
                .max(0.0);
            if dist_from_bottom > 160.0 && !overlay_blocking {
                let fab_size = if is_mobile { 44.0 } else { 38.0 };
                let fab_pos = pos2(
                    (canvas_rect.right() - fab_size - 14.0).max(canvas_rect.left() + 8.0),
                    (canvas_rect.bottom() - fab_size - 14.0).max(canvas_rect.top() + 8.0),
                );
                egui::Area::new(ui.scope_id().with(("scroll-bottom-fab", chat_id)))
                    .order(egui::Order::Middle)
                    .fixed_pos(fab_pos)
                    .show(ui.ctx(), |ui| {
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(fab_size, fab_size), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        ui.painter().circle_filled(
                            r.center(),
                            fab_size * 0.5,
                            if resp.hovered() {
                                palette.surface_hover
                            } else {
                                palette.panel
                            },
                        );
                        ui.painter().circle_stroke(
                            r.center(),
                            fab_size * 0.5,
                            Stroke::new(1.0, palette.outline_strong),
                        );
                        let c = r.center();
                        let stroke = Stroke::new(
                            1.8,
                            if resp.hovered() {
                                palette.accent
                            } else {
                                palette.text
                            },
                        );
                        ui.painter()
                            .line_segment([pos2(c.x, c.y - 6.0), pos2(c.x, c.y + 5.5)], stroke);
                        ui.painter().line_segment(
                            [pos2(c.x - 5.0, c.y + 1.0), pos2(c.x, c.y + 6.0)],
                            stroke,
                        );
                        ui.painter().line_segment(
                            [pos2(c.x + 5.0, c.y + 1.0), pos2(c.x, c.y + 6.0)],
                            stroke,
                        );
                        if resp.on_hover_text("Jump to latest messages").clicked() {
                            app.force_scroll_to_bottom_chat = Some(chat_id);
                        }
                    });
            }

            if let Some((auto_continue, force)) = action_fetch_history {
                let _ = app.request_chat_older_history(
                    active_account_id,
                    chat_id,
                    auto_continue,
                    force,
                );
            }
            for path in missing_media_paths {
                let _ = app.media_texture(ui.ctx(), &path);
            }
            if !missing_remote_media.is_empty() {
                let chat_jid = chat_meta.wa_jid.clone().unwrap_or_default();
                let mut queued_any_media = false;
                for (wid, spec, outgoing, sender_jid) in missing_remote_media.into_iter().rev() {
                    if app.maybe_auto_download_media(
                        active_account_id,
                        chat_jid.clone(),
                        wid,
                        spec,
                        outgoing,
                        sender_jid,
                    ) {
                        queued_any_media = true;
                    }
                }
                if queued_any_media {
                    ui.ctx().request_repaint();
                }
            }
            if let Some((wid, spec, outgoing, sender_jid)) = action_load_inline_media {
                let chat_jid = chat_meta.wa_jid.clone().unwrap_or_default();
                app.request_media_download(
                    active_account_id,
                    chat_jid,
                    wid,
                    spec,
                    false,
                    false,
                    outgoing,
                    sender_jid,
                );
                ui.ctx().request_repaint();
            }
            for url in missing_preview_urls {
                let _ = app.request_link_preview(ui.ctx(), &url);
            }

            if scrolled_to_target {
                app.scroll_to_msg_id = None;
            }
            if let Some(url) = action_open_url {
                if let Some(phone) = url.strip_prefix("phone:") {
                    app.phone_dialog.country_code = String::new();
                    app.phone_dialog.phone_number = phone.to_owned();
                    app.phone_dialog.initial_message.clear();
                    app.phone_dialog.open = true;
                } else if let Some(email) = url.strip_prefix("mailto:") {
                    crate::android_bridge::copy_to_clipboard(email);
                    ui.ctx().copy_text(email.to_owned());
                    let _ = app.teams.open_in_system_browser(&url);
                    app.push_toast(
                        "Email Address",
                        format!("Copied {email} and opened mail app"),
                        "Chat",
                    );
                } else if let Err(err) = app.teams.open_in_system_browser(&url) {
                    app.push_toast("Could Not Open Link", err, "Browser");
                }
            }
            if let Some(phone) = action_message_phone {
                app.phone_dialog.country_code = String::new();
                app.phone_dialog.phone_number = phone;
                app.phone_dialog.initial_message.clear();
                app.phone_dialog.open = true;
            }

            if let Some((wa_id_opt, spec_opt, cached_path, fname, bytes, outgoing, sender_jid)) =
                action_download
            {
                if let Some(p) = cached_path
                    .as_deref()
                    .filter(|p| std::path::Path::new(p).is_file())
                {
                    crate::desktop_services::open_local_file(std::path::Path::new(p));
                } else if let (Some(wid), Some(spec)) = (wa_id_opt, spec_opt) {
                    app.push_toast(
                        "Downloading File",
                        format!("Fetching {fname} from WhatsApp…"),
                        "Downloads",
                    );
                    let chat_jid = chat_meta.wa_jid.clone().unwrap_or_default();
                    app.request_media_download(
                        app.active_account_id,
                        chat_jid,
                        wid,
                        spec,
                        true,
                        false,
                        outgoing,
                        sender_jid,
                    );
                } else {
                    app.record_download(&fname, bytes);
                }
            }
            if let Some(mid) = action_open_mobile_sheet {
                app.mobile_msg_sheet = Some((chat_id, mid));
            }
            if is_mobile {
                if let Some((scid, smid)) = app.mobile_msg_sheet {
                    if scid == chat_id {
                        let msg_snap = app
                            .active_account()
                            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                            .and_then(|c| {
                                let pinned = c.pinned_message_id == Some(smid);
                                c.messages.iter().find(|m| m.id == smid).map(|m| {
                                    (
                                        build_quoted_reply(m),
                                        m.outgoing,
                                        m.body.clone(),
                                        !m.body.trim().is_empty(),
                                        m.media_path.is_some(),
                                        m.translated_body.is_none(),
                                        m.starred,
                                        pinned,
                                    )
                                })
                            });
                        if let Some((
                            quoted,
                            is_out,
                            body_txt,
                            has_body,
                            has_media,
                            can_translate,
                            is_starred,
                            is_pinned_msg,
                        )) = msg_snap
                        {
                            let is_deleted = body_txt == "You deleted this message"
                                || body_txt == "This message was deleted";
                            let screen = ui.ctx().content_rect();
                            let scrim_resp =
                                egui::Area::new(egui::Id::unique("mobile-msg-sheet-scrim"))
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(screen.min)
                                    .show(ui.ctx(), |ui| {
                                        let (r, resp) =
                                            ui.allocate_exact_size(screen.size(), Sense::click());
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::ZERO,
                                            Color32::from_rgba_unmultiplied(0, 0, 0, 145),
                                        );
                                        resp
                                    })
                                    .inner;
                            if scrim_resp.clicked() {
                                app.mobile_msg_sheet = None;
                            }

                            let (_, safe_bottom) =
                                crate::android_bridge::safe_insets_dp(ui.ctx().pixels_per_point());
                            let sheet_w = (screen.width() - 16.0).min(460.0).max(200.0);
                            let mut close_sheet = false;
                            egui::Area::new(egui::Id::unique("mobile-msg-sheet-card"))
                                .order(egui::Order::Foreground)
                                .anchor(
                                    egui::Align2::CENTER_BOTTOM,
                                    vec2(0.0, -(safe_bottom + 8.0)),
                                )
                                .show(ui.ctx(), |ui| {
                                    Frame::new()
                                        .fill(palette.overlay)
                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                        .corner_radius(CornerRadius::same(22))
                                        .inner_margin(Margin::symmetric(14, 12))
                                        .show(ui, |ui| {
                                            ui.set_width((sheet_w - 30.0).max(160.0));
                                            ui.vertical_centered(|ui| {
                                                let (hr, _) = ui.allocate_exact_size(
                                                    vec2(38.0, 6.0),
                                                    Sense::hover(),
                                                );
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

                                            // Quick Emoji Reaction Strip
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                for (emoji, label) in [
                                                    ("👍", "Thumbs up"),
                                                    ("❤️", "Love"),
                                                    ("😂", "Haha"),
                                                    ("😮", "Wow"),
                                                    ("😢", "Sad"),
                                                    ("🙏", "Thanks"),
                                                    ("🔥", "Fire"),
                                                ] {
                                                    if crate::emoji::emoji_button(
                                                        ui,
                                                        emoji,
                                                        38.0,
                                                        palette.surface,
                                                        palette.surface_hover,
                                                        Color32::TRANSPARENT,
                                                        label,
                                                    )
                                                    .clicked()
                                                    {
                                                        action_react =
                                                            Some((smid, emoji.to_owned()));
                                                        close_sheet = true;
                                                    }
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("+")
                                                                .size(18.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        )
                                                        .min_size(vec2(38.0, 38.0))
                                                        .fill(palette.surface)
                                                        .corner_radius(CornerRadius::same(10)),
                                                    )
                                                    .clicked()
                                                {
                                                    action_open_emoji_react = Some(smid);
                                                    close_sheet = true;
                                                }
                                            });

                                            ui.add_space(8.0);
                                            ui.separator();
                                            ui.add_space(8.0);

                                            let col_w =
                                                ((ui.available_width() - 8.0) * 0.5).max(110.0);
                                            let mut items: Vec<(u8, &str, Color32)> =
                                                vec![(0, "Reply", palette.text)];
                                            if (has_body || has_media) && !is_deleted {
                                                items.push((1, "Forward", palette.text));
                                            }
                                            if has_body {
                                                items.push((2, "Copy Text", palette.text));
                                            }
                                            if has_body && can_translate {
                                                items.push((3, "Translate", palette.text));
                                            }
                                            if is_out && has_body && !is_deleted {
                                                items.push((4, "Edit Message", palette.text));
                                            }
                                            items.push((
                                                5,
                                                if is_starred { "Unstar" } else { "Star" },
                                                palette.text,
                                            ));
                                            items.push((
                                                6,
                                                if is_pinned_msg { "Unpin" } else { "Pin to Top" },
                                                palette.text,
                                            ));
                                            items.push((7, "Select", palette.text));
                                            if is_out {
                                                items.push((8, "Message Info", palette.text));
                                            }
                                            items.push((9, "Delete for Me", palette.warning));
                                            if is_out && !is_deleted {
                                                items.push((10, "Delete Everyone", palette.danger));
                                            }

                                            egui::Grid::new("mobile-msg-actions-grid")
                                                .num_columns(2)
                                                .spacing(vec2(8.0, 8.0))
                                                .show(ui, |ui| {
                                                    for (idx, (aid, lbl, col)) in
                                                        items.into_iter().enumerate()
                                                    {
                                                        if ui
                                                            .add_sized(
                                                                vec2(col_w, 42.0),
                                                                egui::Button::new(
                                                                    RichText::new(lbl)
                                                                        .size(14.0)
                                                                        .color(col),
                                                                )
                                                                .fill(palette.surface)
                                                                .corner_radius(CornerRadius::same(
                                                                    12,
                                                                )),
                                                            )
                                                            .clicked()
                                                        {
                                                            match aid {
                                                                0 => {
                                                                    action_reply =
                                                                        Some(quoted.clone())
                                                                }
                                                                1 => action_forward = Some(smid),
                                                                2 => {
                                                                    action_copy =
                                                                        Some(body_txt.clone())
                                                                }
                                                                3 => {
                                                                    action_translate = Some((
                                                                        smid,
                                                                        body_txt.clone(),
                                                                    ))
                                                                }
                                                                4 => {
                                                                    action_edit = Some((
                                                                        smid,
                                                                        body_txt.clone(),
                                                                    ))
                                                                }
                                                                5 => action_star = Some(smid),
                                                                6 => action_pin_msg = Some(smid),
                                                                7 => {
                                                                    action_toggle_select =
                                                                        Some(smid)
                                                                }
                                                                8 => action_msg_info = Some(smid),
                                                                9 => {
                                                                    action_delete =
                                                                        Some((smid, false))
                                                                }
                                                                10 => {
                                                                    action_delete =
                                                                        Some((smid, true))
                                                                }
                                                                _ => {}
                                                            }
                                                            close_sheet = true;
                                                        }
                                                        if (idx + 1) % 2 == 0 {
                                                            ui.end_row();
                                                        }
                                                    }
                                                });

                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                ui.label(
                                                    RichText::new("Remind:")
                                                        .size(12.5)
                                                        .color(palette.secondary),
                                                );
                                                let now_utc = chrono::Utc::now().timestamp();
                                                for (lbl, ts) in [
                                                    ("15m", now_utc + 15 * 60),
                                                    ("1h", now_utc + 3600),
                                                    ("3h", now_utc + 3 * 3600),
                                                    ("9 AM", tomorrow_at_9am_secs()),
                                                ] {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(lbl)
                                                                    .size(12.5)
                                                                    .color(palette.accent),
                                                            )
                                                            .min_size(vec2(54.0, 34.0))
                                                            .fill(palette.surface)
                                                            .corner_radius(CornerRadius::same(10)),
                                                        )
                                                        .clicked()
                                                    {
                                                        action_remind = Some((smid, ts));
                                                        close_sheet = true;
                                                    }
                                                }
                                            });
                                        });
                                });
                            if close_sheet {
                                app.mobile_msg_sheet = None;
                            }
                        } else {
                            app.mobile_msg_sheet = None;
                        }
                    }
                }
            }
            if let Some(mid) = action_open_lightbox {
                app.open_media_lightbox(chat_id, mid);
            }
            if let Some(rep) = action_reply {
                app.replying_to = Some(rep);
                app.native_composer_focus_gen = app.native_composer_focus_gen.wrapping_add(1);
            }
            if let Some((mid, emoji)) = action_react {
                app.record_recent_emoji(&emoji);
                app.react_to_message(chat_id, mid, &emoji);
            }
            if let Some(mid) = action_open_emoji_react {
                app.emoji_react_target_msg = Some(mid);
                app.emoji_picker_open = true;
                app.emoji_picker_tab = 0;
            }
            if let Some(mid) = action_star {
                if let Some(m) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                    .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
                {
                    m.starred = !m.starred;
                    app.dirty = true;
                }
            }
            if let Some((mid, for_everyone)) = action_delete {
                app.delete_message(chat_id, mid, for_everyone);
            }
            if let Some((mid, body)) = action_edit {
                app.editing_message_id = Some(mid);
                app.replying_to = None;
                app.native_composer_focus_gen = app.native_composer_focus_gen.wrapping_add(1);
                let synced = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                    .map(|c| {
                        c.draft = body;
                        (c.draft.clone(), c.draft.encode_utf16().count())
                    });
                if let Some((draft_txt, cur)) = synced {
                    crate::android_bridge::sync_ime_text(&draft_txt, cur);
                }
            }
            if let Some(text) = action_copy {
                crate::android_bridge::copy_to_clipboard(&text);
                ui.ctx().copy_text(text);
                app.push_toast("Copied", "Message text copied to clipboard.", "Chat");
            }
            if let Some(vid) = action_toggle_voice {
                app.play_or_toggle_voice_note(vid);
            }
            if let Some((vid, frac)) = action_seek_voice {
                app.seek_voice_note(vid, frac);
            }
            if action_cycle_speed {
                app.cycle_voice_speed();
            }
            if let Some(mid) = action_msg_info {
                app.message_info_target = Some((chat_id, mid));
            }
            if let Some(mid) = action_forward {
                app.multi_forward_msgs.clear();
                app.forward_target = Some((chat_id, mid));
                app.forward_query.clear();
            }
            if let Some((mid, remind_at)) = action_remind {
                app.add_message_reminder(chat_id, mid, remind_at);
            }
            if let Some(mid) = action_toggle_select {
                app.multi_select_mode = true;
                if !app.selected_msg_ids.remove(&mid) {
                    app.selected_msg_ids.insert(mid);
                }
            }
            if let Some(mid) = action_pin_msg {
                if let Some(c) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                {
                    if c.pinned_message_id == Some(mid) {
                        c.pinned_message_id = None;
                    } else {
                        c.pinned_message_id = Some(mid);
                    }
                    app.dirty = true;
                }
            }
            if let Some((mid, opt)) = action_vote_poll {
                app.vote_on_poll(active_account_id, chat_id, mid, opt);
            }
            if let Some((mid, text)) = action_translate {
                app.request_message_translation(active_account_id, chat_id, mid, text);
            }
            if let Some((mid, path)) = action_transcribe {
                app.request_voice_transcription(active_account_id, chat_id, mid, path);
            }
        });
}

fn estimate_message_row_height(msg: &Message, max_bubble_w: f32, font_size: f32) -> f32 {
    let mut h = 38.0_f32;
    if msg.date_header.is_some() {
        h += 36.0;
    }
    if msg.reply_to.is_some() {
        h += 42.0;
    }
    if msg.media_path.is_some() || msg.media_spec.is_some() {
        h += 190.0;
    }
    if msg.voice_note.is_some() {
        h += 52.0;
    }
    if msg.attachment.is_some() {
        h += 60.0;
    }
    if let Some(p) = &msg.poll {
        h += 60.0 + (p.options.len() as f32 * 28.0);
    }
    if msg.location.is_some() || msg.contact_card.is_some() {
        h += 76.0;
    }
    if !msg.body.is_empty() {
        let chars_per_line = ((max_bubble_w - 28.0) / (font_size * 0.56)).max(14.0);
        let nl_lines = msg.body.bytes().filter(|&b| b == b'\n').count() as f32;
        let wrap_lines = (msg.body.len() as f32 / chars_per_line).max(1.0);
        h += (wrap_lines + nl_lines) * (font_size * 1.38);
    }
    if !msg.reactions.is_empty() {
        h += 24.0;
    }
    h
}

fn message_sender_burst_key<'a>(
    msg: &'a Message,
    is_group: bool,
    sender_display_map: &'a std::collections::HashMap<u64, (String, Color32)>,
) -> (bool, &'a str) {
    if msg.outgoing {
        return (true, "");
    }
    if !is_group {
        return (false, "");
    }
    let key = msg.sender_jid.as_deref().unwrap_or_else(|| {
        sender_display_map
            .get(&msg.id)
            .map(|(n, _)| n.as_str())
            .unwrap_or(msg.sender.as_str())
    });
    (false, key)
}

fn measure_message_text_layout(
    ui: &Ui,
    text: &str,
    font_size: f32,
    max_text_w: f32,
) -> (f32, f32, usize) {
    if text.is_empty() {
        return (0.0, 0.0, 0);
    }
    let measured = if crate::emoji::contains_emoji(text) {
        let mut s = String::with_capacity(text.len());
        for seg in crate::emoji::split_emoji_segments(text) {
            match seg {
                crate::emoji::Segment::Text(t) => s.push_str(t),
                crate::emoji::Segment::Emoji(_) => s.push(crate::emoji::EMOJI_PLACEHOLDER),
            }
        }
        s
    } else {
        text.to_owned()
    };
    let font = FontId::proportional(font_size + 0.35);
    let galley = ui
        .painter()
        .layout(measured, font, Color32::WHITE, max_text_w.max(40.0));
    let mut max_line_w = 0.0_f32;
    let mut last_line_w = 0.0_f32;
    for placed in &galley.rows {
        let w = placed.row.size.x;
        max_line_w = max_line_w.max(w);
        last_line_w = w;
    }
    let line_count = galley.rows.len().max(1);
    (max_line_w, last_line_w, line_count)
}

fn build_quoted_reply(msg: &Message) -> QuotedReply {
    let preview = if !msg.body.is_empty() {
        msg.body.chars().take(60).collect()
    } else if let Some(att) = &msg.attachment {
        format!("Document: {}", att.filename)
    } else if let Some(vn) = &msg.voice_note {
        format!(
            "Voice message ({}:{:02})",
            vn.duration_secs / 60,
            vn.duration_secs % 60
        )
    } else {
        "Message".to_owned()
    };
    QuotedReply {
        author: msg.sender.clone(),
        preview,
        accent_seed: 0,
        wa_id: msg.wa_id.clone(),
        participant: msg.sender_jid.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_message_row(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    media_tex: Option<&egui::TextureHandle>,
    media_is_loading: bool,
    resolved_sender: Option<&(String, Color32)>,
    is_group: bool,
    group_others_count: Option<usize>,
    same_as_prev_sender: bool,
    same_as_next_sender: bool,
    max_w: f32,
    msg_font_size: f32,
    bubble_style: BubbleStyle,
    playing_id: Option<u64>,
    voice_progress: f32,
    voice_speed: f32,
    action_download: &mut Option<DocDownloadAction>,
    action_load_inline_media: &mut Option<InlineMediaLoadAction>,
    action_open_lightbox: &mut Option<u64>,
    action_reply: &mut Option<QuotedReply>,
    action_react: &mut Option<(u64, String)>,
    action_star: &mut Option<u64>,
    action_delete: &mut Option<(u64, bool)>,
    action_edit: &mut Option<(u64, String)>,
    action_copy: &mut Option<String>,
    action_toggle_voice: &mut Option<u64>,
    action_seek_voice: &mut Option<(u64, f32)>,
    action_cycle_speed: &mut bool,
    action_msg_info: &mut Option<u64>,
    action_forward: &mut Option<u64>,
    action_open_url: &mut Option<String>,
    action_message_phone: &mut Option<String>,
    action_remind: &mut Option<(u64, i64)>,
    action_toggle_select: &mut Option<u64>,
    action_pin_msg: &mut Option<u64>,
    action_vote_poll: &mut Option<(u64, String)>,
    action_translate: &mut Option<(u64, String)>,
    action_transcribe: &mut Option<(u64, std::path::PathBuf)>,
    action_open_emoji_react: &mut Option<u64>,
    action_open_mobile_sheet: &mut Option<u64>,
    is_mobile: bool,
    allow_bubble_swipe: bool,
    is_pinned_msg: bool,
    link_preview: Option<&crate::desktop_services::LinkPreview>,
    multi_select: bool,
    is_selected: bool,
    privacy_blur: bool,
    double_click_to_reply: bool,
) {
    let outer_align = if msg.outgoing {
        egui::Align::Max
    } else {
        egui::Align::Min
    };

    let fill = if msg.outgoing {
        palette.bubble_out
    } else {
        palette.bubble_in
    };
    let border = if msg.outgoing {
        palette.bubble_out_border
    } else {
        palette.bubble_in_border
    };
    let radius = match bubble_style {
        BubbleStyle::Classic => {
            if msg.outgoing {
                CornerRadius {
                    nw: 11,
                    ne: if same_as_prev_sender { 5 } else { 3 },
                    sw: 11,
                    se: if same_as_next_sender { 5 } else { 11 },
                }
            } else {
                CornerRadius {
                    nw: if same_as_prev_sender { 5 } else { 3 },
                    ne: 11,
                    sw: if same_as_next_sender { 5 } else { 11 },
                    se: 11,
                }
            }
        }
        BubbleStyle::Modern => {
            if msg.outgoing {
                CornerRadius {
                    nw: 14,
                    ne: if same_as_prev_sender { 6 } else { 14 },
                    sw: 14,
                    se: if same_as_next_sender { 6 } else { 14 },
                }
            } else {
                CornerRadius {
                    nw: if same_as_prev_sender { 6 } else { 14 },
                    ne: 14,
                    sw: if same_as_next_sender { 6 } else { 14 },
                    se: 14,
                }
            }
        }
    };

    let has_rich_card = msg.location.is_some()
        || msg.contact_card.is_some()
        || msg.poll.is_some()
        || link_preview.is_some();
    let show_sender_header = is_group && !msg.outgoing && !same_as_prev_sender;

    let row_w = ui.available_width().max(1.0);
    let max_w = max_w.min((row_w - 4.0).max(120.0));
    ui.allocate_ui_with_layout(
        vec2(row_w, 0.0),
        egui::Layout::top_down(outer_align),
        |ui| {
            ui.set_max_width(row_w);
        let has_media_card = crate::app::is_gallery_media(msg) || media_tex.is_some();
        let needs_text_bubble = !has_media_card
            || !msg.body.trim().is_empty()
            || msg.reply_to.is_some()
            || msg.attachment.is_some()
            || msg.voice_note.is_some()
            || has_rich_card;
        let mut media_card_rect: Option<egui::Rect> = None;
        let mut media_click_resp: Option<egui::Response> = None;

        // Optional Inline Photo / Sticker / Video Preview Card (click to open scrollable gallery!)
        if has_media_card {
            let is_video = crate::app::is_message_video(msg);
            let cap_label = msg
                .media_caption
                .clone()
                .unwrap_or_else(|| if is_video { "Video" } else { "Photo" }.to_owned());
            let media_frame_resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    // Show group sender name above caption-less group media (just like WhatsApp)
                    if !needs_text_bubble && is_group && !msg.outgoing {
                        let (sname, scol) = match resolved_sender {
                            Some((n, c)) => (n.as_str(), *c),
                            None => (msg.sender.as_str(), palette.accent),
                        };
                        ui.allocate_ui_with_layout(
                            vec2((max_w - 16.0).max(100.0), 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add_space(4.0);
                                render_singleline_emoji_strong(
                                    ui,
                                    sname,
                                    11.5,
                                    scol,
                                    (max_w - 24.0).max(100.0),
                                );
                            },
                        );
                        ui.add_space(2.0);
                    }

                    let paint_media_time_pill = |painter: &egui::Painter, mr: egui::Rect| {
                        let ts_text = if msg.starred {
                            format!("* {}", msg.timestamp)
                        } else {
                            msg.timestamp.clone()
                        };
                        let ts_galley = painter.layout_no_wrap(
                            ts_text,
                            FontId::proportional(9.5),
                            palette.text,
                        );
                        let tick_w = if msg.outgoing { 16.0 } else { 0.0 };
                        let pill_w = ts_galley.size().x + tick_w + 12.0;
                        let pill_x = (mr.right() - pill_w - 4.0).max(mr.left() + 2.0);
                        let pill_r = egui::Rect::from_min_size(
                            pos2(pill_x, (mr.bottom() - 20.0).max(mr.top() + 2.0)),
                            vec2(pill_w.min((mr.width() - 4.0).max(20.0)), 16.0),
                        );
                        painter.rect_filled(
                            pill_r,
                            CornerRadius::same(7),
                            Color32::from_rgba_unmultiplied(0, 0, 0, 168),
                        );
                        painter.galley(
                            pos2(
                                pill_r.left() + 6.0,
                                pill_r.center().y - ts_galley.size().y * 0.5,
                            ),
                            ts_galley,
                            palette.text,
                        );
                        if msg.outgoing {
                            let (tick_icon, tick_col) = match msg.status {
                                DeliveryStatus::Played | DeliveryStatus::Read => {
                                    (Icon::CheckDouble, palette.read)
                                }
                                DeliveryStatus::Delivered => {
                                    (Icon::CheckDouble, palette.secondary)
                                }
                                DeliveryStatus::Sent => (Icon::CheckSingle, palette.secondary),
                                DeliveryStatus::Pending => (Icon::Clock, palette.dim),
                            };
                            paint_icon(
                                painter,
                                egui::Rect::from_center_size(
                                    pos2(pill_r.right() - 10.0, pill_r.center().y),
                                    vec2(12.0, 12.0),
                                ),
                                tick_icon,
                                tick_col,
                            );
                        }
                    };

                    let is_sticker = msg
                        .media_spec
                        .as_ref()
                        .is_some_and(|s| matches!(s.kind, crate::model::MediaKind::Sticker))
                        || msg
                            .media_caption
                            .as_deref()
                            .is_some_and(|c| c.eq_ignore_ascii_case("sticker"));
                    let max_media_w = if is_sticker {
                        (max_w - 14.0).min(176.0).max(80.0)
                    } else {
                        (max_w - 14.0).min(276.0).max(96.0)
                    };
                    let max_media_h = if is_sticker {
                        max_media_w
                    } else {
                        (max_media_w * 1.25).min(320.0).max(100.0)
                    };
                    if let Some(tex) = media_tex {
                        let tsize = tex.size_vec2();
                        let safe_w = tsize.x.max(1.0);
                        let safe_h = tsize.y.max(1.0);
                        let fit_scale = (max_media_w / safe_w).min(max_media_h / safe_h);
                        let scale = if is_sticker {
                            fit_scale.min(1.5)
                        } else if fit_scale > 1.0
                            && safe_w < max_media_w * 0.75
                            && safe_h < max_media_h * 0.75
                        {
                            fit_scale.min(2.5)
                        } else {
                            fit_scale.min(1.0)
                        };
                        let disp = vec2(safe_w * scale, safe_h * scale);
                        let (mr, resp) = ui.allocate_exact_size(disp, Sense::click());
                        ui.painter().image(
                            tex.id(),
                            mr,
                            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        if is_video {
                            let badge_r = 22.0;
                            ui.painter().circle_filled(
                                mr.center(),
                                badge_r,
                                Color32::from_rgba_unmultiplied(6, 11, 14, 190),
                            );
                            ui.painter().circle_stroke(
                                mr.center(),
                                badge_r,
                                Stroke::new(1.5, palette.accent),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    mr.center() + vec2(1.5, 0.0),
                                    vec2(20.0, 20.0),
                                ),
                                Icon::Play,
                                palette.text,
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_stroke(
                                mr,
                                CornerRadius::same(6),
                                Stroke::new(1.5, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if !needs_text_bubble {
                            paint_media_time_pill(ui.painter(), mr);
                        }
                        let tip = if is_video {
                            "Click to view video in gallery"
                        } else {
                            "Click to open & zoom photo"
                        };
                        let resp = resp.on_hover_text(tip);
                        if resp.clicked() && !multi_select {
                            *action_open_lightbox = Some(msg.id);
                        }
                        media_click_resp = Some(resp);
                    } else {
                        let (mr, resp) =
                            ui.allocate_exact_size(vec2(max_media_w.min(236.0), 96.0), Sense::click());
                        ui.painter().rect_filled(
                            mr,
                            CornerRadius::same(6),
                            Color32::from_rgb(0x1c, 0x2a, 0x33),
                        );
                        if is_video {
                            let icon_center = mr.center() - vec2(0.0, 14.0);
                            ui.painter().circle_filled(
                                icon_center,
                                16.0,
                                Color32::from_rgba_unmultiplied(0, 168, 132, 48),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    icon_center + vec2(1.0, 0.0),
                                    vec2(16.0, 16.0),
                                ),
                                Icon::Play,
                                palette.accent,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                &cap_label,
                                FontId::proportional(12.0),
                                palette.text,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 28.0),
                                egui::Align2::CENTER_CENTER,
                                "Click to open video in gallery",
                                FontId::proportional(10.0),
                                palette.accent,
                            );
                        } else {
                            ui.painter().text(
                                mr.center() - vec2(0.0, 8.0),
                                egui::Align2::CENTER_CENTER,
                                &cap_label,
                                FontId::proportional(12.5),
                                palette.text,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                if media_is_loading {
                                    if is_sticker {
                                        "Loading sticker…"
                                    } else {
                                        "Loading photo…"
                                    }
                                } else if msg.media_spec.is_some() {
                                    if is_mobile {
                                        "Tap to load photo"
                                    } else {
                                        "Click to load photo"
                                    }
                                } else {
                                    "Click to view in gallery"
                                },
                                FontId::proportional(10.5),
                                if media_is_loading {
                                    palette.secondary
                                } else {
                                    palette.accent
                                },
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_stroke(
                                mr,
                                CornerRadius::same(6),
                                Stroke::new(1.5, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if !needs_text_bubble {
                            paint_media_time_pill(ui.painter(), mr);
                        }
                        if resp.clicked() && !multi_select {
                            if !is_video {
                                if let (Some(wid), Some(spec)) = (&msg.wa_id, &msg.media_spec) {
                                    if !wid.is_empty() {
                                        *action_load_inline_media = Some((
                                            wid.clone(),
                                            spec.clone(),
                                            msg.outgoing,
                                            msg.sender_jid.clone(),
                                        ));
                                    } else {
                                        *action_open_lightbox = Some(msg.id);
                                    }
                                } else {
                                    *action_open_lightbox = Some(msg.id);
                                }
                            } else {
                                *action_open_lightbox = Some(msg.id);
                            }
                        }
                        media_click_resp = Some(resp);
                    }
                });
            media_card_rect = Some(media_frame_resp.response.rect);
            if needs_text_bubble {
                ui.add_space(3.0);
            }
        }

        // Compute tight content-hugging width so outgoing, incoming, DM & group bubbles never stretch past their content
        let emoji_only = crate::emoji::emoji_only_clusters(&msg.body);
        let is_plain_text_bubble = !has_rich_card
            && msg.reply_to.is_none()
            && msg.attachment.is_none()
            && msg.voice_note.is_none();
        let content_max_w = (max_w - 22.0).max(120.0);
        let meta_w = 40.0
            + if msg.edited { 40.0 } else { 0.0 }
            + if msg.outgoing { 24.0 } else { 0.0 }
            + if msg.starred { 16.0 } else { 0.0 };
        let (sender_header_w, sender_header_info) = if show_sender_header {
            let (sname, scol) = match resolved_sender {
                Some((n, c)) => (n.as_str(), *c),
                None => (msg.sender.as_str(), palette.accent),
            };
            let w = measure_message_text_layout(ui, sname, 11.5, content_max_w).0 + 4.0;
            (w, Some((sname, scol)))
        } else {
            (0.0, None)
        };
        let (body_max_w, _body_last_w, body_lines) = if let Some(clusters) = &emoji_only {
            (clusters.len() as f32 * 38.0, clusters.len() as f32 * 38.0, 1)
        } else {
            measure_message_text_layout(
                ui,
                &msg.body,
                msg_font_size,
                (content_max_w - 4.0).max(80.0),
            )
        };
        let can_inline_meta = is_plain_text_bubble
            && !msg.body.trim().is_empty()
            && body_lines == 1
            && body_max_w + meta_w + 14.0 <= content_max_w;
        let reply_inline_meta = msg.reply_to.is_some()
            && link_preview.is_none()
            && !msg.body.contains('\n')
            && body_lines == 1
            && body_max_w + meta_w + 18.0 <= content_max_w;
        let snug_w = if can_inline_meta {
            (body_max_w + meta_w + 14.0)
                .max(sender_header_w)
                .clamp(64.0_f32.min(content_max_w), content_max_w)
        } else if is_plain_text_bubble && !msg.body.trim().is_empty() {
            (body_max_w + 10.0)
                .max(sender_header_w)
                .max(meta_w + 16.0)
                .clamp(72.0_f32.min(content_max_w), content_max_w)
        } else if let Some(reply) = &msg.reply_to
            && msg.attachment.is_none()
            && msg.voice_note.is_none()
            && !has_rich_card
        {
            let reply_text_cap = (content_max_w - 36.0).max(80.0);
            let reply_author_w = ui
                .painter()
                .layout_no_wrap(
                    reply.author.clone(),
                    FontId::proportional(11.5),
                    Color32::WHITE,
                )
                .size()
                .x
                .min(reply_text_cap);
            let (reply_prev_w, _, _) =
                measure_message_text_layout(ui, &reply.preview, 11.5, reply_text_cap);
            let reply_box_w = reply_author_w.max(reply_prev_w.min(reply_text_cap)) + 34.0;
            let body_needed_w = if reply_inline_meta {
                body_max_w + meta_w + 18.0
            } else {
                body_max_w + 10.0
            };
            body_needed_w
                .max(reply_box_w)
                .max(sender_header_w)
                .max(meta_w + 18.0)
                .clamp(140.0_f32.min(content_max_w), content_max_w)
        } else {
            content_max_w
        };

        let inline_row_h = if emoji_only.is_some() {
            34.0
        } else {
            (msg_font_size * 1.25).ceil().max(16.0)
        };
        let meta_top_pad = (inline_row_h - 14.0).max(0.0);

        let mut link_hits: Vec<(egui::Rect, String)> = Vec::new();
        let mut contact_hits: Vec<(egui::Rect, String, bool)> = Vec::new();
        let text_bubble_rect = if needs_text_bubble {
            let frame_resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(radius)
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.set_max_width(snug_w);
                    if can_inline_meta && !show_sender_header {
                        ui.allocate_ui_with_layout(
                            vec2(snug_w, inline_row_h),
                            egui::Layout::left_to_right(egui::Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                render_formatted_body(
                                    ui,
                                    palette,
                                    &msg.body,
                                    msg_font_size,
                                    &mut link_hits,
                                );
                                render_inline_meta_aligned(
                                    ui,
                                    palette,
                                    msg,
                                    is_group,
                                    group_others_count,
                                    action_msg_info,
                                    meta_top_pad,
                                );
                            },
                        );
                    } else if can_inline_meta {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 1.5;
                            if let Some((sname, scol)) = sender_header_info {
                                render_singleline_emoji_strong(
                                    ui,
                                    sname,
                                    11.5,
                                    scol,
                                    (snug_w - 8.0).max(80.0),
                                );
                            }
                            ui.allocate_ui_with_layout(
                                vec2(snug_w, inline_row_h),
                                egui::Layout::left_to_right(egui::Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    render_formatted_body(
                                        ui,
                                        palette,
                                        &msg.body,
                                        msg_font_size,
                                        &mut link_hits,
                                    );
                                    let extra_gap = (snug_w - body_max_w - meta_w - 14.0).max(0.0);
                                    if extra_gap > 8.0 {
                                        ui.add_space(extra_gap - 8.0);
                                    }
                                    render_inline_meta_aligned(
                                        ui,
                                        palette,
                                        msg,
                                        is_group,
                                        group_others_count,
                                        action_msg_info,
                                        meta_top_pad,
                                    );
                                },
                            );
                        });
                    } else {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;

                        if let Some((sname, scol)) = sender_header_info {
                            render_singleline_emoji_strong(
                                ui,
                                sname,
                                11.5,
                                scol,
                                (snug_w - 8.0).max(80.0),
                            );
                        }

                        // Quoted Reply Block (picture-2.png right-top magenta bar)
                        if let Some(reply) = &msg.reply_to {
                            let inner_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 54);
                            Frame::new()
                                .fill(inner_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    let reply_inner_w = (snug_w - 16.0)
                                        .clamp(80.0, (content_max_w - 16.0).max(80.0));
                                    let reply_text_w = (reply_inner_w - 14.0).max(60.0);
                                    ui.set_width(reply_inner_w);
                                    ui.horizontal(|ui| {
                                        let (bar, _) =
                                            ui.allocate_exact_size(vec2(3.0, 28.0), Sense::hover());
                                        ui.painter().rect_filled(
                                            bar,
                                            CornerRadius::same(2),
                                            Color32::from_rgb(0xd4, 0x62, 0x9b),
                                        );
                                        ui.vertical(|ui| {
                                            ui.set_max_width(reply_text_w);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            render_singleline_emoji_strong(
                                                ui,
                                                &reply.author,
                                                11.5,
                                                Color32::from_rgb(0xe0, 0x7b, 0xae),
                                                reply_text_w,
                                            );
                                            render_singleline_emoji_label(
                                                ui,
                                                &reply.preview,
                                                11.5,
                                                palette.secondary,
                                                reply_text_w,
                                            );
                                        });
                                    });
                                });
                        }

                        // Document Attachment Card
                        if let Some(att) = &msg.attachment {
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 52);
                            let doc_w = (max_w - 28.0).min(250.0).max(96.0);
                            Frame::new()
                                .fill(card_bg)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_min_width(doc_w);
                                    ui.set_max_width(doc_w);
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) =
                                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            ic_r.center(),
                                            15.5,
                                            palette.accent_dim,
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            ic_r.shrink(8.0),
                                            Icon::FileDoc,
                                            palette.accent,
                                        );
                                        let text_w = (doc_w - 72.0).max(90.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(text_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_max_width(text_w);
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Wrap);
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new(&att.filename)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                ui.label(
                                                    RichText::new(&att.meta)
                                                        .size(11.0)
                                                        .color(palette.secondary),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    Icon::Download,
                                                    26.0,
                                                    false,
                                                    "Download file",
                                                )
                                                .clicked()
                                                {
                                                    *action_download = Some((
                                                        msg.wa_id.clone(),
                                                        msg.media_spec.clone(),
                                                        msg.media_path.clone(),
                                                        att.filename.clone(),
                                                        att.size_bytes,
                                                        msg.outgoing,
                                                        msg.sender_jid.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                });
                        }

                        // Voice Note Waveform
                        if let Some(vn) = &msg.voice_note {
                            let is_playing = playing_id == Some(msg.id);
                            ui.horizontal(|ui| {
                                let (btn_r, btn_resp) =
                                    ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                                ui.painter().circle_filled(
                                    btn_r.center(),
                                    15.5,
                                    if is_playing {
                                        palette.accent
                                    } else {
                                        palette.accent_dim
                                    },
                                );
                                paint_icon(
                                    ui.painter(),
                                    btn_r.shrink(8.0),
                                    if is_playing { Icon::Pause } else { Icon::Play },
                                    if is_playing {
                                        palette.on_accent
                                    } else {
                                        palette.accent
                                    },
                                );
                                if btn_resp.on_hover_text("Play / pause voice note").clicked() {
                                    *action_toggle_voice = Some(msg.id);
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let bar_count = vn.bars.len().max(1);
                                    let wave_w = (bar_count as f32 * 6.0)
                                        .min((max_w - 78.0).min(210.0).max(64.0));
                                    let (wave_r, wave_resp) =
                                        ui.allocate_exact_size(vec2(wave_w, 22.0), Sense::click());
                                    if wave_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if wave_resp.clicked() {
                                        if let Some(pos) = wave_resp.interact_pointer_pos() {
                                            let frac = ((pos.x - wave_r.left())
                                                / wave_r.width().max(1.0))
                                            .clamp(0.0, 0.98);
                                            *action_seek_voice = Some((msg.id, frac));
                                        }
                                    }
                                    let _ = wave_resp.on_hover_text("Click waveform to seek");
                                    let step = wave_w / bar_count as f32;
                                    for (i, amp) in vn.bars.iter().enumerate() {
                                        let frac = i as f32 / bar_count as f32;
                                        let h = ((*amp as f32 / 100.0) * 20.0).max(3.5);
                                        let x = wave_r.left() + i as f32 * step + step * 0.5;
                                        let played = is_playing && frac <= voice_progress;
                                        let col = if played {
                                            palette.accent
                                        } else {
                                            palette.secondary
                                        };
                                        ui.painter().line_segment(
                                            [
                                                pos2(x, wave_r.center().y - h * 0.5),
                                                pos2(x, wave_r.center().y + h * 0.5),
                                            ],
                                            Stroke::new(2.0, col),
                                        );
                                    }
                                    ui.allocate_ui_with_layout(
                                        vec2(ui.available_width().max(60.0), 18.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let elapsed = if is_playing {
                                                (vn.duration_secs as f32 * voice_progress).round()
                                                    as u32
                                            } else {
                                                vn.duration_secs
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}:{:02}",
                                                    elapsed / 60,
                                                    elapsed % 60
                                                ))
                                                .size(10.5)
                                                .color(palette.secondary),
                                            );
                                            if msg.outgoing {
                                                let (mic_r, mic_resp) = ui.allocate_exact_size(
                                                    vec2(12.0, 12.0),
                                                    Sense::hover(),
                                                );
                                                let played =
                                                    msg.status == DeliveryStatus::Played;
                                                paint_icon(
                                                    ui.painter(),
                                                    mic_r,
                                                    Icon::Mic,
                                                    if played {
                                                        palette.read
                                                    } else {
                                                        palette.secondary
                                                    },
                                                );
                                                let _ = mic_resp.on_hover_text(if played {
                                                    "Voice note played"
                                                } else {
                                                    "Not played yet"
                                                });
                                            }
                                            if is_playing
                                                && ui.small_button(format!("{voice_speed:.1}x")).clicked()
                                            {
                                                *action_cycle_speed = true;
                                            }
                                            if let Some(vpath) = &msg.media_path {
                                                if msg.voice_transcript.is_none()
                                                    && ui
                                                        .small_button(
                                                            RichText::new("Transcribe")
                                                                .size(10.0)
                                                                .color(palette.accent),
                                                        )
                                                        .clicked()
                                                {
                                                    *action_transcribe = Some((
                                                        msg.id,
                                                        std::path::PathBuf::from(vpath),
                                                    ));
                                                }
                                            }
                                        },
                                    );
                                    if let Some(tr) = &msg.voice_transcript {
                                        ui.add_space(3.0);
                                        Frame::new()
                                            .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 50))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(6, 4))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(tr)
                                                        .size(11.0)
                                                        .color(palette.text),
                                                );
                                            });
                                    }
                                });
                            });
                        }

                        // Rich Location Map Card (click opens OpenStreetMap in browser)
                        if let Some(loc) = &msg.location {
                            let map_url = format!(
                                "https://www.openstreetmap.org/?mlat={:.6}&mlon={:.6}#map=16/{:.6}/{:.6}",
                                loc.lat, loc.lon, loc.lat, loc.lon
                            );
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 56);
                            let card_resp = Frame::new()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width((max_w - 24.0).min(220.0).max(80.0));
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) =
                                            ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            ic_r.center(),
                                            14.5,
                                            palette.accent_dim,
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            ic_r.shrink(7.0),
                                            Icon::Pin,
                                            palette.accent,
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(
                                                    loc.name.as_deref().unwrap_or("Shared Location"),
                                                )
                                                .size(12.5)
                                                .strong()
                                                .color(palette.text),
                                            );
                                            if let Some(addr) = &loc.address {
                                                ui.label(
                                                    RichText::new(addr)
                                                        .size(11.0)
                                                        .color(palette.secondary),
                                                );
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{:.5}, {:.5} · Open on Map",
                                                    loc.lat, loc.lon
                                                ))
                                                .size(10.5)
                                                .color(palette.accent),
                                            );
                                        });
                                    });
                                });
                            link_hits.push((card_resp.response.rect, map_url));
                        }

                        // Rich Shared Contact Card (Copy Number + Direct Message button)
                        if let Some(cc) = &msg.contact_card {
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 56);
                            Frame::new()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width((max_w - 24.0).min(220.0).max(80.0));
                                    ui.horizontal(|ui| {
                                        let (av_r, _) =
                                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                        let initial = cc
                                            .name
                                            .chars()
                                            .next()
                                            .unwrap_or('C')
                                            .to_ascii_uppercase()
                                            .to_string();
                                        paint_avatar(
                                            ui.painter(),
                                            av_r.center(),
                                            15.5,
                                            (cc.name.len() as u32).wrapping_mul(2654435761),
                                            &initial,
                                            false,
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&cc.name)
                                                    .size(12.8)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            if let Some(ph) = &cc.phone {
                                                ui.label(
                                                    RichText::new(ph)
                                                        .size(11.2)
                                                        .color(palette.secondary),
                                                );
                                            }
                                        });
                                    });
                                    if let Some(ph) = &cc.phone {
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let msg_btn = Frame::new()
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(9, 4))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("Message")
                                                            .size(11.0)
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    );
                                                });
                                            contact_hits.push((
                                                msg_btn.response.rect,
                                                ph.clone(),
                                                true,
                                            ));
                                            let copy_btn = Frame::new()
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(9, 4))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("Copy Number")
                                                            .size(11.0)
                                                            .color(palette.text),
                                                    );
                                                });
                                            contact_hits.push((
                                                copy_btn.response.rect,
                                                ph.clone(),
                                                false,
                                            ));
                                        });
                                    }
                                });
                        }

                        // Rich Poll Card (question + interactive live voting options)
                        if let Some(poll) = &msg.poll {
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 56);
                            Frame::new()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width((max_w - 24.0).min(220.0).max(80.0));
                                    let total_votes = poll.votes.len();
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("POLL")
                                                .size(9.5)
                                                .strong()
                                                .color(palette.accent),
                                        );
                                        if total_votes > 0 {
                                            ui.label(
                                                RichText::new(format!("· {total_votes} votes"))
                                                    .size(9.5)
                                                    .color(palette.secondary),
                                            );
                                        }
                                    });
                                    let poll_q_w = (ui.available_width() - 4.0).max(80.0);
                                    crate::emoji::paint_multiline_with_emoji(
                                        ui,
                                        &poll.question,
                                        FontId::proportional(13.0),
                                        palette.text,
                                        poll_q_w,
                                    );
                                    if !poll.options.is_empty() {
                                        ui.add_space(4.0);
                                        let total_v = total_votes.max(1) as f32;
                                        for opt in &poll.options {
                                            let count = poll
                                                .votes
                                                .values()
                                                .filter(|choices| choices.contains(opt))
                                                .count();
                                            let voted = poll.my_votes.iter().any(|v| v == opt);
                                            let frac = if total_votes > 0 {
                                                (count as f32 / total_v).clamp(0.0, 1.0)
                                            } else {
                                                0.0
                                            };
                                            let opt_resp = Frame::new()
                                                .fill(if voted {
                                                    palette.accent_dim
                                                } else {
                                                    palette.surface
                                                })
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    if voted {
                                                        palette.accent
                                                    } else {
                                                        palette.outline
                                                    },
                                                ))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(8, 5))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        let prefix = if voted { "[x] " } else { "[ ] " };
                                                        let opt_max_w = (ui.available_width()
                                                            - if count > 0 { 32.0 } else { 4.0 })
                                                        .max(60.0);
                                                        render_singleline_emoji_label(
                                                            ui,
                                                            &format!("{prefix}{opt}"),
                                                            11.8,
                                                            if voted {
                                                                palette.accent
                                                            } else {
                                                                palette.text
                                                            },
                                                            opt_max_w,
                                                        );
                                                        if count > 0 {
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(
                                                                            count.to_string(),
                                                                        )
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(palette.secondary),
                                                                    );
                                                                },
                                                            );
                                                        }
                                                    });
                                                    if total_votes > 0 {
                                                        ui.add_space(3.0);
                                                        let (bar_r, _) = ui.allocate_exact_size(
                                                            vec2(ui.available_width(), 3.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            bar_r,
                                                            CornerRadius::same(2),
                                                            palette.panel,
                                                        );
                                                        if frac > 0.0 {
                                                            let fill_r = egui::Rect::from_min_size(
                                                                bar_r.min,
                                                                vec2(bar_r.width() * frac, 3.0),
                                                            );
                                                            ui.painter().rect_filled(
                                                                fill_r,
                                                                CornerRadius::same(2),
                                                                palette.accent,
                                                            );
                                                        }
                                                    }
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if opt_resp.hovered() {
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            if opt_resp.on_hover_text("Click to vote").clicked() {
                                                *action_vote_poll = Some((msg.id, opt.clone()));
                                            }
                                            ui.add_space(3.0);
                                        }
                                    }
                                });
                        }

                        let suppress_plain_body = (msg.location.is_some()
                            && msg.body == "Location shared")
                            || (msg.contact_card.is_some() && msg.body.starts_with("Contact:"))
                            || (msg.poll.is_some() && msg.body.starts_with("Poll:"));

                        if !msg.body.is_empty() && !suppress_plain_body {
                            if reply_inline_meta {
                                ui.allocate_ui_with_layout(
                                    vec2(snug_w.min(ui.available_width()).max(1.0), inline_row_h),
                                    egui::Layout::left_to_right(egui::Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        render_formatted_body(
                                            ui,
                                            palette,
                                            &msg.body,
                                            msg_font_size,
                                            &mut link_hits,
                                        );
                                        render_inline_meta_aligned(
                                            ui,
                                            palette,
                                            msg,
                                            is_group,
                                            group_others_count,
                                            action_msg_info,
                                            meta_top_pad,
                                        );
                                    },
                                );
                            } else {
                                render_formatted_body(ui, palette, &msg.body, msg_font_size, &mut link_hits);
                                // Rich OpenGraph Link Preview Card
                                if let Some(lp) = link_preview {
                                    let lp_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 52);
                                    let mut copy_preview_url = false;
                                    let lp_resp = Frame::new()
                                        .fill(lp_bg)
                                        .stroke(Stroke::new(1.0, palette.outline_strong))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(Margin::symmetric(9, 6))
                                        .show(ui, |ui| {
                                            ui.set_max_width((max_w - 28.0).max(120.0));
                                            ui.allocate_ui_with_layout(
                                                vec2(ui.available_width().max(80.0), 18.0),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(&lp.domain)
                                                            .size(10.2)
                                                            .strong()
                                                            .color(palette.accent),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .small_button(
                                                                    RichText::new("Copy")
                                                                        .size(9.8)
                                                                        .color(palette.secondary),
                                                                )
                                                                .on_hover_text("Copy link URL")
                                                                .clicked()
                                                            {
                                                                copy_preview_url = true;
                                                            }
                                                        },
                                                    );
                                                },
                                            );
                                            ui.label(
                                                RichText::new(&lp.title)
                                                    .size(12.2)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            if let Some(desc) = &lp.description {
                                                ui.label(
                                                    RichText::new(desc)
                                                        .size(11.0)
                                                        .color(palette.secondary),
                                                );
                                            }
                                        });
                                    if copy_preview_url {
                                        *action_copy = Some(lp.url.clone());
                                    } else {
                                        link_hits.push((lp_resp.response.rect, lp.url.clone()));
                                    }
                                }
                                if let Some(tr) = &msg.translated_body {
                                    ui.add_space(4.0);
                                    Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 52))
                                        .stroke(Stroke::new(1.0, palette.outline))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.set_max_width((max_w - 28.0).max(120.0));
                                            ui.label(
                                                RichText::new("TRANSLATED")
                                                    .size(9.0)
                                                    .strong()
                                                    .color(palette.accent),
                                            );
                                            ui.label(
                                                RichText::new(tr)
                                                    .size((msg_font_size - 0.5).max(11.0))
                                                    .color(palette.text),
                                            );
                                        });
                                }
                                ui.allocate_ui_with_layout(
                                    vec2(snug_w.min(ui.available_width()).max(1.0), 14.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        render_inline_meta_rtl(
                                            ui,
                                            palette,
                                            msg,
                                            is_group,
                                            group_others_count,
                                            action_msg_info,
                                        );
                                    },
                                );
                            }
                        } else {
                            ui.allocate_ui_with_layout(
                                vec2(snug_w.min(ui.available_width()).max(1.0), 14.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    render_inline_meta_rtl(
                                        ui,
                                        palette,
                                        msg,
                                        is_group,
                                        group_others_count,
                                        action_msg_info,
                                    );
                                },
                            );
                        }
                    });
                }
            });
            Some(frame_resp.response.rect)
        } else {
            None
        };

        // Reliable right-click context menu WITHOUT stealing left-clicks from the media preview card!
        let bubble_rect = match (media_card_rect, text_bubble_rect) {
            (Some(mr), Some(tr)) => mr.union(tr),
            (Some(mr), None) => mr,
            (None, Some(tr)) => tr,
            (None, None) => egui::Rect::NOTHING,
        };
        let text_bubble_interact = text_bubble_rect.map(|tr| {
            ui.interact(
                tr,
                ui.scope_id().with(("msg-ctx", msg.id)),
                Sense::click(),
            )
        });

        // Register clickable link overlays AFTER text_bubble_interact so left-clicking any URL
        // inside a message bubble opens it directly in the system browser!
        let mut link_or_contact_clicked = false;
        for (idx, (hit_r, url)) in link_hits.into_iter().enumerate() {
            let lresp = ui
                .interact(
                    hit_r,
                    ui.scope_id().with(("msg-link", msg.id, idx)),
                    Sense::click(),
                )
                .on_hover_text(format!("Open {url}"));
            if lresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if lresp.clicked() {
                *action_open_url = Some(url);
                link_or_contact_clicked = true;
            }
        }
        for (idx, (hit_r, phone, is_message_btn)) in contact_hits.into_iter().enumerate() {
            let cresp = ui.interact(
                hit_r,
                ui.scope_id().with(("msg-contact-act", msg.id, idx)),
                Sense::click(),
            );
            if cresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if cresp.clicked() {
                if is_message_btn {
                    *action_message_phone = Some(phone);
                } else {
                    *action_copy = Some(phone);
                }
                link_or_contact_clicked = true;
            }
        }

        // Privacy Blur Mode: mask bubble contents cleanly until hovered
        if privacy_blur && bubble_rect.width() > 4.0 && bubble_rect.height() > 4.0 {
            let hovered = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| bubble_rect.expand(4.0).contains(p));
            if !hovered {
                ui.painter().rect_filled(
                    bubble_rect.shrink(1.0),
                    radius,
                    Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 242),
                );
                let bar_w = (bubble_rect.width() * 0.58).clamp(32.0, 180.0);
                let bar_r = egui::Rect::from_center_size(
                    bubble_rect.center(),
                    vec2(bar_w, 10.0),
                );
                ui.painter().rect_filled(
                    bar_r,
                    CornerRadius::same(5),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                );
            }
        }

        // Multi-select circular checkbox beside each bubble
        if multi_select && bubble_rect.width() > 4.0 {
            let cb_r = if msg.outgoing {
                egui::Rect::from_min_size(
                    pos2(bubble_rect.left() - 28.0, bubble_rect.center().y - 10.0),
                    vec2(20.0, 20.0),
                )
            } else {
                egui::Rect::from_min_size(
                    pos2(bubble_rect.right() + 8.0, bubble_rect.center().y - 10.0),
                    vec2(20.0, 20.0),
                )
            };
            let cb_resp = ui.interact(
                cb_r,
                ui.scope_id().with(("msg-sel-cb", msg.id)),
                Sense::click(),
            );
            if cb_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if is_selected {
                ui.painter().circle_filled(cb_r.center(), 9.0, palette.accent);
                paint_icon(ui.painter(), cb_r.shrink(4.0), Icon::CheckSingle, palette.on_accent);
                ui.painter().rect_stroke(
                    bubble_rect.expand(1.5),
                    radius,
                    Stroke::new(1.5, palette.accent),
                    egui::StrokeKind::Outside,
                );
            } else {
                ui.painter().circle_filled(cb_r.center(), 9.0, palette.surface);
                ui.painter().circle_stroke(
                    cb_r.center(),
                    9.0,
                    Stroke::new(1.4, palette.outline_strong),
                );
            }
            if cb_resp.clicked()
                || text_bubble_interact.as_ref().is_some_and(|r| r.clicked())
                || media_click_resp.as_ref().is_some_and(|r| r.clicked())
            {
                *action_toggle_select = Some(msg.id);
            }
        }

        let double_replied = double_click_to_reply
            && !multi_select
            && !link_or_contact_clicked
            && (text_bubble_interact
                .as_ref()
                .is_some_and(|r| r.double_clicked())
                || media_click_resp
                    .as_ref()
                    .is_some_and(|r| r.double_clicked()));
        if double_replied {
            *action_reply = Some(build_quoted_reply(msg));
        }

        let mut swipe_replied = false;
        let swipe_id = ui.scope_id().with("mob-bubble-swipe");
        if allow_bubble_swipe && !multi_select && !link_or_contact_clicked && bubble_rect.width() > 4.0 {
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
                ui.ctx().data_mut(|d| {
                    d.insert_temp::<Option<(u64, bool)>>(swipe_id, None);
                });
            }
            let mut updated_this_row = false;
            if focused && primary_down {
                if let (Some(start), Some(cur)) = (press_origin, latest_pos) {
                    if start.x > 36.0 && bubble_rect.contains(start) {
                        let dx = cur.x - start.x;
                        let dy = (cur.y - start.y).abs();
                        if dx >= 14.0 && dx > dy * 1.35 {
                            let progress = ((dx - 14.0) / 38.0).clamp(0.0, 1.0);
                            let ind_x = (bubble_rect.left() - 18.0).max(20.0);
                            let ind_c = pos2(ind_x, bubble_rect.center().y);
                            let alpha = (progress * 230.0) as u8;
                            let bg = if dx >= 52.0 {
                                palette.accent
                            } else {
                                Color32::from_rgba_unmultiplied(
                                    palette.surface_active.r(),
                                    palette.surface_active.g(),
                                    palette.surface_active.b(),
                                    alpha.max(80),
                                )
                            };
                            let fg = if dx >= 52.0 {
                                palette.on_accent
                            } else {
                                palette.accent
                            };
                            ui.painter().circle_filled(ind_c, 12.0, bg);
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(ind_c, vec2(12.0, 12.0)),
                                Icon::ArrowLeft,
                                fg,
                            );
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(swipe_id, Some((msg.id, dx >= 52.0)));
                            });
                            updated_this_row = true;
                        }
                    }
                }
                if !updated_this_row {
                    let recorded: Option<(u64, bool)> =
                        ui.ctx().data(|d| d.get_temp(swipe_id)).flatten();
                    if recorded.is_some_and(|(mid, _)| mid == msg.id) {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp::<Option<(u64, bool)>>(swipe_id, None);
                        });
                    }
                }
            }
            if focused && primary_released {
                let recorded: Option<(u64, bool)> =
                    ui.ctx().data(|d| d.get_temp(swipe_id)).flatten();
                if let Some((mid, triggered)) = recorded {
                    if mid == msg.id {
                        if triggered {
                            *action_reply = Some(build_quoted_reply(msg));
                            swipe_replied = true;
                        }
                        ui.ctx().data_mut(|d| {
                            d.insert_temp::<Option<(u64, bool)>>(swipe_id, None);
                        });
                    }
                }
            } else if !primary_down {
                let recorded: Option<(u64, bool)> =
                    ui.ctx().data(|d| d.get_temp(swipe_id)).flatten();
                if recorded.is_some_and(|(mid, _)| mid == msg.id) {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp::<Option<(u64, bool)>>(swipe_id, None);
                    });
                }
            }
        } else {
            let recorded: Option<(u64, bool)> =
                ui.ctx().data(|d| d.get_temp(swipe_id)).flatten();
            if recorded.is_some_and(|(mid, _)| mid == msg.id) {
                ui.ctx().data_mut(|d| {
                    d.insert_temp::<Option<(u64, bool)>>(swipe_id, None);
                });
            }
        }

        if is_mobile {
            if !multi_select
                && !link_or_contact_clicked
                && !double_replied
                && !swipe_replied
                && (text_bubble_interact
                    .as_ref()
                    .is_some_and(|r| r.clicked() || r.secondary_clicked())
                    || media_click_resp
                        .as_ref()
                        .is_some_and(|r| r.secondary_clicked()))
            {
                *action_open_mobile_sheet = Some(msg.id);
            }
        } else {
            let btn_rect = if msg.outgoing {
                egui::Rect::from_min_size(
                    pos2(bubble_rect.left() - 28.0, bubble_rect.top() + 3.0),
                    vec2(24.0, 24.0),
                )
            } else {
                egui::Rect::from_min_size(
                    pos2(bubble_rect.right() + 4.0, bubble_rect.top() + 3.0),
                    vec2(24.0, 24.0),
                )
            };
            let hover_zone = bubble_rect.union(btn_rect).expand(6.0);
            let pointer_near = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| hover_zone.contains(p));
            let menu_btn_resp = ui.interact(
                btn_rect,
                ui.scope_id().with(("msg-more-btn", msg.id)),
                Sense::click(),
            );
            let menu_is_open = egui::Popup::is_id_open(ui.ctx(), menu_btn_resp.id.with("popup"));
            if pointer_near || menu_is_open {
                let bg = if menu_btn_resp.hovered() || menu_is_open {
                    palette.surface_active
                } else {
                    palette.surface
                };
                ui.painter()
                    .circle_filled(btn_rect.center(), 11.5, bg);
                ui.painter().circle_stroke(
                    btn_rect.center(),
                    11.5,
                    Stroke::new(1.0, palette.outline_strong),
                );
                paint_icon(
                    ui.painter(),
                    btn_rect.shrink(4.0),
                    Icon::MoreDots,
                    if menu_btn_resp.hovered() || menu_is_open {
                        palette.accent
                    } else {
                        palette.secondary
                    },
                );
            }

            let mut render_msg_menu = |ui: &mut Ui| {
                ui.set_min_width(222.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for (emoji, label) in [
                        ("👍", "Thumbs up"),
                        ("❤️", "Love"),
                        ("😂", "Haha"),
                        ("😮", "Wow"),
                        ("😢", "Sad"),
                        ("🙏", "Thanks"),
                        ("🔥", "Fire"),
                    ] {
                        if crate::emoji::emoji_button(
                            ui,
                            emoji,
                            27.0,
                            palette.surface,
                            palette.surface_hover,
                            Color32::TRANSPARENT,
                            label,
                        )
                        .clicked()
                        {
                            *action_react = Some((msg.id, emoji.to_owned()));
                            ui.close();
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+").size(14.0).strong().color(palette.text),
                            )
                            .min_size(vec2(27.0, 27.0))
                            .fill(palette.surface)
                            .corner_radius(CornerRadius::same(7)),
                        )
                        .on_hover_text("Pick any emoji reaction")
                        .clicked()
                    {
                        *action_open_emoji_react = Some(msg.id);
                        ui.close();
                    }
                });
                ui.separator();
                if ui.button("Reply").clicked() {
                    *action_reply = Some(build_quoted_reply(msg));
                    ui.close();
                }
                if (!msg.body.trim().is_empty() || msg.media_path.is_some())
                    && msg.body != "You deleted this message"
                    && msg.body != "This message was deleted"
                    && ui.button("Forward").clicked()
                {
                    *action_forward = Some(msg.id);
                    ui.close();
                }
                if !msg.body.trim().is_empty() && ui.button("Copy text").clicked() {
                    *action_copy = Some(msg.body.clone());
                    ui.close();
                }
                if !msg.body.trim().is_empty()
                    && msg.translated_body.is_none()
                    && ui.button("Translate").clicked()
                {
                    *action_translate = Some((msg.id, msg.body.clone()));
                    ui.close();
                }
                if msg.outgoing
                    && !msg.body.trim().is_empty()
                    && msg.body != "You deleted this message"
                    && ui.button("Edit message").clicked()
                {
                    *action_edit = Some((msg.id, msg.body.clone()));
                    ui.close();
                }
                if ui
                    .button(if msg.starred {
                        "Unstar message"
                    } else {
                        "Star message"
                    })
                    .clicked()
                {
                    *action_star = Some(msg.id);
                    ui.close();
                }
                if ui
                    .button(if is_pinned_msg {
                        "Unpin message"
                    } else {
                        "Pin to top"
                    })
                    .clicked()
                {
                    *action_pin_msg = Some(msg.id);
                    ui.close();
                }
                if ui.button("Select messages").clicked() {
                    *action_toggle_select = Some(msg.id);
                    ui.close();
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.label(RichText::new("Remind:").size(11.0).color(palette.secondary));
                    let now_utc = chrono::Utc::now().timestamp();
                    for (lbl, ts) in [
                        ("15m", now_utc + 15 * 60),
                        ("1h", now_utc + 3600),
                        ("3h", now_utc + 3 * 3600),
                        ("9 AM", tomorrow_at_9am_secs()),
                    ] {
                        if ui
                            .small_button(RichText::new(lbl).size(10.5).color(palette.accent))
                            .clicked()
                        {
                            *action_remind = Some((msg.id, ts));
                            ui.close();
                        }
                    }
                });
                if msg.outgoing && ui.button("Message Info").clicked() {
                    *action_msg_info = Some(msg.id);
                    ui.close();
                }
                ui.separator();
                if msg.outgoing
                    && msg.body != "You deleted this message"
                    && ui
                        .button(RichText::new("Delete for everyone").color(palette.danger))
                        .clicked()
                {
                    *action_delete = Some((msg.id, true));
                    ui.close();
                }
                if ui
                    .button(RichText::new("Delete for me").color(palette.warning))
                    .clicked()
                {
                    *action_delete = Some((msg.id, false));
                    ui.close();
                }
            };

            if let Some(mresp) = &media_click_resp {
                mresp.context_menu(&mut render_msg_menu);
            }
            if let Some(tresp) = &text_bubble_interact {
                tresp.context_menu(&mut render_msg_menu);
            }
            let popup_id = menu_btn_resp.id.with("popup");
            egui::Popup::menu(&menu_btn_resp)
                .id(popup_id)
                .show(&mut render_msg_menu);
            if double_replied {
                egui::Popup::close_id(ui.ctx(), popup_id);
            }
        }

        // Compact Floating Reaction Pill tucked right below the bubble's corner
        if !msg.reactions.is_empty() {
            let row_w = ui.available_width();
            let (row_r, _) = ui.allocate_exact_size(vec2(row_w, 22.0), Sense::hover());
            let mut cursor_x = if msg.outgoing {
                row_r.right() - 4.0
            } else {
                row_r.left() + 4.0
            };
            for react in &msg.reactions {
                let mut parts = react.split_whitespace();
                let emoji_str = parts.next().unwrap_or(react.as_str());
                let count: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let count_galley = (count > 1).then(|| {
                    ui.painter().layout_no_wrap(
                        count.to_string(),
                        FontId::proportional(10.5),
                        palette.secondary,
                    )
                });
                let icon_side = 15.0;
                let pill_w = if let Some(ref g) = count_galley {
                    6.0 + icon_side + 4.0 + g.size().x + 7.0
                } else {
                    6.0 + icon_side + 6.0
                };
                let pill_r = if msg.outgoing {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x - pill_w, row_r.top()),
                        vec2(pill_w, 21.0),
                    );
                    cursor_x -= pill_w + 4.0;
                    r
                } else {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x, row_r.top()),
                        vec2(pill_w, 21.0),
                    );
                    cursor_x += pill_w + 4.0;
                    r
                };
                let resp = ui.interact(
                    pill_r,
                    ui.scope_id().with(("react", msg.id, react)),
                    Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect_filled(
                    pill_r,
                    CornerRadius::same(11),
                    if resp.hovered() {
                        palette.surface_hover
                    } else {
                        palette.surface
                    },
                );
                ui.painter().rect_stroke(
                    pill_r,
                    CornerRadius::same(11),
                    Stroke::new(1.0, palette.outline_strong),
                    egui::StrokeKind::Inside,
                );
                let ic_r = egui::Rect::from_min_size(
                    pos2(pill_r.left() + 6.0, pill_r.center().y - icon_side * 0.5),
                    vec2(icon_side, icon_side),
                );
                if !crate::emoji::paint_emoji_cluster(ui.painter(), ui.ctx(), emoji_str, ic_r) {
                    ui.painter().text(
                        ic_r.center(),
                        egui::Align2::CENTER_CENTER,
                        emoji_str,
                        FontId::proportional(12.0),
                        palette.text,
                    );
                }
                if let Some(g) = count_galley {
                    ui.painter().galley(
                        pos2(ic_r.right() + 4.0, pill_r.center().y - g.size().y * 0.5),
                        g,
                        palette.secondary,
                    );
                }
                if resp.clicked() {
                    *action_react = Some((msg.id, emoji_str.to_owned()));
                }
            }
        }
    });
}

fn paint_status_tick(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
) {
    let (tick_r, resp) = ui.allocate_exact_size(vec2(15.0, 11.0), Sense::click());
    let (ic, col) = match msg.status {
        DeliveryStatus::Pending => (Icon::Clock, palette.dim),
        DeliveryStatus::Sent => (Icon::CheckSingle, palette.secondary),
        DeliveryStatus::Delivered => (Icon::CheckDouble, palette.secondary),
        DeliveryStatus::Read | DeliveryStatus::Played => (Icon::CheckDouble, palette.read),
    };
    paint_icon(ui.painter(), tick_r, ic, col);
    let tip = if is_group {
        let p_cnt = msg.played_by.len();
        let r_cnt = msg.read_by.len().max(p_cnt);
        let d_cnt = msg.delivered_by.len().max(r_cnt);
        if let Some(total) = group_others_count {
            match msg.status {
                DeliveryStatus::Played => {
                    format!("Played by everyone ({total}/{total}) · click for Message Info")
                }
                DeliveryStatus::Read => {
                    if msg.voice_note.is_some() {
                        format!("Read by everyone · Played by {p_cnt}/{total} · click for Message Info")
                    } else {
                        format!("Read by everyone ({total}/{total}) · click for Message Info")
                    }
                }
                DeliveryStatus::Delivered => format!(
                    "Delivered to all ({total}/{total}) · Read by {r_cnt}/{total} · click for Message Info"
                ),
                DeliveryStatus::Sent => format!(
                    "Sent · Delivered to {d_cnt}/{total} · Read by {r_cnt}/{total} · click for Message Info"
                ),
                DeliveryStatus::Pending => "Sending… · click for Message Info".to_owned(),
            }
        } else {
            format!(
                "{} · Delivered to {d_cnt} · Read by {r_cnt} · click for Message Info",
                msg.status.label()
            )
        }
    } else {
        format!("{} · click for Message Info", msg.status.label())
    };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.on_hover_text(tip).clicked() {
        *action_msg_info = Some(msg.id);
    }
}

fn render_inline_meta_aligned(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
    top_pad: f32,
) {
    const META_ROW_H: f32 = 14.0;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width().max(1.0), top_pad + META_ROW_H),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if top_pad > 0.0 {
                ui.add_space(top_pad);
            }
            ui.allocate_ui_with_layout(
                vec2(ui.available_width().max(1.0), META_ROW_H),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if msg.edited {
                        ui.label(
                            RichText::new("edited")
                                .size(10.0)
                                .italics()
                                .color(palette.dim),
                        );
                    }
                    ui.label(
                        RichText::new(&msg.timestamp)
                            .size(10.0)
                            .color(palette.secondary),
                    );
                    if msg.outgoing {
                        paint_status_tick(
                            ui,
                            palette,
                            msg,
                            is_group,
                            group_others_count,
                            action_msg_info,
                        );
                    }
                },
            );
        },
    );
}

/// Right-to-left metadata row for multi-line, media, document, and voice bubbles so
/// ticks stay pinned cleanly to the bottom-right corner without flipping left.
fn render_inline_meta_rtl(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
) {
    ui.spacing_mut().item_spacing.x = 4.0;
    if msg.outgoing {
        paint_status_tick(
            ui,
            palette,
            msg,
            is_group,
            group_others_count,
            action_msg_info,
        );
    }
    ui.label(
        RichText::new(&msg.timestamp)
            .size(10.0)
            .color(palette.secondary),
    );
    if msg.edited {
        ui.label(
            RichText::new("edited")
                .size(10.0)
                .italics()
                .color(palette.dim),
        );
    }
}

fn render_singleline_emoji_label(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
) {
    render_singleline_emoji_label_styled(ui, text, size, color, max_width, false);
}

fn render_singleline_emoji_strong(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
) {
    render_singleline_emoji_label_styled(ui, text, size, color, max_width, true);
}

fn render_singleline_emoji_label_styled(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
    strong: bool,
) {
    let font = FontId::proportional(size);
    if !crate::emoji::contains_emoji(text) {
        let mut rt = RichText::new(text).size(size).color(color);
        if strong {
            rt = rt.strong();
        }
        ui.scope(|ui| {
            ui.set_max_width(max_width.max(40.0));
            ui.add(egui::Label::new(rt).truncate());
        });
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width.max(40.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let mut placements = Vec::new();
    crate::emoji::append_job_with_emoji(
        &mut job,
        &mut placements,
        text,
        egui::TextFormat::simple(font, color),
    );
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), color);
    crate::emoji::paint_galley_emojis(
        ui.painter(),
        ui.ctx(),
        &galley,
        rect.min,
        &placements,
        color,
    );
}

fn clean_url_token(raw: &str) -> &str {
    raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '"', '\''])
}

fn extract_urls_from_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while !rest.is_empty() {
            if let Some(http_idx) = rest.find("https://").or_else(|| rest.find("http://")) {
                let after = &rest[http_idx..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                let url = clean_url_token(&after[..end]);
                if url.len() > 10 {
                    out.push(url.to_owned());
                }
                rest = &after[end..];
            } else {
                break;
            }
        }
    }
    out
}

fn render_formatted_body(
    ui: &mut Ui,
    palette: &Palette,
    text: &str,
    msg_font_size: f32,
    link_hits: &mut Vec<(egui::Rect, String)>,
) {
    // Jumbo full-color WhatsApp emojis when a message is just 1-3 emojis
    if let Some(clusters) = crate::emoji::emoji_only_clusters(text) {
        let side = 34.0;
        let gap = 4.0;
        let total_w =
            clusters.len() as f32 * side + (clusters.len().saturating_sub(1)) as f32 * gap;
        let (rect, _) = ui.allocate_exact_size(vec2(total_w, side), Sense::hover());
        for (i, cluster) in clusters.iter().enumerate() {
            let er = egui::Rect::from_min_size(
                pos2(rect.left() + i as f32 * (side + gap), rect.top()),
                vec2(side, side),
            );
            if !crate::emoji::paint_emoji_cluster(ui.painter(), ui.ctx(), cluster, er) {
                ui.painter().text(
                    er.center(),
                    egui::Align2::CENTER_CENTER,
                    cluster,
                    FontId::proportional(24.0),
                    palette.text,
                );
            }
        }
        return;
    }

    for seg in crate::search::split_code_blocks(text) {
        match seg {
            crate::search::TextSegment::Code { lang, code } => {
                Frame::new()
                    .fill(palette.window)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().max(120.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if lang.is_empty() {
                                    "code"
                                } else {
                                    lang.as_str()
                                })
                                .size(9.8)
                                .strong()
                                .color(palette.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(
                                            RichText::new("Copy")
                                                .size(9.8)
                                                .color(palette.secondary),
                                        )
                                        .on_hover_text("Copy code block")
                                        .clicked()
                                    {
                                        crate::android_bridge::copy_to_clipboard(&code);
                                        ui.ctx().copy_text(code.clone());
                                    }
                                },
                            );
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(&code)
                                    .monospace()
                                    .size((msg_font_size - 0.8).max(10.5))
                                    .color(palette.text),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(3.0);
            }
            crate::search::TextSegment::Text(txt) => {
                render_plain_formatted_segment(ui, palette, &txt, msg_font_size, link_hits);
            }
        }
    }
}

fn render_plain_formatted_segment(
    ui: &mut Ui,
    palette: &Palette,
    text: &str,
    msg_font_size: f32,
    link_hits: &mut Vec<(egui::Rect, String)>,
) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width().max(40.0);
    let mut placements: Vec<String> = Vec::new();
    let mut link_ranges: Vec<(usize, usize, String)> = Vec::new();
    let font = FontId::proportional(msg_font_size);
    let bold_font = FontId::proportional(msg_font_size + 0.3);

    for (line_idx, line) in text.lines().enumerate() {
        if line_idx > 0 {
            job.append(
                "\n",
                0.0,
                egui::TextFormat::simple(font.clone(), palette.text),
            );
        }
        let mut rest = line;
        while !rest.is_empty() {
            if let Some((ent_start, ent_end, entity)) = crate::search::find_next_entity(rest) {
                if ent_start > 0 {
                    append_styled_spans(
                        &mut job,
                        &mut placements,
                        &rest[..ent_start],
                        palette,
                        &font,
                        &bold_font,
                    );
                }
                let start_ch = job.text.chars().count();
                let mut fmt = egui::TextFormat::simple(font.clone(), palette.link);
                fmt.underline = Stroke::new(1.0, palette.link);
                job.append(&entity.display, 0.0, fmt);
                let end_ch = job.text.chars().count();
                link_ranges.push((start_ch, end_ch, entity.action_url));
                rest = &rest[ent_end..];
            } else {
                append_styled_spans(&mut job, &mut placements, rest, palette, &font, &bold_font);
                break;
            }
        }
    }

    if placements.is_empty() && link_ranges.is_empty() {
        ui.label(job);
    } else {
        let galley = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley.clone(), palette.text);
        if !placements.is_empty() {
            crate::emoji::paint_galley_emojis(
                ui.painter(),
                ui.ctx(),
                &galley,
                rect.min,
                &placements,
                palette.text,
            );
        }
        if !link_ranges.is_empty() {
            let mut char_pos = 0usize;
            for row in &galley.rows {
                let row_top = rect.min.y + row.rect().top();
                let row_bot = rect.min.y + row.rect().bottom();
                for (l_start, l_end, url) in &link_ranges {
                    let mut min_x = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    for (gi, g) in row.glyphs.iter().enumerate() {
                        let abs_ch = char_pos + gi;
                        if abs_ch >= *l_start && abs_ch < *l_end {
                            let gx = rect.min.x + g.pos.x;
                            min_x = min_x.min(gx);
                            max_x = max_x.max(gx + g.advance_width.max(4.0));
                        }
                    }
                    if min_x < max_x {
                        link_hits.push((
                            egui::Rect::from_min_max(pos2(min_x, row_top), pos2(max_x, row_bot)),
                            url.clone(),
                        ));
                    }
                }
                char_pos += row.glyphs.len() + usize::from(row.ends_with_newline);
            }
        }
    }
}

fn append_styled_spans(
    job: &mut egui::text::LayoutJob,
    placements: &mut Vec<String>,
    mut slice: &str,
    palette: &Palette,
    font: &FontId,
    bold_font: &FontId,
) {
    while !slice.is_empty() {
        let next_marker = slice.find(['*', '_', '~', '`']);
        match next_marker {
            None => {
                crate::emoji::append_job_with_emoji(
                    job,
                    placements,
                    slice,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                break;
            }
            Some(idx) => {
                if idx > 0 {
                    crate::emoji::append_job_with_emoji(
                        job,
                        placements,
                        &slice[..idx],
                        egui::TextFormat::simple(font.clone(), palette.text),
                    );
                }
                let marker = slice.as_bytes()[idx] as char;
                let after = &slice[idx + 1..];
                if let Some(close) = after.find(marker) {
                    if close > 0 {
                        let inner = &after[..close];
                        let fmt = match marker {
                            '*' => egui::TextFormat {
                                font_id: bold_font.clone(),
                                color: Color32::WHITE,
                                ..Default::default()
                            },
                            '_' => {
                                let mut f = egui::TextFormat::simple(font.clone(), palette.text);
                                f.italics = true;
                                f
                            }
                            '`' => egui::TextFormat {
                                font_id: FontId::monospace((font.size - 0.8).max(10.0)),
                                color: palette.accent,
                                background: Color32::from_rgba_unmultiplied(0, 0, 0, 55),
                                ..Default::default()
                            },
                            _ => {
                                let mut f =
                                    egui::TextFormat::simple(font.clone(), palette.secondary);
                                f.strikethrough = Stroke::new(1.0, palette.secondary);
                                f
                            }
                        };
                        crate::emoji::append_job_with_emoji(job, placements, inner, fmt);
                        slice = &after[close + 1..];
                        continue;
                    }
                }
                job.append(
                    &slice[idx..idx + 1],
                    0.0,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                slice = after;
            }
        }
    }
}

/// Renders the inline Obsidian Live WhatsApp Linking screen directly inside the main pane
/// whenever the active account has no conversations selected yet.
fn show_no_accounts_pane(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut open_new = false;
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas, palette.doodle);
            let card_rect = egui::Rect::from_center_size(
                canvas.center(),
                vec2(
                    (canvas.width() - 24.0).min(380.0).max(160.0),
                    (canvas.height() - 24.0).min(260.0).max(140.0),
                ),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.label(
                                RichText::new("No Accounts Configured")
                                    .size(18.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Add a WhatsApp profile to link your phone via QR code or pairing code.",
                                )
                                .size(12.5)
                                .color(palette.secondary),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ Add WhatsApp Account")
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
                                open_new = true;
                            }
                        });
                    });
            });
        });
    if open_new {
        app.open_new_account_modal();
    }
}

fn show_contact_info_panel(
    app: &mut ObsidianApp,
    ui: &mut Ui,
    palette: &Palette,
    chat: &crate::model::Chat,
    avatar_tex: Option<&egui::TextureHandle>,
) {
    let mut refresh = false;
    let mut sync_history = false;
    let mut close_panel = false;
    let mut mute_req: Option<(bool, Option<i64>)> = None;
    let mut toggle_pin = false;
    let mut toggle_fav = false;
    let mut notes_buf = chat.notes.clone();
    let mut notes_changed = false;
    let mut open_media_id: Option<u64> = None;
    let mut open_doc: Option<DocDownloadAction> = None;
    let mut open_url: Option<String> = None;
    let mut pick_wp = false;
    let mut clear_wp = false;
    let mut set_disappearing: Option<u32> = None;
    let mut set_notify_sound: Option<Option<crate::model::NotificationTone>> = None;
    let mut set_receipt_mode: Option<crate::model::ReadReceiptMode> = None;
    let mut admin_op: Option<crate::live::GroupAdminOp> = None;
    let mut update_nickname: Option<Option<String>> = None;

    #[derive(Clone)]
    struct ContactInfoDerived {
        analytics: crate::search::ChatAnalytics,
        top_senders: Vec<(String, usize)>,
        shared_media: Vec<(u64, Option<String>, bool)>,
        shared_files: Vec<SharedFileRow>,
        shared_links: Vec<(String, String, String)>,
    }
    type ContactInfoCache = (
        (u64, u64, usize, u64, usize, usize),
        std::sync::Arc<ContactInfoDerived>,
    );

    let downloaded_count = chat
        .messages
        .iter()
        .filter(|m| m.media_path.is_some())
        .count();
    let edited_or_body_sum: usize = chat
        .messages
        .iter()
        .map(|m| m.body.len() + usize::from(m.edited) * 7)
        .sum();
    let derived_key = (
        app.active_account_id,
        chat.id,
        chat.messages.len(),
        chat.messages.last().map_or(0, |m| m.id),
        downloaded_count,
        edited_or_body_sum,
    );
    let derived_cache_id = egui::Id::unique("obsidian-contact-info-cache");
    let derived: std::sync::Arc<ContactInfoDerived> = if let Some((_, hit)) = ui
        .ctx()
        .data(|d| d.get_temp::<ContactInfoCache>(derived_cache_id))
        .filter(|(k, _)| *k == derived_key)
    {
        hit
    } else {
        let analytics = crate::search::compute_chat_analytics(chat);
        let mut top_senders: Vec<(String, usize)> = Vec::new();
        if chat.is_group {
            let mut counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            for m in &chat.messages {
                *counts.entry(m.sender.clone()).or_insert(0) += 1;
            }
            top_senders = counts.into_iter().collect();
            top_senders.sort_by_key(|a| std::cmp::Reverse(a.1));
            top_senders.truncate(5);
        }

        // Collect shared Media, Files, and Links for this conversation (newest first)
        let shared_media: Vec<(u64, Option<String>, bool)> = chat
            .messages
            .iter()
            .rev()
            .filter(|m| crate::app::is_gallery_media(m))
            .map(|m| (m.id, m.media_path.clone(), crate::app::is_message_video(m)))
            .collect();

        let shared_files: Vec<SharedFileRow> = chat
            .messages
            .iter()
            .rev()
            .filter_map(|m| {
                m.attachment.as_ref().map(|att| {
                    (
                        m.wa_id.clone(),
                        m.media_spec.clone(),
                        m.media_path.clone(),
                        att.filename.clone(),
                        att.meta.clone(),
                        att.size_bytes,
                        m.timestamp.clone(),
                        m.outgoing,
                        m.sender_jid.clone(),
                    )
                })
            })
            .collect();

        let mut seen_links = std::collections::HashSet::new();
        let mut shared_links: Vec<(String, String, String)> = Vec::new();
        for m in chat.messages.iter().rev() {
            for url in extract_urls_from_text(&m.body) {
                if seen_links.insert(url.clone()) {
                    shared_links.push((url, m.sender.clone(), m.timestamp.clone()));
                }
            }
        }

        let arc = std::sync::Arc::new(ContactInfoDerived {
            analytics,
            top_senders,
            shared_media,
            shared_files,
            shared_links,
        });
        ui.ctx()
            .data_mut(|d| d.insert_temp(derived_cache_id, (derived_key, arc.clone())));
        arc
    };

    let analytics = &derived.analytics;
    let total_msgs = analytics.total;
    let sent_msgs = analytics.sent;
    let recv_msgs = analytics.received;
    let top_senders = &derived.top_senders;
    let shared_media = &derived.shared_media;
    let shared_files = &derived.shared_files;
    let shared_links = &derived.shared_links;

    let mut thumb_map: std::collections::HashMap<u64, egui::TextureHandle> =
        std::collections::HashMap::new();
    if app.contact_info_tab == 0 {
        let gq = app.contact_info_gallery_query.trim().to_lowercase();
        let mut missing_gallery_ids: Vec<u64> = Vec::new();
        for (mid, path_opt, _) in shared_media
            .iter()
            .filter(|(_, p, is_vid)| {
                gq.is_empty()
                    || p.as_deref().is_some_and(|s| s.to_lowercase().contains(&gq))
                    || (*is_vid && ("video".contains(&gq) || "mp4".contains(&gq)))
                    || (!*is_vid && ("photo".contains(&gq) || "image".contains(&gq)))
            })
            .take(24)
        {
            let loaded = path_opt
                .as_deref()
                .and_then(|p| app.media_texture(ui.ctx(), p));
            if let Some(tex) = loaded {
                thumb_map.insert(*mid, tex);
            } else {
                missing_gallery_ids.push(*mid);
            }
        }
        if !missing_gallery_ids.is_empty() {
            let active_account_id = app.active_account_id;
            let chat_jid = chat.wa_jid.clone().unwrap_or_default();
            for mid in missing_gallery_ids {
                if let Some(m) = chat.messages.iter().find(|m| m.id == mid) {
                    if let (Some(wid), Some(spec)) = (m.wa_id.as_deref(), m.media_spec.as_ref()) {
                        if !wid.is_empty()
                            && matches!(
                                spec.kind,
                                crate::model::MediaKind::Image | crate::model::MediaKind::Sticker
                            )
                            && (m.media_path.is_none()
                                || m.media_path
                                    .as_deref()
                                    .is_some_and(|p| matches!(app.media_textures.get(p), Some(None))))
                        {
                            app.maybe_auto_download_media(
                                active_account_id,
                                chat_jid.clone(),
                                wid.to_owned(),
                                spec.clone(),
                                m.outgoing,
                                m.sender_jid.clone(),
                            );
                        }
                    }
                }
            }
        }
    }

    Frame::new()
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
            ui.horizontal(|ui| {
                if is_mobile {
                    if icon_button(ui, palette, Icon::ArrowLeft, 40.0, false, "Back to chat")
                        .clicked()
                    {
                        close_panel = true;
                    }
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new(if chat.is_group {
                        "Group Info"
                    } else {
                        "Contact Info"
                    })
                    .size(if is_mobile { 18.5 } else { 15.0 })
                    .strong()
                    .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !is_mobile
                        && icon_button(ui, palette, Icon::Close, 26.0, false, "Close info").clicked()
                    {
                        close_panel = true;
                    }
                    if icon_button(
                        ui,
                        palette,
                        Icon::Refresh,
                        if is_mobile { 36.0 } else { 26.0 },
                        false,
                        "Refresh contact info",
                    )
                    .clicked()
                    {
                        refresh = true;
                    }
                });
            });

            ui.add_space(12.0);
            ScrollArea::vertical()
                .id_salt(("contact-info-scroll", chat.id))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let (av_r, _) = ui.allocate_exact_size(vec2(82.0, 82.0), Sense::hover());
                        if let Some(tex) = avatar_tex {
                            ui.painter().image(
                                tex.id(),
                                av_r,
                                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            paint_avatar(
                                ui.painter(),
                                av_r.center(),
                                40.0,
                                chat.avatar_seed,
                                &chat.initials,
                                false,
                            );
                        }
                        ui.add_space(8.0);
                        render_singleline_emoji_strong(
                            ui,
                            chat.display_name(),
                            16.5,
                            palette.text,
                            (ui.available_width() - 16.0).max(120.0),
                        );
                        if chat.nickname.as_deref().is_some_and(|n| !n.trim().is_empty()) {
                            ui.label(
                                RichText::new(format!("Original: {}", chat.name))
                                    .size(11.0)
                                    .color(palette.dim),
                            );
                        }
                        if !chat.is_group && !chat.phone.is_empty() {
                            ui.label(
                                RichText::new(&chat.phone)
                                    .size(12.5)
                                    .color(palette.secondary),
                            );
                        }
                        if chat.is_business {
                            Frame::new()
                                .fill(palette.accent_dim)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Business Account")
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                });
                        }
                        if let Some(pres) = &chat.presence_text {
                            ui.label(
                                RichText::new(pres)
                                    .size(11.5)
                                    .color(if pres == "online" {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    }),
                            );
                        }
                    });

                    ui.add_space(14.0);

                    if !chat.is_group {
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("About").size(11.0).color(palette.dim));
                                ui.add_space(2.0);
                                let mut bio_links = Vec::new();
                                render_formatted_body(
                                    ui,
                                    palette,
                                    chat.about
                                        .as_deref()
                                        .unwrap_or("No about status available"),
                                    12.5,
                                    &mut bio_links,
                                );
                            });
                    } else {
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let resolved_members = app.resolve_group_participants(chat);
                                let title = match chat.participant_count {
                                    Some(n) => format!("Participants ({n})"),
                                    None if !resolved_members.is_empty() => {
                                        format!("Participants ({})", resolved_members.len())
                                    }
                                    None => "Participants".to_owned(),
                                };
                                ui.label(RichText::new(title).size(11.5).strong().color(palette.accent));
                                ui.add_space(6.0);
                                if resolved_members.is_empty() {
                                    ui.label(
                                        RichText::new("Click Refresh above to load member list")
                                            .size(11.5)
                                            .color(palette.dim),
                                    );
                                } else {
                                    for (member_name, phone_sub, is_admin) in resolved_members {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.horizontal(|ui| {
                                                    render_singleline_emoji_strong(
                                                        ui,
                                                        &member_name,
                                                        12.2,
                                                        palette.text,
                                                        (ui.available_width() - 60.0).max(100.0),
                                                    );
                                                    if is_admin {
                                                        Frame::new()
                                                            .fill(palette.accent_dim)
                                                            .corner_radius(CornerRadius::same(4))
                                                            .inner_margin(Margin::symmetric(5, 1))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new("Admin")
                                                                        .size(9.5)
                                                                        .strong()
                                                                        .color(palette.accent),
                                                                );
                                                            });
                                                    }
                                                });
                                                if let Some(ph) = phone_sub {
                                                    ui.label(
                                                        RichText::new(ph)
                                                            .size(10.5)
                                                            .color(palette.dim),
                                                    );
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                    }

                    if chat.is_group {
                        ui.add_space(10.0);
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 5.0;
                                ui.label(
                                    RichText::new("Group Admin Controls")
                                        .size(11.5)
                                        .strong()
                                        .color(palette.accent),
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut app.group_edit_name_input)
                                            .desired_width((ui.available_width() - 68.0).max(90.0))
                                            .hint_text("New group subject…"),
                                    );
                                    if ui.small_button("Rename").clicked()
                                        && !app.group_edit_name_input.trim().is_empty()
                                    {
                                        admin_op = Some(crate::live::GroupAdminOp::SetSubject(
                                            app.group_edit_name_input.trim().to_owned(),
                                        ));
                                        app.group_edit_name_input.clear();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut app.group_edit_desc_input)
                                            .desired_width((ui.available_width() - 58.0).max(90.0))
                                            .hint_text("Group description…"),
                                    );
                                    if ui.small_button("Save").clicked() {
                                        admin_op = Some(crate::live::GroupAdminOp::SetDescription(
                                            app.group_edit_desc_input.trim().to_owned(),
                                        ));
                                        app.group_edit_desc_input.clear();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut app.group_add_member_input)
                                            .desired_width((ui.available_width() - 52.0).max(90.0))
                                            .hint_text("Add phone (e.g. +15551234567)…"),
                                    );
                                    if ui.small_button("Add").clicked()
                                        && !app.group_add_member_input.trim().is_empty()
                                    {
                                        admin_op = Some(crate::live::GroupAdminOp::AddParticipant(
                                            app.group_add_member_input.trim().to_owned(),
                                        ));
                                        app.group_add_member_input.clear();
                                    }
                                });
                                if !chat.participant_entries.is_empty() {
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new("Member Roles")
                                            .size(10.5)
                                            .color(palette.dim),
                                    );
                                    for entry in chat.participant_entries.iter().take(12) {
                                        let m_jid = entry
                                            .phone_jid
                                            .as_deref()
                                            .unwrap_or(&entry.jid)
                                            .to_owned();
                                        let label = entry
                                            .display_name
                                            .clone()
                                            .unwrap_or_else(|| crate::live::friendly_jid_name(&m_jid));
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(label).size(11.0).color(palette.text),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button(
                                                            RichText::new("Remove")
                                                                .size(10.0)
                                                                .color(palette.danger),
                                                        )
                                                        .clicked()
                                                    {
                                                        admin_op = Some(
                                                            crate::live::GroupAdminOp::RemoveParticipant(
                                                                m_jid.clone(),
                                                            ),
                                                        );
                                                    }
                                                    let role_lbl = if entry.is_admin {
                                                        "Demote"
                                                    } else {
                                                        "Make Admin"
                                                    };
                                                    if ui
                                                        .small_button(RichText::new(role_lbl).size(10.0))
                                                        .clicked()
                                                    {
                                                        admin_op = Some(if entry.is_admin {
                                                            crate::live::GroupAdminOp::DemoteParticipant(m_jid.clone())
                                                        } else {
                                                            crate::live::GroupAdminOp::PromoteParticipant(m_jid.clone())
                                                        });
                                                    }
                                                },
                                            );
                                        });
                                    }
                                }
                                ui.add_space(4.0);
                                let leave_confirm_id =
                                    ui.scope_id().with(("confirm-leave-group", chat.id));
                                let mut confirm_leave: bool = ui
                                    .ctx()
                                    .data(|d| d.get_temp(leave_confirm_id))
                                    .unwrap_or(false);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.small_button("Copy Invite Link").clicked() {
                                        admin_op = Some(crate::live::GroupAdminOp::FetchInviteLink);
                                    }
                                    if !confirm_leave {
                                        if ui
                                            .small_button(
                                                RichText::new("Leave Group").color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            confirm_leave = true;
                                        }
                                    } else {
                                        if ui
                                            .small_button(
                                                RichText::new("Confirm Leave?")
                                                    .strong()
                                                    .color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            confirm_leave = false;
                                            admin_op = Some(crate::live::GroupAdminOp::LeaveGroup);
                                        }
                                        if ui.small_button("Cancel").clicked() {
                                            confirm_leave = false;
                                        }
                                    }
                                });
                                ui.ctx()
                                    .data_mut(|d| d.insert_temp(leave_confirm_id, confirm_leave));
                            });
                    }

                    ui.add_space(10.0);

                    // Shared Media, Files & Links Drawer
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                TextEdit::singleline(&mut app.contact_info_gallery_query)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Filter media, files & links…"),
                            );
                            ui.add_space(6.0);
                            let gq = app.contact_info_gallery_query.trim().to_lowercase();
                            let filtered_media: Vec<_> = shared_media
                                .iter()
                                .filter(|(_, p, is_vid)| {
                                    gq.is_empty()
                                        || p.as_deref()
                                            .is_some_and(|s| s.to_lowercase().contains(&gq))
                                        || (*is_vid && ("video".contains(&gq) || "mp4".contains(&gq)))
                                        || (!*is_vid && ("photo".contains(&gq) || "image".contains(&gq)))
                                })
                                .collect();
                            let filtered_files: Vec<_> = shared_files
                                .iter()
                                .filter(|(_, _, _, fname, meta, _, _, _, _)| {
                                    gq.is_empty()
                                        || fname.to_lowercase().contains(&gq)
                                        || meta.to_lowercase().contains(&gq)
                                })
                                .collect();
                            let filtered_links: Vec<_> = shared_links
                                .iter()
                                .filter(|(url, sender, _)| {
                                    gq.is_empty()
                                        || url.to_lowercase().contains(&gq)
                                        || sender.to_lowercase().contains(&gq)
                                })
                                .collect();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let tabs = [
                                    (0u8, format!("Media ({})", filtered_media.len())),
                                    (1u8, format!("Files ({})", filtered_files.len())),
                                    (2u8, format!("Links ({})", filtered_links.len())),
                                ];
                                for (idx, label) in tabs {
                                    let active = app.contact_info_tab == idx;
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
                                                palette.panel
                                            })
                                            .corner_radius(CornerRadius::same(7)),
                                        )
                                        .clicked()
                                    {
                                        app.contact_info_tab = idx;
                                    }
                                }
                            });

                            ui.add_space(8.0);
                            match app.contact_info_tab {
                                0 => {
                                    if filtered_media.is_empty() {
                                        ui.label(
                                            RichText::new("No shared photos or videos yet")
                                                .size(11.5)
                                                .color(palette.dim),
                                        );
                                    } else {
                                        let cols = 3usize;
                                        let gap = 5.0;
                                        let cell = ((ui.available_width() - gap * (cols as f32 - 1.0))
                                            / cols as f32)
                                            .min(120.0)
                                            .max(48.0);
                                        for chunk in filtered_media.iter().take(24).copied().collect::<Vec<_>>().chunks(cols) {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = gap;
                                                for (mid, _, is_vid) in chunk.iter().copied() {
                                                    let mid = *mid;
                                                    let is_vid = *is_vid;
                                                    let (r, resp) = ui.allocate_exact_size(
                                                        vec2(cell, cell),
                                                        Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        r,
                                                        CornerRadius::same(7),
                                                        palette.panel,
                                                    );
                                                    if let Some(tex) = thumb_map.get(&mid) {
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
                                                            r,
                                                            uv,
                                                            Color32::WHITE,
                                                        );
                                                    } else {
                                                        paint_icon(
                                                            ui.painter(),
                                                            r.shrink(cell * 0.3),
                                                            if is_vid { Icon::Play } else { Icon::FileDoc },
                                                            palette.secondary,
                                                        );
                                                    }
                                                    if is_vid {
                                                        ui.painter().circle_filled(
                                                            r.center(),
                                                            13.0,
                                                            Color32::from_rgba_unmultiplied(0, 0, 0, 155),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            egui::Rect::from_center_size(
                                                                r.center() + vec2(1.0, 0.0),
                                                                vec2(12.0, 12.0),
                                                            ),
                                                            Icon::Play,
                                                            Color32::WHITE,
                                                        );
                                                    }
                                                    if resp.hovered() {
                                                        ui.ctx().set_cursor_icon(
                                                            egui::CursorIcon::PointingHand,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            r,
                                                            CornerRadius::same(7),
                                                            Stroke::new(1.5, palette.accent),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                    }
                                                    if resp.clicked() {
                                                        open_media_id = Some(mid);
                                                    }
                                                }
                                            });
                                            ui.add_space(gap);
                                        }
                                    }
                                }
                                1 => {
                                    if filtered_files.is_empty() {
                                        ui.label(
                                            RichText::new("No shared documents yet")
                                                .size(11.5)
                                                .color(palette.dim),
                                        );
                                    } else {
                                        for (wa_id, spec, path, fname, meta, bytes, ts, outgoing, sender_jid) in
                                            filtered_files.iter().take(20)
                                        {
                                            let row_resp = Frame::new()
                                                .fill(palette.panel)
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        let (ir, _) = ui.allocate_exact_size(
                                                            vec2(20.0, 20.0),
                                                            Sense::hover(),
                                                        );
                                                        paint_icon(
                                                            ui.painter(),
                                                            ir.shrink(2.0),
                                                            Icon::FileDoc,
                                                            palette.accent,
                                                        );
                                                        ui.vertical(|ui| {
                                                            ui.set_max_width(
                                                                (ui.available_width() - 6.0).max(60.0),
                                                            );
                                                            ui.spacing_mut().item_spacing.y = 1.0;
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(fname)
                                                                        .size(11.8)
                                                                        .strong()
                                                                        .color(palette.text),
                                                                )
                                                                .wrap(),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{meta} · {ts}"
                                                                ))
                                                                .size(10.2)
                                                                .color(palette.dim),
                                                            );
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if row_resp.hovered() {
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            if row_resp.clicked() {
                                                open_doc = Some((
                                                    wa_id.clone(),
                                                    spec.clone(),
                                                    path.clone(),
                                                    fname.clone(),
                                                    *bytes,
                                                    *outgoing,
                                                    sender_jid.clone(),
                                                ));
                                            }
                                            ui.add_space(4.0);
                                        }
                                    }
                                }
                                _ => {
                                    if filtered_links.is_empty() {
                                        ui.label(
                                            RichText::new("No shared links yet")
                                                .size(11.5)
                                                .color(palette.dim),
                                        );
                                    } else {
                                        for (url, sender, ts) in filtered_links.iter().take(25) {
                                            let short_url: String = if url.chars().count() > 34 {
                                                format!("{}…", url.chars().take(33).collect::<String>())
                                            } else {
                                                url.clone()
                                            };
                                            let mut copied = false;
                                            let mut open_clicked = false;
                                            Frame::new()
                                                .fill(palette.panel)
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        let text_resp = ui
                                                            .vertical(|ui| {
                                                                ui.set_max_width(
                                                                    (ui.available_width() - 52.0)
                                                                        .max(70.0),
                                                                );
                                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                                ui.label(
                                                                    RichText::new(short_url)
                                                                        .size(11.5)
                                                                        .underline()
                                                                        .color(palette.link),
                                                                );
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{sender} · {ts}"
                                                                    ))
                                                                    .size(10.2)
                                                                    .color(palette.dim),
                                                                );
                                                            })
                                                            .response
                                                            .interact(Sense::click())
                                                            .on_hover_text(url);
                                                        if text_resp.hovered() {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        }
                                                        if text_resp.clicked() {
                                                            open_clicked = true;
                                                        }
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui
                                                                    .add(
                                                                        egui::Button::new(
                                                                            RichText::new("Copy")
                                                                                .size(10.5)
                                                                                .color(palette.secondary),
                                                                        )
                                                                        .fill(palette.surface)
                                                                        .corner_radius(
                                                                            CornerRadius::same(6),
                                                                        ),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    copied = true;
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            if copied {
                                                crate::android_bridge::copy_to_clipboard(url);
                                                ui.ctx().copy_text(url.clone());
                                            } else if open_clicked {
                                                open_url = Some(url.clone());
                                            }
                                            ui.add_space(4.0);
                                        }
                                    }
                                }
                            }
                        });

                    ui.add_space(10.0);

                    // Custom Local Nickname / Alias
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Custom Nickname")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.add_space(4.0);
                            let nick_id = ui.scope_id().with(("chat-nick-buf", chat.id));
                            let (mut synced_chat_id, mut nick_buf): (u64, String) =
                                ui.ctx().data(|d| d.get_temp(nick_id)).unwrap_or_else(|| {
                                    (chat.id, chat.nickname.clone().unwrap_or_default())
                                });
                            if synced_chat_id != chat.id {
                                nick_buf = chat.nickname.clone().unwrap_or_default();
                                synced_chat_id = chat.id;
                            }
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut nick_buf)
                                        .desired_width((ui.available_width() - 96.0).max(80.0))
                                        .hint_text("Local alias (saved on device)…"),
                                );
                                if ui.small_button("Save").clicked() {
                                    update_nickname = Some(Some(nick_buf.clone()));
                                }
                                if chat.nickname.is_some() && ui.small_button("Reset").clicked() {
                                    nick_buf.clear();
                                    update_nickname = Some(None);
                                }
                            });
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(nick_id, (synced_chat_id, nick_buf)));
                        });

                    ui.add_space(10.0);

                    // Private Contact / Group Notes
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Private Notes")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.add_space(4.0);
                            if ui
                                .add(
                                    TextEdit::multiline(&mut notes_buf)
                                        .desired_rows(2)
                                        .desired_width(ui.available_width())
                                        .hint_text("Add personal notes, reminders, or details…"),
                                )
                                .changed()
                            {
                                notes_changed = true;
                            }
                        });

                    ui.add_space(10.0);

                    // Chat Activity & Insights
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Chat Insights & Stats")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{total_msgs} messages ({sent_msgs} sent · {recv_msgs} received)"
                                ))
                                .size(11.5)
                                .color(palette.text),
                            );
                            if total_msgs > 0 {
                                ui.add_space(3.0);
                                let sent_frac = (sent_msgs as f32 / total_msgs as f32).clamp(0.0, 1.0);
                                let (bar_r, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 5.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(bar_r, CornerRadius::same(2), palette.panel);
                                if sent_frac > 0.0 {
                                    let sr = egui::Rect::from_min_size(
                                        bar_r.min,
                                        vec2(bar_r.width() * sent_frac, bar_r.height()),
                                    );
                                    ui.painter().rect_filled(sr, CornerRadius::same(2), palette.accent);
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} media · {} voice · {} files · {} links",
                                    analytics.media,
                                    analytics.voice,
                                    analytics.files,
                                    analytics.links,
                                ))
                                .size(11.0)
                                .color(palette.secondary),
                            );
                            if let Some(h) = analytics.peak_hour {
                                ui.label(
                                    RichText::new(format!("Peak hour: {:02}:00–{:02}:59", h, h))
                                        .size(10.8)
                                        .color(palette.dim),
                                );
                            }
                            if !analytics.top_emojis.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new("Top emojis:").size(10.8).color(palette.dim),
                                    );
                                    for (em, cnt) in &analytics.top_emojis {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            let (er, _) = ui.allocate_exact_size(
                                                vec2(16.0, 16.0),
                                                Sense::hover(),
                                            );
                                            if !crate::emoji::paint_emoji_cluster(
                                                ui.painter(),
                                                ui.ctx(),
                                                em,
                                                er,
                                            ) {
                                                ui.painter().text(
                                                    er.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    em,
                                                    FontId::proportional(13.0),
                                                    palette.text,
                                                );
                                            }
                                            ui.label(
                                                RichText::new(format!("×{cnt}"))
                                                    .size(10.2)
                                                    .color(palette.secondary),
                                            );
                                        });
                                    }
                                });
                            }
                            if chat.is_group && !top_senders.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Top contributors")
                                        .size(10.5)
                                        .color(palette.dim),
                                );
                                ui.add_space(3.0);
                                let top_max = top_senders[0].1.max(1) as f32;
                                for (sname, cnt) in top_senders {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(sname)
                                                .size(11.0)
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(cnt.to_string())
                                                        .size(10.5)
                                                        .color(palette.secondary),
                                                );
                                            },
                                        );
                                    });
                                    let frac = (*cnt as f32 / top_max).clamp(0.08, 1.0);
                                    let (br, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 4.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        br,
                                        CornerRadius::same(2),
                                        palette.panel,
                                    );
                                    let fill_r = egui::Rect::from_min_size(
                                        br.min,
                                        vec2(br.width() * frac, br.height()),
                                    );
                                    ui.painter().rect_filled(
                                        fill_r,
                                        CornerRadius::same(2),
                                        palette.accent,
                                    );
                                    ui.add_space(3.0);
                                }
                            }
                        });

                    ui.add_space(10.0);
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 6.0;
                            if chat.wa_jid.is_some()
                                && ui.button("Sync all message history from phone").clicked()
                            {
                                sync_history = true;
                            }
                            if ui
                                .button(if chat.pinned {
                                    "Unpin conversation"
                                } else {
                                    "Pin conversation"
                                })
                                .clicked()
                            {
                                toggle_pin = true;
                            }
                            if chat.muted {
                                if ui.button("Unmute notifications").clicked() {
                                    mute_req = Some((false, None));
                                }
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new("Mute:")
                                            .size(11.5)
                                            .color(palette.secondary),
                                    );
                                    for (lbl, dur) in [
                                        ("1h", Some(3600i64)),
                                        ("8h", Some(8 * 3600)),
                                        ("1w", Some(7 * 24 * 3600)),
                                        ("Always", None),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            mute_req = Some((true, dur));
                                        }
                                    }
                                });
                            }
                            if ui
                                .button(if chat.favorite {
                                    "Remove from favorites"
                                } else {
                                    "Add to favorites"
                                })
                                .clicked()
                            {
                                toggle_fav = true;
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if ui.small_button("Choose Wallpaper…").clicked() {
                                    pick_wp = true;
                                }
                                if chat.custom_wallpaper_path.is_some()
                                    && ui.small_button("Reset Wallpaper").clicked()
                                {
                                    clear_wp = true;
                                }
                            });
                            ui.add_space(4.0);
                            if chat.is_group {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new("Disappearing:")
                                            .size(11.5)
                                            .color(palette.secondary),
                                    );
                                    for (lbl, secs) in [
                                        ("Off", 0u32),
                                        ("24h", 86_400),
                                        ("7d", 604_800),
                                        ("90d", 7_776_000),
                                    ] {
                                        let active = chat.disappearing_secs == secs;
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(lbl).size(10.5).color(
                                                    if active {
                                                        palette.on_accent
                                                    } else {
                                                        palette.text
                                                    },
                                                ))
                                                .fill(if active {
                                                    palette.accent
                                                } else {
                                                    palette.panel
                                                })
                                                .corner_radius(CornerRadius::same(6)),
                                            )
                                            .clicked()
                                        {
                                            set_disappearing = Some(secs);
                                        }
                                    }
                                });
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(
                                    RichText::new("Read ticks:")
                                        .size(11.5)
                                        .color(palette.secondary),
                                );
                                use crate::model::ReadReceiptMode;
                                for mode in [
                                    ReadReceiptMode::Default,
                                    ReadReceiptMode::AlwaysSend,
                                    ReadReceiptMode::NeverSend,
                                ] {
                                    let active = chat.read_receipt_mode == mode;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(mode.label()).size(10.5).color(
                                                    if active {
                                                        palette.on_accent
                                                    } else {
                                                        palette.text
                                                    },
                                                ),
                                            )
                                            .fill(if active {
                                                palette.accent
                                            } else {
                                                palette.panel
                                            })
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        set_receipt_mode = Some(mode);
                                    }
                                }
                            });
                            if !chat.read_receipt_mode.should_send(app.settings.send_read_receipts) {
                                ui.label(
                                    RichText::new("Stealth read: they only see gray ticks when you read here, while you still see their colored ticks when they read yours. (Opening on your phone's WhatsApp app still uses your phone's setting.)")
                                        .size(10.2)
                                        .color(palette.dim),
                                );
                            }
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(
                                    RichText::new("Sound:")
                                        .size(11.5)
                                        .color(palette.secondary),
                                );
                                use crate::model::NotificationTone;
                                for (lbl, tone_opt) in [
                                    ("Acct", None),
                                    ("Default", Some(NotificationTone::Default)),
                                    ("Chime", Some(NotificationTone::Chime)),
                                    ("Ping", Some(NotificationTone::Ping)),
                                    ("Soft", Some(NotificationTone::Soft)),
                                    ("Silent", Some(NotificationTone::Silent)),
                                ] {
                                    let active = chat.notify_sound == tone_opt;
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(lbl).size(10.5).color(
                                                if active {
                                                    palette.on_accent
                                                } else {
                                                    palette.text
                                                },
                                            ))
                                            .fill(if active {
                                                palette.accent
                                            } else {
                                                palette.panel
                                            })
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .clicked()
                                    {
                                        set_notify_sound = Some(tone_opt);
                                    }
                                }
                            });
                        });
                });
        });

    if notes_changed {
        let cid = chat.id;
        if let Some(c) = app
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
        {
            c.notes = notes_buf;
            app.dirty = true;
        }
    }
    if close_panel {
        app.contact_info_open = false;
    }
    if let Some(nick_opt) = update_nickname {
        app.set_chat_nickname(chat.id, nick_opt);
        app.push_toast("Nickname Updated", "Local chat alias saved.", "Chat Info");
    }
    if let Some((should_mute, dur)) = mute_req {
        if should_mute {
            app.mute_chat_for(chat.id, dur);
        } else {
            app.unmute_chat(chat.id);
        }
    }
    if let Some(mid) = open_media_id {
        app.open_media_lightbox(chat.id, mid);
    }
    if let Some((wa_id_opt, spec_opt, cached_path, fname, bytes, outgoing, sender_jid)) = open_doc
    {
        if let Some(p) = cached_path
            .as_deref()
            .filter(|p| std::path::Path::new(p).is_file())
        {
            crate::desktop_services::open_local_file(std::path::Path::new(p));
        } else if let (Some(wid), Some(spec)) = (wa_id_opt, spec_opt) {
            app.push_toast(
                "Downloading File",
                format!("Fetching {fname} from WhatsApp…"),
                "Downloads",
            );
            let chat_jid = chat.wa_jid.clone().unwrap_or_default();
            app.request_media_download(
                app.active_account_id,
                chat_jid,
                wid,
                spec,
                true,
                false,
                outgoing,
                sender_jid,
            );
        } else {
            app.record_download(&fname, bytes);
        }
    }
    if let Some(url) = open_url {
        if let Err(err) = app.teams.open_in_system_browser(&url) {
            app.push_toast("Could Not Open Link", err, "Browser");
        }
    }
    if pick_wp {
        app.start_pick_wallpaper(Some(chat.id));
    }
    if clear_wp {
        app.clear_wallpaper(Some(chat.id));
    }
    if refresh {
        app.fetch_active_contact_details();
    }
    if sync_history {
        app.fetch_active_contact_details();
        if chat.is_group {
            app.request_group_history_repair(app.active_account_id, chat.id, true);
        }
        let _ = app.request_chat_older_history(app.active_account_id, chat.id, true, true);
        app.push_toast(
            "Syncing Message History",
            "Requesting full message history from your phone…",
            "Sync",
        );
    }
    if toggle_pin {
        let cid = chat.id;
        if let Some(c) = app
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
        {
            c.pinned = !c.pinned;
            app.dirty = true;
        }
    }
    if toggle_fav {
        let aid = app.active_account_id;
        let cid = chat.id;
        app.toggle_chat_favorite(aid, cid);
    }
    if let Some(secs) = set_disappearing {
        app.set_chat_disappearing(chat.id, secs);
    }
    if let Some(tone_opt) = set_notify_sound {
        let cid = chat.id;
        if let Some(c) = app
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
        {
            c.notify_sound = tone_opt;
            app.dirty = true;
        }
    }
    if let Some(mode) = set_receipt_mode {
        app.set_chat_read_receipt_mode(app.active_account_id, chat.id, mode);
    }
    if let Some(op) = admin_op {
        if let Some(gjid) = chat.wa_jid.clone() {
            app.run_group_admin(app.active_account_id, gjid, op);
        }
    }
}

pub fn show_split_pane(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0, palette.outline_strong),
    );
    let Some((acc_id, chat_id)) = app.split_pane else {
        return;
    };
    let snap = app.accounts.iter().find(|a| a.id == acc_id).and_then(|a| {
        a.chats.iter().find(|c| c.id == chat_id).map(|c| {
            let start = c.messages.len().saturating_sub(45);
            (
                a.name.clone(),
                c.name.clone(),
                c.subtitle.clone(),
                c.messages[start..].to_vec(),
            )
        })
    });
    let Some((acc_name, chat_name, subtitle, msgs)) = snap else {
        app.split_pane = None;
        return;
    };

    egui::Panel::top("split-pane-header")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 8)),
        )
        .show(ui, |ui| {
            let hr = ui.max_rect();
            ui.painter().line_segment(
                [hr.left_bottom(), hr.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    render_singleline_emoji_strong(
                        ui,
                        &chat_name,
                        13.5,
                        palette.text,
                        (ui.available_width() - 96.0).max(100.0),
                    );
                    ui.label(
                        RichText::new(format!("{acc_name} · {subtitle}"))
                            .size(10.5)
                            .color(palette.secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, palette, Icon::Close, 26.0, false, "Close split pane")
                        .clicked()
                    {
                        app.split_pane = None;
                    }
                    if ui
                        .small_button(RichText::new("Focus").size(11.0).color(palette.accent))
                        .on_hover_text("Open this chat in main pane")
                        .clicked()
                    {
                        app.jump_to_account_chat(acc_id, Some(chat_id));
                    }
                });
            });
        });

    egui::Panel::bottom("split-pane-composer")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(10, 8)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    TextEdit::singleline(&mut app.split_pane_draft)
                        .desired_width((ui.available_width() - 42.0).max(90.0))
                        .hint_text(format!("Reply to {chat_name}…")),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if icon_button(ui, palette, Icon::Send, 28.0, true, "Send").clicked() || enter {
                    app.send_split_pane_message();
                }
            });
        });

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.chat)
                .inner_margin(Margin::symmetric(10, 8)),
        )
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(("split-pane-msgs", acc_id, chat_id))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for m in &msgs {
                        let align = if m.outgoing {
                            egui::Align::Max
                        } else {
                            egui::Align::Min
                        };
                        ui.with_layout(egui::Layout::top_down(align), |ui| {
                            Frame::new()
                                .fill(if m.outgoing {
                                    palette.bubble_out
                                } else {
                                    palette.bubble_in
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if m.outgoing {
                                        palette.bubble_out_border
                                    } else {
                                        palette.bubble_in_border
                                    },
                                ))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(9, 6))
                                .show(ui, |ui| {
                                    ui.set_max_width((ui.available_width() * 0.85).max(160.0));
                                    if !m.outgoing {
                                        render_singleline_emoji_strong(
                                            ui,
                                            &m.sender,
                                            10.5,
                                            palette.accent,
                                            (ui.available_width() * 0.85 - 12.0).max(100.0),
                                        );
                                    }
                                    let text = if !m.body.trim().is_empty() {
                                        m.body.clone()
                                    } else if let Some(cap) = &m.media_caption {
                                        cap.clone()
                                    } else if m.voice_note.is_some() {
                                        "Voice message".to_owned()
                                    } else {
                                        "[Media]".to_owned()
                                    };
                                    render_formatted_body(
                                        ui,
                                        palette,
                                        &text,
                                        12.2,
                                        &mut Vec::new(),
                                    );
                                    ui.label(
                                        RichText::new(&m.timestamp).size(9.5).color(palette.dim),
                                    );
                                });
                        });
                        ui.add_space(4.0);
                    }
                });
        });
}

fn tomorrow_at_9am_secs() -> i64 {
    use chrono::{Duration, Local, NaiveTime, TimeZone};
    let tomorrow = Local::now().date_naive() + Duration::days(1);
    let dt = tomorrow.and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default());
    Local
        .from_local_datetime(&dt)
        .single()
        .map(|d| d.timestamp())
        .unwrap_or_else(|| chrono::Utc::now().timestamp() + 12 * 3600)
}

fn parse_custom_hhmm_secs(raw: &str) -> Option<i64> {
    use chrono::{Duration, Local, NaiveTime, TimeZone};
    let (h, m) = raw.trim().split_once(':')?;
    let hh: u32 = h.trim().parse().ok()?;
    let mm: u32 = m.trim().parse().ok()?;
    let t = NaiveTime::from_hms_opt(hh, mm, 0)?;
    let now = Local::now();
    let mut date = now.date_naive();
    let mut candidate = Local.from_local_datetime(&date.and_time(t)).single()?;
    if candidate.timestamp() <= now.timestamp() + 30 {
        date += Duration::days(1);
        candidate = Local.from_local_datetime(&date.and_time(t)).single()?;
    }
    Some(candidate.timestamp())
}

fn char_idx_to_utf16(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).map(|c| c.len_utf16()).sum()
}

fn byte_idx_from_char_idx(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '’')
}

fn select_word_char_range(text: &str, cursor_char_idx: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let idx = cursor_char_idx.min(chars.len());
    let probe = if idx < chars.len() && is_word_char(chars[idx]) {
        Some(idx)
    } else if idx > 0 && is_word_char(chars[idx - 1]) {
        Some(idx - 1)
    } else {
        None
    };
    let Some(anchor) = probe else {
        return (idx, idx);
    };
    let mut start = anchor;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < chars.len() && is_word_char(chars[end]) {
        end += 1;
    }
    (start, end)
}

fn render_composer_text_edit(
    ui: &mut Ui,
    app: &mut ObsidianApp,
    chat_id: u64,
    palette: &Palette,
    input_w: f32,
    is_mobile: bool,
    at_mention_state: &Option<(usize, Vec<String>)>,
) -> (bool, bool) {
    let enter_to_send = app.settings.enter_to_send;
    let editing_none = app.editing_message_id.is_none();
    let mut send_now = false;
    let mut edit_last_sent_req = false;
    let mut long_press = app.composer_long_press;
    let mut action_bar_open = app.composer_action_bar_open;
    let mut toast_copied = false;

    if cfg!(target_os = "android") {
        let composer_hint = if app.pending_attachment.is_some() {
            "Add a caption…"
        } else {
            "Message"
        };
        let font_sz = 15.5_f32;
        let sy = crate::android_bridge::android_window_scale_y(ui.ctx().pixels_per_point());
        let draft_snapshot = app
            .active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
            .map(|c| c.draft.clone())
            .unwrap_or_default();
        let height_dp = if draft_snapshot.is_empty() || app.native_composer_height_px <= 0 {
            38.0
        } else {
            (app.native_composer_height_px as f32 / sy).clamp(38.0, 112.0)
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(input_w, height_dp), Sense::click());
        if crate::android_bridge::take_native_composer_send() == Some(chat_id) {
            send_now = true;
        }
        if resp.clicked() {
            app.native_composer_focus_gen = app.native_composer_focus_gen.wrapping_add(1);
        }
        let modal_or_overlay_open = ui.ctx().egui_wants_keyboard_input()
            || app.locked
            || app.contact_info_open
            || app.quick_switcher_open
            || app.starred_view_open
            || app.unified_inbox_open
            || app.attachment_preview_open
            || app.shortcuts_open
            || app.downloads_open
            || app.phone_dialog.open
            || app.account_form.open
            || app.link_modal_account_id.is_some()
            || app.message_info_target.is_some()
            || app.forward_target.is_some()
            || app.lightbox_image.is_some()
            || app.floating_monitor_open
            || app.poll_modal_open
            || app.location_modal_open
            || app.new_group_modal_open
            || app.status_modal_open
            || app.scheduled_modal_open
            || app.pending_encrypted_backup_path.is_some()
            || app.pending_incoming_share.is_some()
            || app.mobile_msg_sheet.is_some()
            || app.mobile_chat_sheet.is_some()
            || egui::Popup::is_any_open(ui.ctx());
        if modal_or_overlay_open {
            let display_txt = if draft_snapshot.is_empty() {
                composer_hint
            } else {
                draft_snapshot.as_str()
            };
            let display_col = if draft_snapshot.is_empty() {
                palette.dim
            } else {
                palette.text
            };
            let galley = ui.painter().layout(
                display_txt.to_owned(),
                FontId::proportional(font_sz),
                display_col,
                (rect.width() - 8.0).max(40.0),
            );
            let ty = rect.center().y - galley.size().y * 0.5;
            ui.painter()
                .galley(pos2(rect.left() + 4.0, ty), galley, display_col);
        }
        app.desired_native_composer = Some(crate::app::DesiredNativeComposer {
            chat_id,
            rect,
            hint: composer_hint.to_owned(),
            font_size_dp: font_sz,
            text_argb: crate::android_bridge::color32_to_argb(palette.text),
            hint_argb: crate::android_bridge::color32_to_argb(palette.dim),
            accent_argb: crate::android_bridge::color32_to_argb(palette.accent),
            enter_to_send,
        });
        return (send_now, false);
    }

    if let Some(c) = app
        .active_account_mut()
        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
    {
        let was_empty_before = c.draft.is_empty();
        let enter_pressed =
            enter_to_send && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        let tab_pressed =
            !cfg!(target_os = "android") && ui.input(|i| i.key_pressed(egui::Key::Tab));
        let up_pressed = ui.input(|i| i.key_pressed(egui::Key::ArrowUp));
        let font_sz = if is_mobile { 15.5 } else { 13.5 };
        let hint = if is_mobile {
            "Message"
        } else {
            "Type a message (or / for snippets)"
        };
        let output = TextEdit::multiline(&mut c.draft)
            .frame(Frame::NONE)
            .font(FontId::proportional(font_sz))
            .desired_rows(1)
            .desired_width(input_w)
            .return_key(Some(egui::KeyboardShortcut::new(
                if enter_to_send {
                    egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::NONE
                },
                egui::Key::Enter,
            )))
            .hint_text(RichText::new(hint).size(font_sz).color(palette.dim))
            .show(ui);
        let resp = output.response;
        let cur_range = output
            .cursor_range
            .or_else(|| output.state.cursor.char_range());
        let (mut sel_start_c, mut sel_end_c): (usize, usize) = cur_range
            .map(|cr| (cr.secondary.index.into(), cr.primary.index.into()))
            .unwrap_or_else(|| {
                let end = c.draft.chars().count();
                (end, end)
            });

        if is_mobile {
            let (any_pressed, primary_down, press_pos) = ui.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.interact_pos(),
                )
            });
            if any_pressed {
                if let Some(pos) = press_pos {
                    if resp.rect.contains(pos) {
                        long_press = Some((std::time::Instant::now(), pos));
                    }
                }
            }
            if let Some((started, orig_pos)) = long_press {
                if primary_down {
                    if let Some(pos) = press_pos {
                        if (pos - orig_pos).length() > 12.0 {
                            long_press = None;
                        } else if started.elapsed() >= std::time::Duration::from_millis(420) {
                            let cc = output.galley.cursor_from_pos(pos - output.galley_pos);
                            let (ws, we) = select_word_char_range(&c.draft, cc.index.into());
                            let mut st = output.state.clone();
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(ws),
                                egui::text::CCursor::new(we),
                            )));
                            st.store(ui.ctx(), resp.id);
                            ui.ctx().memory_mut(|m| m.request_focus(resp.id));
                            sel_start_c = ws;
                            sel_end_c = we;
                            action_bar_open = true;
                            long_press = None;
                            crate::android_bridge::sync_ime_selection(
                                &c.draft,
                                char_idx_to_utf16(&c.draft, ws),
                                char_idx_to_utf16(&c.draft, we),
                            );
                        } else {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(60));
                        }
                    }
                } else {
                    long_press = None;
                }
            }
            if resp.double_clicked() && resp.has_focus() {
                action_bar_open = true;
            }
            if resp.changed() {
                action_bar_open = false;
            }
        }

        let sel_u16_a = char_idx_to_utf16(&c.draft, sel_start_c);
        let sel_u16_b = char_idx_to_utf16(&c.draft, sel_end_c);
        if resp.gained_focus() {
            crate::android_bridge::sync_ime_selection(&c.draft, sel_u16_a, sel_u16_b);
        } else if resp.has_focus()
            && (resp.clicked()
                || resp.double_clicked()
                || resp.triple_clicked()
                || resp.drag_stopped())
        {
            crate::android_bridge::sync_ime_selection(&c.draft, sel_u16_a, sel_u16_b);
            if resp.clicked() {
                crate::android_bridge::ensure_keyboard_visible();
            }
        }

        let sel_min_c = sel_start_c.min(sel_end_c);
        let sel_max_c = sel_start_c.max(sel_end_c);
        let has_selection = sel_max_c > sel_min_c;
        if is_mobile && resp.has_focus() && (has_selection || action_bar_open) {
            let screen = ui.ctx().content_rect();
            let bar_x = (resp.rect.center().x - 140.0)
                .clamp(screen.left() + 8.0, (screen.right() - 288.0).max(8.0));
            let bar_y = (resp.rect.top() - 44.0).max(screen.top() + 8.0);
            let total_chars = c.draft.chars().count();
            let mut next_bar_sel: Option<egui::text::CCursorRange> = None;
            let mut bar_acted = false;
            egui::Area::new(egui::Id::unique(("composer_sel_bar", chat_id)))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(bar_x, bar_y))
                .show(ui.ctx(), |ui| {
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let bar_btn = |ui: &mut Ui, label: &str| {
                                    ui.add(
                                        egui::Button::new(
                                            RichText::new(label).size(12.5).color(palette.text),
                                        )
                                        .fill(palette.panel)
                                        .corner_radius(CornerRadius::same(12))
                                        .min_size(vec2(0.0, 28.0)),
                                    )
                                    .clicked()
                                };
                                if has_selection && bar_btn(ui, "Cut") {
                                    let ba = byte_idx_from_char_idx(&c.draft, sel_min_c);
                                    let bb = byte_idx_from_char_idx(&c.draft, sel_max_c);
                                    let cut_txt = c.draft[ba..bb].to_owned();
                                    crate::android_bridge::copy_to_clipboard(&cut_txt);
                                    ui.ctx().copy_text(cut_txt);
                                    c.draft.replace_range(ba..bb, "");
                                    next_bar_sel = Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(sel_min_c),
                                    ));
                                    bar_acted = true;
                                    let u16p = char_idx_to_utf16(&c.draft, sel_min_c);
                                    crate::android_bridge::sync_ime_selection(&c.draft, u16p, u16p);
                                    action_bar_open = false;
                                }
                                if has_selection && bar_btn(ui, "Copy") {
                                    let ba = byte_idx_from_char_idx(&c.draft, sel_min_c);
                                    let bb = byte_idx_from_char_idx(&c.draft, sel_max_c);
                                    let copy_txt = c.draft[ba..bb].to_owned();
                                    crate::android_bridge::copy_to_clipboard(&copy_txt);
                                    ui.ctx().copy_text(copy_txt);
                                    bar_acted = true;
                                    toast_copied = true;
                                    action_bar_open = false;
                                }
                                if bar_btn(ui, "Paste") {
                                    if let Some(pasted) = crate::desktop_services::read_clipboard_text() {
                                        let ba = byte_idx_from_char_idx(&c.draft, sel_min_c);
                                        let bb = byte_idx_from_char_idx(&c.draft, sel_max_c);
                                        c.draft.replace_range(ba..bb, &pasted);
                                        let new_c = sel_min_c + pasted.chars().count();
                                        next_bar_sel = Some(egui::text::CCursorRange::one(
                                            egui::text::CCursor::new(new_c),
                                        ));
                                        bar_acted = true;
                                        let u16p = char_idx_to_utf16(&c.draft, new_c);
                                        crate::android_bridge::sync_ime_selection(&c.draft, u16p, u16p);
                                    }
                                    action_bar_open = false;
                                }
                                if total_chars > 0
                                    && !(sel_min_c == 0 && sel_max_c == total_chars)
                                    && bar_btn(ui, "Select All")
                                {
                                    next_bar_sel = Some(egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(total_chars),
                                    ));
                                    bar_acted = true;
                                    crate::android_bridge::sync_ime_selection(
                                        &c.draft,
                                        0,
                                        c.draft.encode_utf16().count(),
                                    );
                                    action_bar_open = true;
                                }
                                if bar_btn(ui, "×") {
                                    next_bar_sel = Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(sel_end_c),
                                    ));
                                    bar_acted = true;
                                    let u16p = char_idx_to_utf16(&c.draft, sel_end_c);
                                    crate::android_bridge::sync_ime_selection(&c.draft, u16p, u16p);
                                    action_bar_open = false;
                                }
                            });
                        });
                });
            if let Some(sel) = next_bar_sel {
                let mut st = output.state;
                st.cursor.set_char_range(Some(sel));
                st.store(ui.ctx(), resp.id);
            }
            if bar_acted {
                ui.ctx().memory_mut(|m| m.request_focus(resp.id));
            }
        }

        if resp.has_focus() && was_empty_before && editing_none && up_pressed {
            edit_last_sent_req = true;
        }
        if (resp.has_focus() || resp.lost_focus()) && tab_pressed {
            let trimmed_tab = c.draft.strip_suffix('\t').unwrap_or(&c.draft);
            let mut completed_tab = false;
            if let Some((colon_idx, q)) = crate::emoji::extract_colon_shortcode(trimmed_tab) {
                if let Some(first) = crate::emoji::search_emojis(q, 1).into_iter().next() {
                    if colon_idx <= c.draft.len() && c.draft.is_char_boundary(colon_idx) {
                        c.draft
                            .replace_range(colon_idx.., &format!("{} ", first.emoji));
                        resp.request_focus();
                        completed_tab = true;
                        crate::android_bridge::sync_ime_text(
                            &c.draft,
                            c.draft.encode_utf16().count(),
                        );
                    }
                }
            }
            if !completed_tab {
                if let Some((at_idx, candidates)) = at_mention_state {
                    if let Some(first_name) = candidates.first() {
                        if *at_idx <= c.draft.len() && c.draft.is_char_boundary(*at_idx) {
                            c.draft.replace_range(*at_idx.., &format!("@{first_name} "));
                            resp.request_focus();
                            crate::android_bridge::sync_ime_text(
                                &c.draft,
                                c.draft.encode_utf16().count(),
                            );
                        }
                    }
                }
            }
        }
        if resp.has_focus() && enter_pressed {
            if c.draft.ends_with('\n') {
                c.draft.pop();
            }
            if c.draft.trim().is_empty() {
                crate::android_bridge::sync_ime_text(&c.draft, c.draft.encode_utf16().count());
            }
            action_bar_open = false;
            send_now = true;
        }
    }
    app.composer_long_press = long_press;
    app.composer_action_bar_open = action_bar_open;
    if toast_copied {
        app.push_toast("Copied", "Selected text copied to clipboard.", "Chat");
    }
    (send_now, edit_last_sent_req)
}

#[cfg(test)]
mod bubble_layout_tests {
    use super::*;
    use crate::theme::ThemeMode;

    fn sample_msg(id: u64, sender: &str, outgoing: bool, timestamp: &str, body: &str) -> Message {
        Message {
            id,
            wa_id: None,
            sender: sender.to_owned(),
            sender_jid: None,
            outgoing,
            timestamp_secs: 0,
            timestamp: timestamp.to_owned(),
            date_header: None,
            body: body.to_owned(),
            status: DeliveryStatus::Delivered,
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
            delivered_at: std::collections::HashMap::new(),
            read_at: std::collections::HashMap::new(),
            played_at: std::collections::HashMap::new(),
            direct_delivered_at: None,
            direct_read_at: None,
            direct_played_at: None,
            reactions: Vec::new(),
            voice_transcript: None,
            translated_body: None,
        }
    }

    #[test]
    fn mobile_bubbles_do_not_have_excess_vertical_blank_space() {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|style| {
            style.spacing.interact_size = vec2(36.0, 32.0);
            style.spacing.item_spacing = vec2(7.0, 7.0);
        });
        let palette = Palette::for_theme(ThemeMode::Obsidian, 0.72, true);
        let msgs = [
            sample_msg(1, "Me", true, "10:56", ""),
            sample_msg(2, "Me", true, "15:35", "Hi"),
            sample_msg(
                3,
                "Özgür Ibo",
                false,
                "08:39",
                "Gör gör, güzele bakmak sevaptır",
            ),
        ];

        let mut heights = [0.0_f32; 3];
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(390.0, 640.0))),
            ..Default::default()
        };

        let mut out = ctx.run_ui(raw_input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    let row_spacing = ui.spacing().item_spacing.y;
                    let mut action_download = None;
                    let mut action_load_inline_media = None;
                    let mut action_open_lightbox = None;
                    let mut action_reply = None;
                    let mut action_react = None;
                    let mut action_star = None;
                    let mut action_delete = None;
                    let mut action_edit = None;
                    let mut action_copy = None;
                    let mut action_toggle_voice = None;
                    let mut action_seek_voice = None;
                    let mut action_cycle_speed = false;
                    let mut action_msg_info = None;
                    let mut action_forward = None;
                    let mut action_open_url = None;
                    let mut action_message_phone = None;
                    let mut action_remind = None;
                    let mut action_toggle_select = None;
                    let mut action_pin_msg = None;
                    let mut action_vote_poll = None;
                    let mut action_translate = None;
                    let mut action_transcribe = None;
                    let mut action_open_emoji_react = None;
                    let mut action_open_mobile_sheet = None;

                    for (idx, msg) in msgs.iter().enumerate() {
                        let start_y = ui.cursor().top();
                        let sender_info = if idx == 2 {
                            Some((msg.sender.clone(), palette.accent))
                        } else {
                            None
                        };
                        render_message_row(
                            ui,
                            &palette,
                            msg,
                            None,
                            false,
                            sender_info.as_ref(),
                            idx == 2,
                            None,
                            false,
                            false,
                            296.0,
                            14.0,
                            BubbleStyle::Classic,
                            None,
                            0.0,
                            1.0,
                            &mut action_download,
                            &mut action_load_inline_media,
                            &mut action_open_lightbox,
                            &mut action_reply,
                            &mut action_react,
                            &mut action_star,
                            &mut action_delete,
                            &mut action_edit,
                            &mut action_copy,
                            &mut action_toggle_voice,
                            &mut action_seek_voice,
                            &mut action_cycle_speed,
                            &mut action_msg_info,
                            &mut action_forward,
                            &mut action_open_url,
                            &mut action_message_phone,
                            &mut action_remind,
                            &mut action_toggle_select,
                            &mut action_pin_msg,
                            &mut action_vote_poll,
                            &mut action_translate,
                            &mut action_transcribe,
                            &mut action_open_emoji_react,
                            &mut action_open_mobile_sheet,
                            true,
                            true,
                            false,
                            None,
                            false,
                            false,
                            false,
                            true,
                        );
                        let end_y = ui.cursor().top();
                        heights[idx] = end_y - start_y - row_spacing;
                    }
                });
            });
        });
        out.textures_delta.clear();

        assert!(
            heights[0] <= 36.0,
            "empty top bubble height {} exceeded 36dp (viewport stretch regression)",
            heights[0]
        );
        assert!(
            heights[1] <= 36.0,
            "single-line bubble height {} exceeded 36dp (interact_size blank band regression)",
            heights[1]
        );
        assert!(
            heights[2] <= 58.0,
            "group single-line bubble height {} exceeded 58dp",
            heights[2]
        );
    }

    #[test]
    fn select_word_char_range_handles_english_turkish_and_punctuation() {
        let s = "Merhaba, dünya'ya!";
        assert_eq!(select_word_char_range(s, 3), (0, 7));
        assert_eq!(select_word_char_range(s, 12), (9, 17));
        assert_eq!(select_word_char_range("hi  there", 3), (3, 3));
        assert_eq!(select_word_char_range("hi there", 2), (0, 2));
        let emoji_str = "👋 merhaba";
        assert_eq!(char_idx_to_utf16(emoji_str, 2), 3);
    }

    #[test]
    fn mobile_outgoing_edited_reply_bubbles_never_clip_past_viewport_right() {
        let ctx = egui::Context::default();
        let palette = Palette::for_theme(ThemeMode::Obsidian, 0.72, true);

        let mk_msg = |id: u64, body: &str, edited: bool, reply_preview: Option<&str>| Message {
            id,
            wa_id: None,
            sender: "Me".to_owned(),
            sender_jid: None,
            outgoing: true,
            timestamp_secs: 1_700_000_000 + id as i64,
            timestamp: "21:44".to_owned(),
            date_header: None,
            body: body.to_owned(),
            status: crate::model::DeliveryStatus::Read,
            edited,
            starred: false,
            reply_to: reply_preview.map(|p| crate::model::QuotedReply {
                author: "Ahmet Aksoy".to_owned(),
                preview: p.to_owned(),
                accent_seed: 0,
                wa_id: None,
                participant: None,
            }),
            attachment: None,
            voice_note: None,
            media_caption: None,
            media_path: None,
            media_spec: None,
            location: None,
            contact_card: None,
            poll: None,
            voice_transcript: None,
            translated_body: None,
            delivered_by: Vec::new(),
            read_by: Vec::new(),
            played_by: Vec::new(),
            delivered_at: std::collections::HashMap::new(),
            read_at: std::collections::HashMap::new(),
            played_at: std::collections::HashMap::new(),
            direct_delivered_at: None,
            direct_read_at: None,
            direct_played_at: None,
            reactions: Vec::new(),
        };

        let long_edited = mk_msg(
            1,
            "Evet ama ben de yeni hesapta kisa sureli devam edecegim gibi zaten bir sey olursa 12den yapayim mi",
            true,
            None,
        );
        let reply_pdf = mk_msg(
            2,
            "Tamam gonderdim bunu simdi kontrol eder misin",
            true,
            Some("File: ATK2026000004343 (1) (1).pdf"),
        );
        let short_ok = mk_msg(3, "Olur", false, None);
        let msgs = [long_edited, reply_pdf, short_ok];

        let viewport_w = 413.8_f32;
        let pad_x = 10_i8;
        let inner_avail_w = viewport_w - (pad_x as f32) * 2.0;
        let max_bubble_w = (inner_avail_w * 0.84).min(360.0);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(viewport_w, 720.0),
            )),
            ..Default::default()
        };
        let mut scroll_content_w = 0.0_f32;
        let mut max_shape_x = 0.0_f32;
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ui, |ui| {
                    let scroll_out = ScrollArea::vertical()
                        .id_salt("mobile-clip-regression")
                        .auto_shrink([false, false])
                        .max_width(viewport_w)
                        .show(ui, |ui| {
                            Frame::new()
                                .inner_margin(Margin::symmetric(pad_x, 6))
                                .show(ui, |ui| {
                                    ui.set_min_width(inner_avail_w);
                                    ui.set_max_width(inner_avail_w);
                                    for msg in &msgs {
                                        let mut d1 = None;
                                        let mut d1_inline = None;
                                        let mut d2 = None;
                                        let mut d3 = None;
                                        let mut d4 = None;
                                        let mut d5 = None;
                                        let mut d6 = None;
                                        let mut d7 = None;
                                        let mut d8 = None;
                                        let mut d9 = None;
                                        let mut d10 = None;
                                        let mut d11 = false;
                                        let mut d12 = None;
                                        let mut d13 = None;
                                        let mut d14 = None;
                                        let mut d15 = None;
                                        let mut d16 = None;
                                        let mut d17 = None;
                                        let mut d18 = None;
                                        let mut d19 = None;
                                        let mut d20 = None;
                                        let mut d21 = None;
                                        let mut d22 = None;
                                        let mut d23 = None;
                                        render_message_row(
                                            ui,
                                            &palette,
                                            msg,
                                            None,
                                            false,
                                            None,
                                            false,
                                            None,
                                            false,
                                            false,
                                            max_bubble_w,
                                            14.0,
                                            BubbleStyle::Classic,
                                            None,
                                            0.0,
                                            1.0,
                                            &mut d1,
                                            &mut d1_inline,
                                            &mut d2,
                                            &mut d3,
                                            &mut d4,
                                            &mut d5,
                                            &mut d6,
                                            &mut d7,
                                            &mut d8,
                                            &mut d9,
                                            &mut d10,
                                            &mut d11,
                                            &mut d12,
                                            &mut d13,
                                            &mut d14,
                                            &mut d15,
                                            &mut d16,
                                            &mut d17,
                                            &mut d18,
                                            &mut d19,
                                            &mut d20,
                                            &mut d21,
                                            &mut d22,
                                            &mut d23,
                                            true,
                                            true,
                                            false,
                                            None,
                                            false,
                                            false,
                                            false,
                                            true,
                                        );
                                    }
                                });
                        });
                    scroll_content_w = scroll_out.content_size.x;
                });
        });
        out.textures_delta.clear();
        for clipped in &out.shapes {
            let bb = clipped.shape.visual_bounding_rect();
            if bb.is_positive() {
                max_shape_x = max_shape_x.max(bb.max.x);
            }
        }
        assert!(
            scroll_content_w <= viewport_w + 1.0,
            "scroll canvas width {} exceeded mobile viewport {} (right-edge clipping regression)",
            scroll_content_w,
            viewport_w
        );
        assert!(
            max_shape_x <= viewport_w + 1.0,
            "rendered bubble shape right edge {} exceeded mobile viewport {}",
            max_shape_x,
            viewport_w
        );
    }
}
