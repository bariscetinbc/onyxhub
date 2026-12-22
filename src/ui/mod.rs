pub mod chats;
pub mod conversation;
pub mod grid;
pub mod login;
pub mod mobile;
pub mod modals;
pub mod rail;
pub mod settings;
pub mod teams;

use std::sync::atomic::Ordering;

use egui::{Frame, Margin, RichText, Stroke, ViewportCommand};

use crate::app::ObsidianApp;
use crate::model::{MainView, MobileTab};
use crate::theme::ThemeMode;

impl eframe::App for ObsidianApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        crate::android_bridge::drain_ime_events(raw_input);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        if crate::android_bridge::is_activity_destroying() {
            crate::live::mark_ui_detached();
            self.flush_save_sync();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        // Keep polling system tray actions even when the desktop window is hidden to tray
        // so "Show OnyxHub" and "Quit OnyxHub" never deadlock on Wayland/macOS/Windows.
        #[cfg(not(target_os = "android"))]
        if let Some(tray) = &mut self.tray {
            for act in tray.poll() {
                match act {
                    crate::desktop_services::TrayAction::ShowWindow => {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                        ctx.request_repaint();
                    }
                    crate::desktop_services::TrayAction::Quit => {
                        self.flush_save_sync();
                        self.force_quit = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    crate::desktop_services::TrayAction::ToggleDnd => {
                        self.settings.global_mute = !self.settings.global_mute;
                        self.dirty = true;
                        ctx.request_repaint();
                    }
                }
            }
        }
        if self.screenshot_path.is_some() {
            if self.screenshot_saved.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                std::process::exit(0);
            }
            self.logic_ticks += 1;
            // On pure Wayland without XWayland, if the compositor withholds frame
            // callbacks for an occluded window, eframe ticks `logic` only. After
            // ~2 seconds of stalled frames, toggle hidden paint so eframe runs a
            // full pass and captures the screenshot instead of timing out.
            if !self.screenshot_requested
                && self.frames_drawn >= 1
                && self.logic_ticks >= 8
                && self.screenshot_started.elapsed().as_secs_f32() >= 2.0
            {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            } else {
                ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            }
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "android")]
        if crate::android_bridge::is_activity_destroying() {
            self.flush_save_sync();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        self.last_time_sec = ctx.input(|i| i.time);
        apply_ime_selection_to_focused(&ctx, crate::android_bridge::take_ime_pre_selection());
        self.frames_drawn = self.frames_drawn.saturating_add(1);
        self.desired_webview = None;
        self.desired_native_composer = None;
        if let Some(ev) = crate::android_bridge::take_native_composer_event() {
            if !self.locked {
                self.last_activity_at = std::time::Instant::now();
            }
            let ev_chat = ev.chat_id;
            let ev_seq = ev.edit_seq;
            let ev_height = ev.height_px;
            let ev_text = ev.text;
            if let Some(c) = self
                .active_account_mut()
                .and_then(|a| a.chats.iter_mut().find(|c| c.id == ev_chat))
            {
                c.draft = ev_text.clone();
            }
            self.native_composer_height_px = ev_height;
            self.native_composer_acked = Some((ev_chat, ev_seq, ev_text));
        }
        if self.screenshot_path.is_none() {
            crate::live::mark_ui_active();
        }
        if self.start_hidden_to_tray && self.frames_drawn >= 2 {
            self.start_hidden_to_tray = false;
            if self.tray.is_some() {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
        }

        // Poll desktop services (and finish async Android startup hydration once ready)
        self.poll_background_services(&ctx);
        if self.startup_load_rx.is_some() {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(egui::Color32::from_rgb(0x0A, 0x0C, 0x0F)))
                .show(ui, |ui| {
                    let center = ui.max_rect().center();
                    crate::theme::paint_zap_account_badge(
                        ui.painter(),
                        egui::pos2(center.x, center.y - 24.0),
                        28.0,
                        egui::Color32::from_rgb(0xE5, 0x19, 0x2B),
                        true,
                    );
                    ui.painter().text(
                        egui::pos2(center.x, center.y + 24.0),
                        egui::Align2::CENTER_CENTER,
                        "Starting OnyxHub…",
                        egui::FontId::proportional(15.0),
                        egui::Color32::from_rgb(0xC9, 0xD1, 0xD9),
                    );
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
            return;
        }
        // Drain live WhatsApp events (QR codes, history sync, incoming messages, typing, receipts)
        self.poll_live_events(&ctx);
        // Keep polling gently ONLY when background tasks need wakeups; avoid hammering GPU when idle
        if self.screenshot_path.is_none() {
            if self.has_pending_image_decodes()
                || !self.media_auto_inflight.is_empty()
                || self.file_picker_rx.is_some()
                || self.backup_restore_rx.is_some()
                || self.wallpaper_picker_rx.is_some()
                || self.update_rx.is_some()
                || self.update_download_rx.is_some()
                || self.gif_search_rx.is_some()
                || self.gif_thumb_rx.is_some()
                || self.gif_send_rx.is_some()
                || crate::android_bridge::is_insets_refresh_active()
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            } else if self.live.is_some() {
                let live_ms = if cfg!(target_os = "android") {
                    4000
                } else {
                    2500
                };
                ctx.request_repaint_after(std::time::Duration::from_millis(live_ms));
            } else if self.tray.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(1500));
            }
        }

        // Advance active voice playback smoothly using the real voice note duration
        if self.playing_voice_id.is_some() {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            let dur = self.active_playing_voice_duration_secs();
            self.voice_progress += (dt / dur) * self.voice_speed;
            if self.voice_progress >= 1.0 {
                let finished = self.playing_voice_id.take();
                self.audio_player.stop();
                self.voice_progress = 0.0;
                if let Some(fid) = finished {
                    self.advance_next_voice_note(fid);
                }
            } else {
                ctx.request_repaint();
            }
        }
        if self.translate_rx.is_some() || self.transcribe_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        // Apply Display Scale / UI zoom factor cleanly.
        // On Android, derive the base pixel scale from live DisplayMetrics + surface size so
        // winit NDK density quirks or HyperOS compatibility scaling never make UI tiny or huge.
        #[cfg(target_os = "android")]
        {
            let user_zoom = (self.settings.zoom_percent as f32 / 100.0).clamp(0.50, 2.00);
            let target_ppp = crate::android_bridge::android_target_pixels_per_point(user_zoom);
            if (target_ppp - ctx.pixels_per_point()).abs() > 0.01 {
                ctx.set_pixels_per_point(target_ppp);
                self.last_applied_zoom = user_zoom;
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let zoom = (self.settings.zoom_percent as f32 / 100.0).clamp(0.50, 2.00);
            if (zoom - self.last_applied_zoom).abs() > 0.001 {
                self.last_applied_zoom = zoom;
                ctx.set_zoom_factor(zoom);
            }
        }

        // Handle ZapZap & messaging keyboard shortcuts + Android edge-swipe back
        let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
        handle_shortcuts(self, &ctx, is_mobile);
        handle_mobile_edge_swipe_back(self, &ctx, is_mobile);

        // Apply darker Obsidian / selected palette to egui visuals ONLY when theme/darkness changes
        let palette = self.palette(&ctx);
        let sys_dark = ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or(true);
        let palette_key = (
            self.settings.theme,
            self.settings.accent,
            (self.settings.darkness_depth * 1000.0).round() as u16,
            sys_dark,
            is_mobile,
        );
        if self.last_applied_palette_key != Some(palette_key) {
            self.last_applied_palette_key = Some(palette_key);
            palette.apply_to_ctx(&ctx, is_mobile);
            crate::android_bridge::android_set_system_bars_light(!palette.dark);
        }

        // Reserve safe insets for Android status bar / notch and bottom gesture navigation bar.
        let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
        if safe_top > 0.0 {
            let top_bg = match (self.mobile_tab, self.mobile_show_conversation) {
                (MobileTab::Inbox, _) => palette.panel,
                _ => palette.window,
            };
            egui::Panel::top("android-safe-top")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(safe_top)
                .frame(Frame::new().fill(top_bg).inner_margin(Margin::ZERO))
                .show(ui, |_ui| {});
        }
        // Safe-area top & bottom padding for Android status bar / gesture navigation bar.
        if safe_bottom > 0.0 {
            let bot_bg = if self.mobile_tab == MobileTab::Inbox && self.mobile_show_conversation {
                palette.panel
            } else {
                palette.rail
            };
            egui::Panel::bottom("android-safe-bottom")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(safe_bottom)
                .frame(Frame::new().fill(bot_bg).inner_margin(Margin::ZERO))
                .show(ui, |_ui| {});
        }

        // Sync lock status with background notifications and hide workspace completely when locked.
        crate::live::set_bg_app_locked(self.locked);
        if self.locked {
            self.teams.hide_all();
            crate::android_bridge::sync_native_composer(None, true);
            modals::show_all(self, &ctx, &palette);
            return;
        }

        // Optional Top Menu Bar (desktop only; hidden on mobile/Android for clean Beeper-style chrome)
        if !is_mobile && self.settings.show_menu_bar {
            egui::Panel::top("top-menu-bar")
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(palette.rail)
                        .inner_margin(Margin::symmetric(10, 4)),
                )
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().line_segment(
                        [r.left_bottom(), r.right_bottom()],
                        Stroke::new(1.0, palette.outline),
                    );
                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            if ui.button("Message Phone Number (Ctrl+M)").clicked() {
                                self.phone_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Downloads Manager").clicked() {
                                self.downloads_open = !self.downloads_open;
                                ui.close();
                            }
                            if ui.button("Settings (Ctrl+P)").clicked() {
                                self.view = MainView::Settings;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Quick Switcher (Ctrl+K)").clicked() {
                                self.quick_switcher_open = true;
                                self.quick_switcher_query.clear();
                                self.quick_switcher_selected = 0;
                                ui.close();
                            }
                            if ui.button("Quit").clicked() {
                                self.flush_save_sync();
                                self.force_quit = true;
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                        });
                        ui.menu_button("View", |ui| {
                            if ui.button("Obsidian Dark").clicked() {
                                self.settings.theme = ThemeMode::Obsidian;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Pitch Black (OLED)").clicked() {
                                self.settings.theme = ThemeMode::PitchOled;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Daylight").clicked() {
                                self.settings.theme = ThemeMode::Light;
                                self.dirty = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Toggle Account Rail").clicked() {
                                self.settings.show_account_rail = !self.settings.show_account_rail;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Toggle Floating Monitor").clicked() {
                                self.floating_monitor_open = !self.floating_monitor_open;
                                ui.close();
                            }
                            if ui.button("Hide Menu Bar").clicked() {
                                self.settings.show_menu_bar = false;
                                self.dirty = true;
                                ui.close();
                            }
                        });
                        ui.menu_button("Accounts", |ui| {
                            if ui.button("Accounts Grid Overview").clicked() {
                                self.view = MainView::AccountsGrid;
                                ui.close();
                            }
                            if ui.button("Add Isolated Account (Ctrl+U)").clicked() {
                                self.open_new_account_modal();
                                ui.close();
                            }
                        });
                        ui.menu_button("Help", |ui| {
                            if ui.button("Keyboard Shortcuts (Ctrl+/)").clicked() {
                                self.shortcuts_open = true;
                                ui.close();
                            }
                            if ui.button("Diagnostics & About").clicked() {
                                self.view = MainView::Settings;
                                self.settings_section =
                                    crate::model::SettingsSection::DiagnosticsAbout;
                                ui.close();
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.settings.global_mute {
                                ui.label(
                                    RichText::new("Do Not Disturb")
                                        .size(11.0)
                                        .color(palette.warning),
                                );
                            }
                        });
                    });
                });
        }

        // Far-left multi-account & quick-action rail (desktop only; mobile uses bottom nav + top pills)
        if !is_mobile && self.settings.show_account_rail {
            rail::show(self, ui, &palette);
        }

        // Main Workspace Area with smooth cubic-out menu & view transition animations
        let view_ease = self.anim_progress(&ctx, self.view_anim_start, 0.18);
        if is_mobile {
            if self.lightbox_image.is_some() {
                // Full-screen mobile lightbox covers 100% of the viewport; skip obscured chat/inbox UI
                // so pinch-zoom, panning, and swiping run at full frame rate.
                egui::CentralPanel::no_frame()
                    .frame(
                        Frame::new()
                            .fill(egui::Color32::from_rgb(3, 5, 8))
                            .inner_margin(Margin::ZERO),
                    )
                    .show(ui, |_| {});
            } else {
                let in_chat = self.mobile_tab == MobileTab::Inbox && self.mobile_show_conversation;
                if !in_chat {
                    mobile::show_bottom_nav(self, ui, &palette);
                }
                match self.mobile_tab {
                    MobileTab::Inbox => {
                        if self.mobile_show_conversation {
                            let is_webapp = self
                                .active_account()
                                .is_some_and(|a| a.provider.is_web_app());
                            if is_webapp {
                                teams::show(self, ui, &palette);
                            } else {
                                egui::CentralPanel::no_frame()
                                    .frame(
                                        Frame::new().fill(palette.chat).inner_margin(Margin::ZERO),
                                    )
                                    .show(ui, |ui| {
                                        ui.multiply_opacity(0.30 + 0.70 * view_ease);
                                        conversation::show(self, ui, &palette);
                                    });
                            }
                        } else {
                            mobile::show_inbox(self, ui, &palette);
                        }
                    }
                    MobileTab::Starred => mobile::show_starred(self, ui, &palette),
                    MobileTab::Networks => mobile::show_networks(self, ui, &palette),
                    MobileTab::Settings => {
                        egui::CentralPanel::no_frame()
                            .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
                            .show(ui, |ui| {
                                ui.multiply_opacity(0.25 + 0.75 * view_ease);
                                settings::show(self, ui, &palette);
                            });
                    }
                }
            }
        } else {
            match self.view {
                MainView::Chats => {
                    let is_webapp = self
                        .active_account()
                        .is_some_and(|a| a.provider.is_web_app());
                    let keep_sidebar = self.settings.show_chat_sidebar
                        && (self.settings.unified_chat || !is_webapp);
                    if keep_sidebar {
                        chats::show(self, ui, &palette);
                    }
                    if is_webapp {
                        teams::show(self, ui, &palette);
                    } else {
                        if self.split_pane.is_some() {
                            egui::Panel::right("split-pane")
                                .resizable(true)
                                .default_size(360.0)
                                .size_range(260.0..=520.0)
                                .show_separator_line(false)
                                .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
                                .show(ui, |ui| {
                                    conversation::show_split_pane(self, ui, &palette);
                                });
                        }
                        egui::CentralPanel::no_frame()
                            .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
                            .show(ui, |ui| {
                                ui.multiply_opacity(0.30 + 0.70 * view_ease);
                                conversation::show(self, ui, &palette);
                            });
                    }
                }
                MainView::Calls => {
                    egui::CentralPanel::no_frame()
                        .frame(Frame::new().fill(palette.window).inner_margin(Margin::symmetric(28, 22)))
                        .show(ui, |ui| {
                            ui.multiply_opacity(0.25 + 0.75 * view_ease);
                            ui.add_space((1.0 - view_ease) * 12.0);
                            ui.label(
                                RichText::new("Calls")
                                    .size(21.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new("Voice and video call history for the active linked account.")
                                    .size(12.5)
                                    .color(palette.secondary),
                            );
                            ui.add_space(32.0);
                            Frame::new()
                                .fill(palette.panel)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(egui::CornerRadius::same(12))
                                .inner_margin(Margin::same(22))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("No recent calls yet")
                                                .size(14.5)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Incoming and missed calls from your linked WhatsApp device will appear here.",
                                            )
                                            .size(12.0)
                                            .color(palette.secondary),
                                        );
                                    });
                                });
                        });
                }
                MainView::AccountsGrid => {
                    egui::CentralPanel::no_frame()
                        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
                        .show(ui, |ui| {
                            ui.multiply_opacity(0.25 + 0.75 * view_ease);
                            ui.add_space((1.0 - view_ease) * 12.0);
                            grid::show(self, ui, &palette);
                        });
                }
                MainView::Settings => {
                    egui::CentralPanel::no_frame()
                        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
                        .show(ui, |ui| {
                            ui.multiply_opacity(0.25 + 0.75 * view_ease);
                            settings::show(self, ui, &palette);
                        });
                }
            }
        }

        // Floating modals, lightbox, Ctrl+K quick switcher, monitor panel, downloads drawer, toasts, and lock screen
        modals::show_all(self, &ctx, &palette);

        // Drag-and-drop file attachment support across desktop chat windows
        #[cfg(not(target_os = "android"))]
        {
            let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            });
            if let Some(first_path) = dropped.into_iter().next() {
                self.attach_file_from_path(first_path);
            }
            let hovering_file = ctx.input(|i| !i.raw.hovered_files.is_empty());
            if hovering_file {
                let screen = ctx.content_rect();
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("obsidian-drop-overlay"),
                ));
                painter.rect_filled(
                    screen,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(6, 12, 16, 195),
                );
                let card = egui::Rect::from_center_size(
                    screen.center(),
                    egui::vec2((screen.width() - 24.0).clamp(240.0, 340.0), 120.0),
                );
                painter.rect_filled(card, egui::CornerRadius::same(16), palette.panel);
                painter.rect_stroke(
                    card,
                    egui::CornerRadius::same(16),
                    Stroke::new(2.0, palette.accent),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    card.center() - egui::vec2(0.0, 10.0),
                    egui::Align2::CENTER_CENTER,
                    "Drop photo or file to attach",
                    egui::FontId::proportional(16.0),
                    palette.text,
                );
                painter.text(
                    card.center() + egui::vec2(0.0, 16.0),
                    egui::Align2::CENTER_CENTER,
                    "Release to stage it in the active conversation",
                    egui::FontId::proportional(12.0),
                    palette.accent,
                );
            }
        }

        // Synchronize embedded in-app WebViews with the active workspace rect.
        // Automatically hide any child WebView whenever an egui modal, overlay, or popup menu
        // is open so native child windows never obscure menus or dialogs.
        let overlay_blocking = self.locked
            || self.quick_switcher_open
            || self.starred_view_open
            || self.unified_inbox_open
            || self.attachment_preview_open
            || self.shortcuts_open
            || self.downloads_open
            || self.phone_dialog.open
            || self.account_form.open
            || self.link_modal_account_id.is_some()
            || self.message_info_target.is_some()
            || self.forward_target.is_some()
            || self.lightbox_image.is_some()
            || self.floating_monitor_open
            || self.poll_modal_open
            || self.location_modal_open
            || self.new_group_modal_open
            || self.status_modal_open
            || self.scheduled_modal_open
            || self.pending_encrypted_backup_path.is_some()
            || self.pending_incoming_share.is_some()
            || self.mobile_msg_sheet.is_some()
            || self.mobile_chat_sheet.is_some()
            || self.screenshot_path.is_some()
            || egui::Popup::is_any_open(&ctx);
        let desired = if overlay_blocking || self.frames_drawn < 4 {
            None
        } else {
            self.desired_webview.take()
        };
        let webview_open = desired.is_some();
        if self.frames_drawn >= 4 {
            self.teams.sync_embedded(
                frame,
                &ctx,
                desired,
                &self.settings.webview_proxy_url,
                &self.settings.custom_web_css,
            );
        }

        // Keep GTK event loop responsive on Linux ONLY when a GTK/wry WebView is visible
        // (embedded Chromium runs in its own event loop so eframe stays idle at 0% GPU/CPU!)
        #[cfg(target_os = "linux")]
        if self.screenshot_path.is_none() && self.teams.is_wry_visible() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }

        // Track user activity and auto-lock after configured inactivity period
        let had_user_activity = ctx.input(|i| {
            i.pointer.any_pressed()
                || i.pointer.any_released()
                || i.smooth_scroll_delta != egui::Vec2::ZERO
                || !i
                    .events
                    .iter()
                    .all(|e| matches!(e, egui::Event::WindowFocused(_)))
        });
        if had_user_activity && !self.locked {
            self.last_activity_at = std::time::Instant::now();
        }
        if self.settings.app_lock_enabled
            && self.settings.app_lock_timeout_mins > 0
            && !self.locked
            && self.screenshot_path.is_none()
        {
            let timeout_secs = u64::from(self.settings.app_lock_timeout_mins) * 60;
            if self.last_activity_at.elapsed().as_secs() >= timeout_secs {
                self.lock_now();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs(15));
            }
        }

        // Keep Android soft keyboard synchronized AFTER all widgets update focus this frame
        apply_ime_selection_to_focused(&ctx, crate::android_bridge::take_ime_post_selection());
        #[cfg(target_os = "android")]
        {
            let copied_texts: Vec<String> = ctx.output(|o| {
                o.commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        egui::OutputCommand::CopyText(t) if !t.is_empty() => Some(t.clone()),
                        _ => None,
                    })
                    .collect()
            });
            if let Some(last_copy) = copied_texts.last() {
                crate::android_bridge::copy_to_clipboard(last_copy);
            }
        }
        let wants_kb = ctx.egui_wants_keyboard_input();
        let focused_id = if wants_kb {
            ctx.memory(|m| m.focused()).map(|id| id.value())
        } else {
            None
        };
        let allow_native_composer = cfg!(target_os = "android")
            && !overlay_blocking
            && !self.contact_info_open
            && !wants_kb
            && self.frames_drawn >= 4
            && !webview_open;
        if allow_native_composer {
            if let Some(layout) = self.desired_native_composer.take() {
                let final_draft = self
                    .active_account()
                    .and_then(|a| a.chats.iter().find(|c| c.id == layout.chat_id))
                    .map(|c| c.draft.clone())
                    .unwrap_or_default();
                let (push_text, expected_edit_seq) = match self.native_composer_acked.as_ref() {
                    Some((cid, seq, ack_txt))
                        if *cid == layout.chat_id && ack_txt == &final_draft =>
                    {
                        (false, *seq)
                    }
                    Some((cid, seq, _)) if *cid == layout.chat_id => (true, *seq),
                    _ => (true, 0),
                };
                if push_text {
                    self.native_composer_acked =
                        Some((layout.chat_id, expected_edit_seq, final_draft.clone()));
                }
                let ppp = ctx.pixels_per_point();
                let (x, y, w, h) =
                    crate::android_bridge::egui_rect_to_android_window_px(layout.rect, ppp);
                let sy = crate::android_bridge::android_window_scale_y(ppp);
                let spec = crate::android_bridge::NativeComposerSpec {
                    chat_id: layout.chat_id,
                    x,
                    y,
                    w,
                    h,
                    hint: layout.hint,
                    font_size_px: layout.font_size_dp * sy,
                    text_argb: layout.text_argb,
                    hint_argb: layout.hint_argb,
                    accent_argb: layout.accent_argb,
                    enter_to_send: layout.enter_to_send,
                    draft_text: final_draft,
                    push_text,
                    expected_edit_seq,
                    focus_request_gen: self.native_composer_focus_gen,
                };
                crate::android_bridge::sync_native_composer(Some(spec), false);
            } else {
                self.native_composer_acked = None;
                crate::android_bridge::sync_native_composer(None, true);
            }
        } else {
            self.native_composer_acked = None;
            crate::android_bridge::sync_native_composer(None, !wants_kb);
        }
        crate::android_bridge::sync_soft_keyboard_focus(wants_kb, focused_id);

        // Persist user changes cleanly
        self.save_if_dirty_in_ui(&ctx);

        // Automated screenshot mode: draw ~120 frames, save PNG, and exit cleanly
        if let Some(target_path) = self.screenshot_path.clone() {
            self.logic_ticks = 0;
            if self.screenshot_saved.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                std::process::exit(0);
            }
            let elapsed_s = self.screenshot_started.elapsed().as_secs_f32();
            let ready = self.frames_drawn >= 120 || (self.frames_drawn >= 4 && elapsed_s >= 6.0);
            if !self.screenshot_requested && ready {
                self.screenshot_requested = true;
                let saved_flag = self.screenshot_saved.clone();
                let ctx_close = ctx.clone();
                ctx.request_screenshot(move |img| {
                    if let Some(parent) = target_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    let [w, h] = img.size;
                    let mut rgba = Vec::with_capacity(w * h * 4);
                    for px in &img.pixels {
                        let [r, g, b, a] = px.to_srgba_unmultiplied();
                        rgba.extend_from_slice(&[r, g, b, a]);
                    }
                    if image::save_buffer_with_format(
                        &target_path,
                        &rgba,
                        w as u32,
                        h as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    )
                    .is_ok()
                    {
                        saved_flag.store(true, Ordering::SeqCst);
                    }
                    ctx_close.send_viewport_cmd(ViewportCommand::Close);
                    ctx_close.request_repaint();
                });
            }
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::live::mark_ui_detached();
        self.voice_recorder.cancel();
        self.teams.close_all();
        self.flush_save_sync();
    }
}

