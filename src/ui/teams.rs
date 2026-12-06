use egui::{CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui, vec2};

use crate::app::ObsidianApp;
use crate::teams::{TeamsStatus, normalize_teams_url};
use crate::theme::{Palette, paint_provider_badge};

/// Renders any web-based messaging app (Teams, Telegram, Discord, Slack, Messenger,
/// Instagram, Google Messages, Apple Messages, or Custom Web App) **directly inside
/// the OnyxHub window** using a built-in embedded WebView — full-bleed with zero address bar.
pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let Some(acc_snapshot) = app.active_account().map(|a| {
        (
            a.id,
            a.provider,
            a.name.clone(),
            a.color(),
            a.enabled,
            a.teams_url.clone(),
        )
    }) else {
        return;
    };

    let (acc_id, provider, acc_name, acc_color, acc_enabled, acc_url) = acc_snapshot;
    let default_url = if acc_url.trim().is_empty() {
        provider.default_url().to_owned()
    } else {
        acc_url.clone()
    };
    let status = app.teams_status(acc_id);
    let mut do_retry = false;
    let prov_label = provider.label();

    // Full-Bleed Embedded WebView Canvas (matches WhatsApp's clean chrome; navigation/reload live on the rail menu & shortcuts)
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();

            if !acc_enabled {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "'{acc_name}' is disabled. Enable it in Accounts to load {prov_label}."
                        ))
                        .size(14.0)
                        .color(palette.secondary),
                    );
                });
                return;
            }

            if let TeamsStatus::Error(err) = &status {
                let card_rect = egui::Rect::from_center_size(
                    canvas.center(),
                    vec2(
                        (canvas.width() - 24.0).min(440.0).max(160.0),
                        (canvas.height() - 24.0).min(260.0).max(140.0),
                    ),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.0, palette.danger))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(22))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 10.0;
                                ui.label(
                                    RichText::new(format!("Could not load {prov_label} in-app"))
                                        .size(16.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(RichText::new(err).size(12.0).color(palette.danger));
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Retry Loading")
                                                .size(13.0)
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    do_retry = true;
                                }
                            });
                        });
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                        paint_provider_badge(
                            ui.painter(),
                            r.center(),
                            24.0,
                            provider,
                            acc_color,
                            true,
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Loading {prov_label} inside OnyxHub…"))
                                .size(14.0)
                                .color(palette.secondary),
                        );
                    });
                });

                app.desired_webview = Some((acc_id, normalize_teams_url(&default_url), canvas));
            }
        });

    if do_retry {
        app.teams.stop(acc_id);
    }
}
