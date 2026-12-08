use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

use crate::app::ObsidianApp;
use crate::model::{AccountProvider, ChatFilter, MainView};
use crate::theme::{
    Icon, Palette, click_ripple, icon_button, lerp_color, paint_icon, paint_provider_badge,
};

pub const RAIL_WIDTH: f32 = 54.0;

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut ctx_edit_id: Option<u64> = None;
    let mut ctx_link_id: Option<u64> = None;
    let mut ctx_teams_open_id: Option<u64> = None;
    let mut ctx_reload_id: Option<u64> = None;
    let mut ctx_home_id: Option<u64> = None;
    let mut ctx_back_id: Option<u64> = None;
    let mut ctx_forward_id: Option<u64> = None;
    let mut ctx_logout_id: Option<u64> = None;
    let mut ctx_mute_id: Option<u64> = None;
    let mut ctx_delete_id: Option<u64> = None;
    let mut reorder_req: Option<(usize, usize)> = None;

    egui::Panel::left("account-rail")
        .resizable(false)
        .exact_size(RAIL_WIDTH)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.rail).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.right_top(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            ui.vertical_centered(|ui| {
                ui.add_space(10.0);

                // Top: ZapZap-style account switcher with gliding active ring, tactile click ripple,
                // WhatsApp & Microsoft Teams badges, and right-click context menu (Link/Open, Log Out, Edit, Mute, Delete).
                struct RailAccountSnap {
                    id: u64,
                    provider: AccountProvider,
                    name: String,
                    color: Color32,
                    enabled: bool,
                    muted: bool,
                    unread: usize,
                    logged_in: bool,
                }
                let accounts_snapshot: Vec<RailAccountSnap> = app
                    .accounts
                    .iter()
                    .map(|a| {
                        let logged_in = if a.provider.is_web_app() {
                            app.teams_status(a.id).is_signed_in()
                        } else {
                            app.link_status(a.id).is_connected() || !a.chats.is_empty()
                        };
                        let unread = if a.provider.is_web_app() {
                            app.teams.unread_count(a.id)
                        } else {
                            a.unread_total()
                        };
                        RailAccountSnap {
                            id: a.id,
                            provider: a.provider,
                            name: a.name.clone(),
                            color: a.color(),
                            enabled: a.enabled,
                            muted: a.muted,
                            unread,
                            logged_in,
                        }
                    })
                    .collect();

                let total_accounts = accounts_snapshot.len();
                let show_unified_btn = !accounts_snapshot.is_empty();
                if show_unified_btn {
                    let active_is_webapp = app
                        .active_account()
                        .is_some_and(|a| a.provider.is_web_app());
                    let unified_sel = app.settings.unified_chat
                        && matches!(app.view, MainView::Chats | MainView::Calls)
                        && !active_is_webapp;
                    let total_wa_unread: usize = accounts_snapshot
                        .iter()
                        .filter(|a| a.enabled && !a.provider.is_web_app() && !a.muted)
                        .map(|a| a.unread)
                        .sum();
                    let (u_rect, u_resp) =
                        ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
                    let ctx = ui.ctx();
                    let u_hover =
                        ctx.animate_bool_with_time(u_resp.id.with("uhov"), u_resp.hovered(), 0.13);
                    let u_sel =
                        ctx.animate_bool_with_time(u_resp.id.with("usel"), unified_sel, 0.18);
                    let u_bg = lerp_color(
                        lerp_color(palette.surface, palette.surface_hover, u_hover),
                        palette.accent_dim,
                        u_sel,
                    );
                    ui.painter()
                        .rect_filled(u_rect, CornerRadius::same(11), u_bg);
                    ui.painter().rect_stroke(
                        u_rect,
                        CornerRadius::same(11),
                        Stroke::new(
                            if unified_sel { 1.4 } else { 1.0 },
                            if unified_sel {
                                palette.accent
                            } else {
                                palette.outline_strong
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(
                            pos2(u_rect.center().x, u_rect.top() + 16.0),
                            vec2(16.0, 16.0),
                        ),
                        Icon::Chats,
                        if unified_sel {
                            palette.accent
                        } else {
                            palette.text
                        },
                    );
                    ui.painter().text(
                        pos2(u_rect.center().x, u_rect.top() + 33.0),
                        egui::Align2::CENTER_CENTER,
                        "ALL",
                        FontId::proportional(9.0),
                        if unified_sel {
                            palette.accent
                        } else {
                            palette.secondary
                        },
                    );
                    if total_wa_unread > 0 {
                        let dot_c = pos2(u_rect.right() - 7.0, u_rect.top() + 7.0);
                        ui.painter().circle_filled(dot_c, 3.4, palette.accent);
                    }
                    if unified_sel {
                        let pill = egui::Rect::from_center_size(
                            pos2(u_rect.left() - 3.5, u_rect.center().y),
                            vec2(3.5, 22.0),
                        );
                        ui.painter()
                            .rect_filled(pill, CornerRadius::same(2), palette.accent);
                    }
                    let tip = if total_wa_unread > 0 {
                        format!("Unified Inbox (All active chats · {total_wa_unread} unread)")
                    } else {
                        "Unified Inbox (All active chats in one list)".to_owned()
                    };
                    if u_resp.on_hover_text(tip).clicked() {
                        app.open_unified_inbox();
                    }
                    ui.add_space(5.0);
                }

                let mut selected_center_y: Option<f32> = None;
                let mut slot_rects: Vec<egui::Rect> = Vec::with_capacity(total_accounts);
                let mut drag_visual: Option<(usize, AccountProvider, Color32, bool)> = None;

                for (idx, acc_snap) in accounts_snapshot.into_iter().enumerate() {
                    let RailAccountSnap {
                        id,
                        provider,
                        name,
                        color,
                        enabled,
                        muted,
                        unread,
                        logged_in,
                    } = acc_snap;
                    let webapp_running = provider.is_web_app() && app.teams_status(id).is_running();
                    let selected = (provider.is_web_app() || !app.settings.unified_chat)
                        && app.active_account_id == id
                        && matches!(app.view, MainView::Chats | MainView::Calls);
                    let (btn_rect, resp) =
                        ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click_and_drag());
                    slot_rects.push(btn_rect);

                    // Track drag-to-reorder past a small vertical deadzone so normal clicks stay snappy
                    if resp.drag_started() {
                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                            app.dragging_account_start_y = p.y;
                        }
                    }
                    if resp.dragged() && total_accounts > 1 {
                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                            if app.dragging_account_id == Some(id)
                                || (p.y - app.dragging_account_start_y).abs() >= 5.0
                            {
                                app.dragging_account_id = Some(id);
                            }
                        }
                    }

                    let is_being_dragged = app.dragging_account_id == Some(id);
                    if is_being_dragged {
                        drag_visual = Some((idx, provider, color, enabled));
                    }

                    if selected && !is_being_dragged {
                        selected_center_y = Some(btn_rect.center().y);
                    }

                    if ui.is_rect_visible(btn_rect) {
                        let ctx = ui.ctx();
                        let hover_t = ctx.animate_bool_with_time(
                            resp.id.with("hover"),
                            resp.hovered() && app.dragging_account_id.is_none(),
                            0.13,
                        );
                        let sel_t = ctx.animate_bool_with_time(resp.id.with("sel"), selected, 0.18);
                        let press_t = ctx.animate_bool_with_time(
                            resp.id.with("press"),
                            resp.is_pointer_button_down_on() && !is_being_dragged,
                            0.08,
                        );
                        let ripple = click_ripple(ctx, resp.id, resp.clicked());

                        let draw_rect = btn_rect.shrink(press_t * 1.8);
                        if is_being_dragged {
                            // Subtle placeholder slot while dragged icon floats under cursor
                            ui.painter().rect_filled(
                                draw_rect.shrink(2.0),
                                CornerRadius::same(11),
                                Color32::from_rgba_unmultiplied(
                                    palette.surface.r(),
                                    palette.surface.g(),
                                    palette.surface.b(),
                                    90,
                                ),
                            );
                            ui.painter().rect_stroke(
                                draw_rect.shrink(2.0),
                                CornerRadius::same(11),
                                Stroke::new(1.0, palette.outline_strong),
                                StrokeKind::Inside,
                            );
                        } else {
                            let base_bg =
                                lerp_color(Color32::TRANSPARENT, palette.surface_hover, hover_t);
                            let bg = lerp_color(base_bg, palette.surface, sel_t);
                            if bg.a() > 0 {
                                ui.painter()
                                    .rect_filled(draw_rect, CornerRadius::same(11), bg);
                            }

                            if hover_t > 0.01 && sel_t < 0.99 {
                                let h_col = lerp_color(
                                    Color32::TRANSPARENT,
                                    palette.outline_strong,
                                    hover_t * (1.0 - sel_t),
                                );
                                ui.painter().rect_stroke(
                                    draw_rect,
                                    CornerRadius::same(11),
                                    Stroke::new(1.0, h_col),
                                    StrokeKind::Inside,
                                );
                            }

                            if let Some(rt) = ripple {
                                let ease = 1.0 - (1.0 - rt).powi(3);
                                let alpha = ((1.0 - ease) * 165.0) as u8;
                                let ring_col = Color32::from_rgba_unmultiplied(
                                    palette.accent.r(),
                                    palette.accent.g(),
                                    palette.accent.b(),
                                    alpha,
                                );
                                ui.painter().rect_stroke(
                                    btn_rect.shrink((1.0 - ease) * 3.0),
                                    CornerRadius::same(11),
                                    Stroke::new(1.8, ring_col),
                                    StrokeKind::Inside,
                                );
                            }

                            let orb_r = 12.8 + hover_t * 0.7 - press_t * 0.9;
                            paint_provider_badge(
                                ui.painter(),
                                draw_rect.center(),
                                orb_r,
                                provider,
                                color,
                                enabled,
                            );

                            // Status / unread dot
                            if enabled && webapp_running {
                                let dot_c = pos2(draw_rect.right() - 7.0, draw_rect.top() + 7.0);
                                ui.painter().circle_filled(dot_c, 3.4, palette.accent);
                            } else if enabled && !muted && unread > 0 {
                                let dot_c = pos2(draw_rect.right() - 7.0, draw_rect.top() + 7.0);
                                ui.painter().circle_filled(dot_c, 3.2, palette.accent);
                            } else if muted && enabled {
                                let dot_c = pos2(draw_rect.right() - 7.0, draw_rect.bottom() - 7.0);
                                ui.painter().circle_filled(dot_c, 3.0, palette.dim);
                            }
                        }
                    }

                    let prov_tag = provider.short_label();
                    let reorder_hint = if total_accounts > 1 {
                        "drag to reorder · right-click for options"
                    } else {
                        "right-click for options"
                    };
                    let tip = if !enabled {
                        format!("{name} ({prov_tag} · Disabled · {reorder_hint})")
                    } else if webapp_running {
                        format!("{name} ({prov_tag} · Running · {reorder_hint})")
                    } else if muted {
                        format!("{name} ({prov_tag} · Muted · {reorder_hint})")
                    } else if unread > 0 {
                        format!("{name} ({prov_tag}) · {unread} unread ({reorder_hint})")
                    } else {
                        format!("{name} ({prov_tag} · {reorder_hint})")
                    };

                    resp.context_menu(|ui| {
                        ui.set_min_width(182.0);
                        ui.label(
                            RichText::new(format!("{name} ({prov_tag})"))
                                .strong()
                                .color(palette.text),
                        );
                        ui.separator();
                        if provider == AccountProvider::WhatsApp {
                            if ui.button("Link / QR Code").clicked() {
                                ctx_link_id = Some(id);
                                ui.close();
                            }
                        } else {
                            let open_lbl = if logged_in {
                                format!("Open {}", provider.short_label())
                            } else {
                                format!("Sign In to {}", provider.short_label())
                            };
                            if ui.button(open_lbl).clicked() {
                                ctx_teams_open_id = Some(id);
                                ui.close();
                            }
                            if ui.button("Reload (Ctrl+R / F5)").clicked() {
                                ctx_reload_id = Some(id);
                                ui.close();
                            }
                            if ui.button("Go Home").clicked() {
                                ctx_home_id = Some(id);
                                ui.close();
                            }
                            if ui.button("Back (Alt+Left)").clicked() {
                                ctx_back_id = Some(id);
                                ui.close();
                            }
                            if ui.button("Forward (Alt+Right)").clicked() {
                                ctx_forward_id = Some(id);
                                ui.close();
                            }
                        }
                        if ui.button("Edit Account").clicked() {
                            ctx_edit_id = Some(id);
                            ui.close();
                        }
                        if total_accounts > 1 {
                            ui.separator();
                            if idx > 0 && ui.button("Move Up").clicked() {
                                reorder_req = Some((idx, idx - 1));
                                ui.close();
                            }
                            if idx + 1 < total_accounts && ui.button("Move Down").clicked() {
                                reorder_req = Some((idx, idx + 1));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui
                            .button(if muted {
                                "Unmute Notifications"
                            } else {
                                "Mute Notifications"
                            })
                            .clicked()
                        {
                            ctx_mute_id = Some(id);
                            ui.close();
                        }
                        if logged_in || provider.is_web_app() {
                            ui.separator();
                            let lo_lbl = if provider == AccountProvider::WhatsApp {
                                "Log Out & Clear Chats"
                            } else {
                                "Log Out & Clear Session"
                            };
                            if ui
                                .button(RichText::new(lo_lbl).color(palette.warning))
                                .clicked()
                            {
                                ctx_logout_id = Some(id);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new("Delete Account").color(palette.danger))
                            .clicked()
                        {
                            ctx_delete_id = Some(id);
                            ui.close();
                        }
                    });

                    if app.dragging_account_id.is_none() && resp.on_hover_text(tip).clicked() {
                        if !provider.is_web_app() {
                            app.set_unified_chat(false);
                        }
                        app.select_account(id);
                    }
                    ui.add_space(5.0);
                }

                // Render live drag-to-reorder insertion bar + floating ghost badge while dragging
                if let Some((from_idx, prov, col, en)) = drag_visual {
                    if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        let insert_at = slot_rects
                            .iter()
                            .filter(|r| r.center().y < pointer.y)
                            .count();

                        // Glowing emerald insertion bar between slots
                        let line_y = if insert_at == 0 {
                            slot_rects[0].top() - 2.5
                        } else if insert_at >= slot_rects.len() {
                            slot_rects[slot_rects.len() - 1].bottom() + 2.5
                        } else {
                            (slot_rects[insert_at - 1].bottom() + slot_rects[insert_at].top()) * 0.5
                        };
                        let fg_painter = ui.ctx().layer_painter(egui::LayerId::new(
                            egui::Order::Foreground,
                            egui::Id::unique("rail-drag-overlay"),
                        ));
                        let bar_left = rect.left() + 7.0;
                        let bar_right = rect.right() - 7.0;
                        fg_painter.line_segment(
                            [pos2(bar_left, line_y), pos2(bar_right, line_y)],
                            Stroke::new(2.5, palette.accent),
                        );
                        fg_painter.circle_filled(pos2(bar_left, line_y), 3.0, palette.accent);
                        fg_painter.circle_filled(pos2(bar_right, line_y), 3.0, palette.accent);

                        // Lifted floating account badge following cursor Y
                        let min_y = slot_rects[0].top();
                        let max_y = slot_rects[slot_rects.len() - 1].bottom();
                        let ghost_y = pointer.y.clamp(min_y - 10.0, max_y + 10.0);
                        let ghost_rect = egui::Rect::from_center_size(
                            pos2(rect.center().x, ghost_y),
                            vec2(44.0, 44.0),
                        );
                        fg_painter.rect_filled(
                            ghost_rect.translate(vec2(0.0, 3.0)),
                            CornerRadius::same(12),
                            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                        );
                        fg_painter.rect_filled(
                            ghost_rect,
                            CornerRadius::same(12),
                            palette.surface_active,
                        );
                        fg_painter.rect_stroke(
                            ghost_rect,
                            CornerRadius::same(12),
                            Stroke::new(1.6, palette.accent),
                            StrokeKind::Inside,
                        );
                        paint_provider_badge(&fg_painter, ghost_rect.center(), 13.5, prov, col, en);

                        if !ui.ctx().input(|i| i.pointer.primary_down()) {
                            let target_idx = if insert_at > from_idx {
                                insert_at.saturating_sub(1)
                            } else {
                                insert_at
                            };
                            if target_idx != from_idx {
                                reorder_req = Some((from_idx, target_idx));
                            }
                            app.dragging_account_id = None;
                        }
                    } else if !ui.ctx().input(|i| i.pointer.primary_down()) {
                        app.dragging_account_id = None;
                    }
                } else if app.dragging_account_id.is_some()
                    && !ui.ctx().input(|i| i.pointer.primary_down())
                {
                    app.dragging_account_id = None;
                }

                // Smoothly gliding emerald active outline frame between account buttons!
                if let Some(target_y) = selected_center_y {
                    let anim_y = ui.ctx().animate_value_with_time(
                        egui::Id::unique("rail-active-account-y"),
                        target_y,
                        0.18,
                    );
                    let ring_rect = egui::Rect::from_center_size(
                        pos2(rect.center().x, anim_y),
                        vec2(42.0, 42.0),
                    );
                    ui.painter().rect_stroke(
                        ring_rect,
                        CornerRadius::same(11),
                        Stroke::new(1.6, palette.accent),
                        StrokeKind::Inside,
                    );
                }

                // ZapZap `user+` Add Account button right beneath account icons
                if icon_button(
                    ui,
                    palette,
                    Icon::UserPlus,
                    36.0,
                    app.account_form.open,
                    "New account (Ctrl+U)",
                )
                .clicked()
                {
                    app.open_new_account_modal();
                }

                ui.add_space(8.0);
                let (div1, _) = ui.allocate_exact_size(vec2(26.0, 1.0), Sense::hover());
                ui.painter().line_segment(
                    [div1.left_center(), div1.right_center()],
                    Stroke::new(1.0, palette.outline_strong),
                );
                ui.add_space(8.0);

                // ZapFast main destinations: Chats & Calls
                let chats_lit =
                    app.view == MainView::Chats && app.chat_filter != ChatFilter::Starred;
                if icon_button(ui, palette, Icon::Chats, 36.0, chats_lit, "Chats").clicked() {
                    let active_is_webapp = app
                        .active_account()
                        .is_some_and(|a| a.provider.is_web_app());
                    if app.settings.unified_chat || active_is_webapp {
                        app.open_unified_inbox();
                    } else {
                        app.set_view(MainView::Chats);
                    }
                    if app.chat_filter == ChatFilter::Starred {
                        app.chat_filter = ChatFilter::All;
                    }
                }
                ui.add_space(4.0);

                let calls_lit = app.view == MainView::Calls;
                if icon_button(ui, palette, Icon::PhoneCall, 36.0, calls_lit, "Calls").clicked() {
                    app.set_view(MainView::Calls);
                }
                ui.add_space(4.0);

                // WhatsApp Status updates viewer & poster
                {
                    let status_count = app
                        .active_account()
                        .map(|a| a.status_updates.len())
                        .unwrap_or(0);
                    let (st_rect, st_resp) =
                        ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    if ui.is_rect_visible(st_rect) {
                        let bg = if app.status_modal_open {
                            palette.surface_active
                        } else if st_resp.hovered() {
                            palette.surface_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        if bg.a() > 0 {
                            ui.painter().rect_filled(st_rect, CornerRadius::same(9), bg);
                        }
                        let fg = if app.status_modal_open || status_count > 0 {
                            palette.accent
                        } else if st_resp.hovered() {
                            palette.text
                        } else {
                            palette.secondary
                        };
                        ui.painter()
                            .circle_stroke(st_rect.center(), 8.5, Stroke::new(1.8, fg));
                        ui.painter().circle_filled(st_rect.center(), 2.8, fg);
                    }
                    if st_resp
                        .on_hover_text("Status updates (view last 48h & post text status)")
                        .clicked()
                    {
                        app.status_modal_open = !app.status_modal_open;
                    }
                }
                ui.add_space(4.0);

                if icon_button(
                    ui,
                    palette,
                    Icon::Search,
                    36.0,
                    app.quick_switcher_open,
                    "Quick Switcher — jump to any chat, message, or command (Ctrl+K)",
                )
                .clicked()
                {
                    app.quick_switcher_open = !app.quick_switcher_open;
                    app.quick_switcher_query.clear();
                    app.quick_switcher_selected = 0;
                }

                // Push bottom utilities to the foot of the rail
                let bottom_cluster_h = 318.0;
                let spare = (ui.available_height() - bottom_cluster_h).max(8.0);
                ui.add_space(spare);

                if icon_button(
                    ui,
                    palette,
                    Icon::Shield,
                    34.0,
                    app.settings.privacy_blur,
                    if app.settings.privacy_blur {
                        "Privacy Blur ON (Ctrl+B to reveal)"
                    } else {
                        "Privacy Blur Mode (Ctrl+B)"
                    },
                )
                .clicked()
                {
                    app.settings.privacy_blur = !app.settings.privacy_blur;
                    app.dirty = true;
                }
                ui.add_space(3.0);

                if icon_button(
                    ui,
                    palette,
                    Icon::Star,
                    34.0,
                    app.starred_view_open,
                    "All Starred Messages",
                )
                .clicked()
                {
                    app.starred_view_open = !app.starred_view_open;
                    app.starred_query.clear();
                }
                ui.add_space(3.0);

                let grid_active = app.view == MainView::AccountsGrid;
                if icon_button(
                    ui,
                    palette,
                    Icon::Grid,
                    34.0,
                    grid_active,
                    "Accounts grid overview",
                )
                .clicked()
                {
                    app.set_view(if grid_active {
                        MainView::Chats
                    } else {
                        MainView::AccountsGrid
                    });
                }
                ui.add_space(3.0);

                if icon_button(
                    ui,
                    palette,
                    Icon::PhoneNumber,
                    34.0,
                    app.phone_dialog.open,
                    "Message a phone number (Ctrl+M)",
                )
                .clicked()
                {
                    app.phone_dialog.open = !app.phone_dialog.open;
                }
                ui.add_space(3.0);

                if icon_button(
                    ui,
                    palette,
                    Icon::Monitor,
                    34.0,
                    app.floating_monitor_open,
                    "Floating monitoring panel",
                )
                .clicked()
                {
                    app.floating_monitor_open = !app.floating_monitor_open;
                }
                ui.add_space(3.0);

                let mute_icon = if app.settings.global_mute {
                    Icon::BellOff
                } else {
                    Icon::Bell
                };
                if icon_button(
                    ui,
                    palette,
                    mute_icon,
                    34.0,
                    app.settings.global_mute,
                    if app.settings.global_mute {
                        "Unmute all notifications"
                    } else {
                        "Mute all notifications"
                    },
                )
                .clicked()
                {
                    app.settings.global_mute = !app.settings.global_mute;
                    app.dirty = true;
                }
                ui.add_space(3.0);

                let (dl_rect, dl_resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                if ui.is_rect_visible(dl_rect) {
                    let ctx = ui.ctx();
                    let h_t =
                        ctx.animate_bool_with_time(dl_resp.id.with("h"), dl_resp.hovered(), 0.13);
                    let a_t =
                        ctx.animate_bool_with_time(dl_resp.id.with("a"), app.downloads_open, 0.16);
                    let bg = lerp_color(
                        lerp_color(Color32::TRANSPARENT, palette.surface_hover, h_t),
                        palette.surface_active,
                        a_t,
                    );
                    if bg.a() > 0 {
                        ui.painter().rect_filled(dl_rect, CornerRadius::same(9), bg);
                    }
                    let fg = lerp_color(
                        lerp_color(palette.secondary, palette.text, h_t),
                        palette.accent,
                        a_t,
                    );
                    paint_icon(ui.painter(), dl_rect.shrink(8.5), Icon::Download, fg);
                    if !app.downloads.is_empty() {
                        let badge_c = pos2(dl_rect.right() - 5.5, dl_rect.top() + 5.5);
                        ui.painter().circle_filled(badge_c, 6.0, palette.accent);
                        ui.painter().text(
                            badge_c,
                            egui::Align2::CENTER_CENTER,
                            format!("{}", app.downloads.len().min(9)),
                            FontId::proportional(8.5),
                            palette.on_accent,
                        );
                    }
                }
                if dl_resp.on_hover_text("Downloads manager").clicked() {
                    app.downloads_open = !app.downloads_open;
                }
                ui.add_space(3.0);

                let settings_active = app.view == MainView::Settings;
                let has_update = matches!(
                    app.update_state,
                    crate::desktop_services::UpdateCheckState::UpdateAvailable { .. }
                );
                let set_resp = icon_button(
                    ui,
                    palette,
                    Icon::Settings,
                    34.0,
                    settings_active,
                    if has_update {
                        "Settings (Ctrl+P) — Update available!"
                    } else {
                        "Settings (Ctrl+P)"
                    },
                );
                if has_update {
                    let dot_c = pos2(set_resp.rect.right() - 6.0, set_resp.rect.top() + 6.0);
                    ui.painter().circle_filled(dot_c, 4.5, palette.accent);
                }
                if set_resp.clicked() {
                    app.set_view(if settings_active {
                        MainView::Chats
                    } else {
                        MainView::Settings
                    });
                }
                ui.add_space(8.0);
            });
        });

    if let Some(id) = ctx_edit_id {
        app.open_edit_account_modal(id);
    }
    if let Some(id) = ctx_link_id {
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
    if let Some(id) = ctx_teams_open_id {
        app.select_account(id);
        app.launch_teams(id, None);
    }
    if let Some(id) = ctx_reload_id {
        app.select_account(id);
        app.reload_teams(id);
    }
    if let Some(id) = ctx_home_id {
        app.select_account(id);
        if let Some(url) = app.accounts.iter().find(|a| a.id == id).map(|a| {
            let raw = a.teams_url.trim();
            if raw.is_empty() {
                a.provider.default_url().to_owned()
            } else {
                raw.to_owned()
            }
        }) {
            let home = crate::teams::normalize_teams_url(&url);
            app.teams.navigate(id, &home);
        }
    }
    if let Some(id) = ctx_back_id {
        app.select_account(id);
        app.teams.go_back(id);
    }
    if let Some(id) = ctx_forward_id {
        app.select_account(id);
        app.teams.go_forward(id);
    }
    if let Some(id) = ctx_logout_id {
        app.logout_account(id);
    }
    if let Some(id) = ctx_mute_id {
        if let Some(acc) = app.accounts.iter_mut().find(|a| a.id == id) {
            acc.muted = !acc.muted;
            app.dirty = true;
        }
    }
    if let Some((from_idx, to_idx)) = reorder_req {
        app.move_account(from_idx, to_idx);
    }
    if let Some(id) = ctx_delete_id {
        app.delete_account(id);
    }
}