fn apply_ime_selection_to_focused(ctx: &egui::Context, sel: Option<(usize, usize)>) {
    let Some((start, end)) = sel else {
        return;
    };
    let Some(focused_id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    if let Some(mut state) = egui::TextEdit::load_state(ctx, focused_id) {
        let range = egui::text::CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        );
        state.cursor.set_char_range(Some(range));
        state.store(ctx, focused_id);
    }
}

fn perform_back_navigation(app: &mut ObsidianApp, ctx: &egui::Context, is_mobile: bool) -> bool {
    if egui::Popup::is_any_open(ctx) {
        egui::Popup::close_all(ctx);
    } else if app.mobile_msg_sheet.is_some() {
        app.mobile_msg_sheet = None;
    } else if app.mobile_chat_sheet.is_some() {
        app.mobile_chat_sheet = None;
    } else if app.lightbox_image.is_some() {
        app.lightbox_image = None;
    } else if app.message_info_target.is_some() {
        app.message_info_target = None;
    } else if app.forward_target.is_some() {
        app.forward_target = None;
        app.multi_forward_msgs.clear();
        app.forward_query.clear();
    } else if app.attachment_preview_open {
        if let Some(p) = app
            .pending_attachment
            .as_ref()
            .and_then(|a| a.preview_path.as_deref())
        {
            let pb = std::path::Path::new(p);
            if pb.components().any(|c| c.as_os_str() == "shared_inbox") {
                let _ = std::fs::remove_file(pb);
            }
        }
        app.attachment_preview_open = false;
        app.attachment_caption.clear();
        app.pending_attachment = None;
    } else if app.link_modal_account_id.is_some() {
        app.link_modal_account_id = None;
    } else if app.quick_switcher_open {
        app.quick_switcher_open = false;
        app.quick_switcher_query.clear();
    } else if app.starred_view_open {
        app.starred_view_open = false;
        app.starred_query.clear();
    } else if app.unified_inbox_open {
        app.unified_inbox_open = false;
    } else if app.phone_dialog.open {
        app.phone_dialog.open = false;
    } else if app.account_form.open {
        app.account_form.open = false;
    } else if app.shortcuts_open {
        app.shortcuts_open = false;
    } else if app.downloads_open {
        app.downloads_open = false;
    } else if app.floating_monitor_open {
        app.floating_monitor_open = false;
    } else if app.poll_modal_open {
        app.poll_modal_open = false;
    } else if app.location_modal_open {
        app.location_modal_open = false;
    } else if app.new_group_modal_open {
        app.new_group_modal_open = false;
    } else if app.status_modal_open {
        app.status_modal_open = false;
    } else if app.scheduled_modal_open {
        app.scheduled_modal_open = false;
    } else if app.pending_encrypted_backup_path.is_some() {
        app.pending_encrypted_backup_path = None;
        app.backup_restore_password_input.clear();
    } else if app.pending_incoming_share.is_some() {
        app.clear_pending_incoming_share();
    } else if is_mobile {
        match app.mobile_tab {
            MobileTab::Inbox => {
                if app.mobile_show_conversation {
                    if app.contact_info_open {
                        app.contact_info_open = false;
                    } else if app.emoji_picker_open
                        || app.gif_picker_open
                        || app.attach_menu_open
                        || app.quick_replies_open
                        || app.schedule_picker_open
                    {
                        app.emoji_picker_open = false;
                        app.emoji_react_target_msg = None;
                        app.gif_picker_open = false;
                        app.attach_menu_open = false;
                        app.quick_replies_open = false;
                        app.schedule_picker_open = false;
                    } else if app.editing_message_id.is_some() {
                        app.editing_message_id = None;
                        if let Some(c) = app.active_account_mut().and_then(|a| {
                            a.active_chat_id
                                .and_then(|cid| a.chats.iter_mut().find(|c| c.id == cid))
                        }) {
                            c.draft.clear();
                        }
                        crate::android_bridge::sync_ime_text("", 0);
                    } else if app.replying_to.is_some() {
                        app.replying_to = None;
                    } else if app.multi_select_mode {
                        app.multi_select_mode = false;
                        app.selected_msg_ids.clear();
                    } else if app.voice_recorder.is_recording()
                        || app.recorded_voice_preview.is_some()
                    {
                        app.cancel_voice_recording();
                    } else if app.conv_search_open {
                        app.conv_search_open = false;
                        app.conv_search_query.clear();
                    } else {
                        app.mobile_show_conversation = false;
                        app.chat_anim_start = app.last_time_sec;
                    }
                } else if app.mobile_search_open || !app.chat_search.is_empty() {
                    app.mobile_search_open = false;
                    app.chat_search.clear();
                } else {
                    return false;
                }
            }
            MobileTab::Settings if app.mobile_settings_in_detail => {
                app.mobile_settings_in_detail = false;
            }
            _ => {
                app.mobile_tab = MobileTab::Inbox;
            }
        }
    } else if app.emoji_picker_open
        || app.gif_picker_open
        || app.attach_menu_open
        || app.quick_replies_open
        || app.schedule_picker_open
    {
        app.emoji_picker_open = false;
        app.emoji_react_target_msg = None;
        app.gif_picker_open = false;
        app.attach_menu_open = false;
        app.quick_replies_open = false;
        app.schedule_picker_open = false;
    } else if app.view != MainView::Chats {
        app.set_view(MainView::Chats);
    } else if app.editing_message_id.is_some() {
        app.editing_message_id = None;
        if let Some(c) = app.active_account_mut().and_then(|a| {
            a.active_chat_id
                .and_then(|cid| a.chats.iter_mut().find(|c| c.id == cid))
        }) {
            c.draft.clear();
        }
        crate::android_bridge::sync_ime_text("", 0);
    } else if app.replying_to.is_some() {
        app.replying_to = None;
    } else if app.multi_select_mode {
        app.multi_select_mode = false;
        app.selected_msg_ids.clear();
    } else if app.voice_recorder.is_recording() || app.recorded_voice_preview.is_some() {
        app.cancel_voice_recording();
    } else if app.conv_search_open {
        app.conv_search_open = false;
        app.conv_search_query.clear();
    } else if app.contact_info_open {
        app.contact_info_open = false;
    } else {
        return false;
    }
    true
}

fn handle_shortcuts(app: &mut ObsidianApp, ctx: &egui::Context, is_mobile: bool) {
    if app.locked {
        if is_mobile && ctx.input(|i| i.key_pressed(egui::Key::BrowserBack)) {
            crate::android_bridge::move_task_to_back();
        }
        return;
    }
    let (ctrl, alt, shift) = ctx.input(|i| {
        (
            i.modifiers.command || i.modifiers.ctrl,
            i.modifiers.alt,
            i.modifiers.shift,
        )
    });

    let (esc, browser_back) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::BrowserBack),
        )
    });
    if esc || browser_back {
        let handled = perform_back_navigation(app, ctx, is_mobile);
        if !handled && browser_back && is_mobile {
            crate::android_bridge::move_task_to_back();
        }
    }

    if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fs));
    }

    if ctrl && !alt {
        if shift && ctx.input(|i| i.key_pressed(egui::Key::F)) && app.view == MainView::Chats {
            app.toggle_focus_mode();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::K)) {
            app.quick_switcher_open = !app.quick_switcher_open;
            if app.quick_switcher_open {
                app.quick_switcher_query.clear();
                app.quick_switcher_selected = 0;
                app.quick_switcher_tab = 0;
            }
        }
        // Only query image clipboard on Ctrl+V when egui did NOT receive a text Paste event,
        // so pasting text never blocks on X11/Wayland image clipboard negotiation.
        let has_text_paste = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Paste(s) if !s.is_empty()))
        });
        if ctx.input(|i| i.key_pressed(egui::Key::V))
            && !has_text_paste
            && app.view == MainView::Chats
            && !app.quick_switcher_open
            && !app.account_form.open
            && !app.phone_dialog.open
        {
            let _ = app.attach_clipboard_image();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::P)) {
            app.set_view(if app.view == MainView::Settings {
                MainView::Chats
            } else {
                MainView::Settings
            });
        }
        if ctx.input(|i| i.key_pressed(egui::Key::M)) {
            app.phone_dialog.open = !app.phone_dialog.open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::U)) {
            app.open_new_account_modal();
        }
        if !shift && ctx.input(|i| i.key_pressed(egui::Key::F)) && app.view == MainView::Chats {
            app.conv_search_open = !app.conv_search_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::L)) {
            app.lock_now();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::B)) {
            app.settings.privacy_blur = !app.settings.privacy_blur;
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::I)) {
            app.unified_inbox_open = !app.unified_inbox_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Slash)) {
            app.shortcuts_open = !app.shortcuts_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Backslash)) {
            app.toggle_split_pane();
        }
        let lb_is_video = app.lightbox_image.as_ref().is_some_and(|lb| {
            app.accounts
                .iter()
                .find(|a| a.id == lb.account_id)
                .and_then(|a| a.chats.iter().find(|c| c.id == lb.chat_id))
                .and_then(|c| c.messages.iter().find(|m| m.id == lb.msg_id))
                .is_some_and(crate::app::is_message_video)
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
            if let Some(lb) = app.lightbox_image.as_mut() {
                if !lb_is_video {
                    let old_zoom = lb.zoom.clamp(1.0, crate::ui::modals::LB_MAX_ZOOM);
                    let new_zoom = (old_zoom * 1.25).clamp(1.0, crate::ui::modals::LB_MAX_ZOOM);
                    lb.pan = crate::ui::modals::lightbox_zoom_centered(old_zoom, new_zoom, lb.pan);
                    lb.zoom = new_zoom;
                }
            } else {
                app.settings.zoom_percent = (app.settings.zoom_percent + 1).min(200);
                app.dirty = true;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
            if let Some(lb) = app.lightbox_image.as_mut() {
                if !lb_is_video {
                    let old_zoom = lb.zoom.clamp(1.0, crate::ui::modals::LB_MAX_ZOOM);
                    let new_zoom = (old_zoom / 1.25).clamp(1.0, crate::ui::modals::LB_MAX_ZOOM);
                    if new_zoom <= 1.01 {
                        lb.zoom = 1.0;
                        lb.pan = [0.0, 0.0];
                    } else {
                        lb.pan =
                            crate::ui::modals::lightbox_zoom_centered(old_zoom, new_zoom, lb.pan);
                        lb.zoom = new_zoom;
                    }
                }
            } else {
                app.settings.zoom_percent = app.settings.zoom_percent.saturating_sub(1).max(50);
                app.dirty = true;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
            if let Some(lb) = app.lightbox_image.as_mut() {
                lb.zoom = 1.0;
                lb.pan = [0.0, 0.0];
            } else {
                app.settings.zoom_percent = 100;
                app.dirty = true;
            }
        }
    }

    let web_acc_id = (app.view == MainView::Chats)
        .then(|| {
            app.active_account()
                .filter(|a| a.provider.is_web_app())
                .map(|a| a.id)
        })
        .flatten();

    if let Some(wid) = web_acc_id {
        if ctx.input(|i| i.key_pressed(egui::Key::F5))
            || (ctrl && !alt && ctx.input(|i| i.key_pressed(egui::Key::R)))
        {
            app.reload_teams(wid);
        }
        if !ctrl && alt {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                app.teams.go_back(wid);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                app.teams.go_forward(wid);
            }
        }
    }

    if !ctrl && alt {
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            app.step_active_chat(-1);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            app.step_active_chat(1);
        }
    }

    if ctrl && alt {
        if ctx.input(|i| i.key_pressed(egui::Key::L)) {
            app.lock_now();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
            app.settings.theme = ThemeMode::Obsidian;
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num2)) {
            app.settings.theme = ThemeMode::PitchOled;
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num3)) {
            app.settings.theme = ThemeMode::Light;
            app.dirty = true;
        }
    }
}

fn handle_mobile_edge_swipe_back(app: &mut ObsidianApp, ctx: &egui::Context, is_mobile: bool) {
    if !is_mobile || app.locked || app.lightbox_image.is_some() {
        app.mobile_edge_swipe_start = None;
        return;
    }
    if ctx.dragged_id().is_some() {
        app.mobile_edge_swipe_start = None;
        return;
    }
    let (pressed, released, pos) = ctx.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_released(),
            i.pointer.interact_pos(),
        )
    });
    if pressed {
        app.mobile_edge_swipe_start = pos.filter(|p| p.x <= 20.0);
    }
    if released {
        if let (Some(start), Some(end)) = (app.mobile_edge_swipe_start.take(), pos) {
            let dx = end.x - start.x;
            let dy = (end.y - start.y).abs();
            if dx >= 56.0 && dy < 64.0 {
                let _ = perform_back_navigation(app, ctx, is_mobile);
            }
        }
    }
}
