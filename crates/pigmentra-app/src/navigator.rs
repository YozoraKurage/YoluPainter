//! 2D キャンバスの全体像と表示範囲。表示操作は文書・履歴を変更しない。
use crate::canvas::{
    display::CanvasDisplay,
    view::{CanvasView, ViewState, MAX_ZOOM, MIN_ZOOM},
};
use crate::{
    engine::Channel,
    state::AppState,
    ui::{theme, widgets},
};
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions};

#[derive(Clone, Default)]
#[doc(hidden)]
pub struct Navigator {
    pub key: Option<(u128, u64, u64, Channel, crate::engine::LayerSetId)>,
    pub texture: Option<TextureHandle>,
    drag_offset: Option<(f64, f64)>,
}

impl Navigator {
    #[doc(hidden)]
    pub fn sync(&mut self, ctx: &egui::Context, app: &AppState) {
        let key = (
            app.session.doc.id(),
            app.session.doc_epoch(),
            app.session.doc.revision(),
            app.m2.display_channel,
            app.layer_set(),
        );
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.drag_offset = None;
        // 2D のキャンバスと同じ、今のレイヤーセットの合成
        self.texture = CanvasDisplay::thumbnail_in(
            &app.session.doc,
            app.m2.display_channel,
            Some(app.layer_set()),
        )
        .ok()
        .map(|image| ctx.load_texture("navigator-image", image, TextureOptions::LINEAR));
    }
}

#[doc(hidden)]
pub fn outline(view: &CanvasView, viewport: Rect, miniature: &CanvasView) -> [Pos2; 4] {
    [
        viewport.left_top(),
        viewport.right_top(),
        viewport.right_bottom(),
        viewport.left_bottom(),
    ]
    .map(|p| {
        let (x, y) = view.to_canvas(p);
        miniature.to_screen(x, y)
    })
}

#[doc(hidden)]
pub fn center_on(state: &mut ViewState, viewport: Rect, size: (u32, u32), at: (f64, f64)) {
    let p = state.view(viewport, size.0, size.1).to_screen(at.0, at.1);
    let delta = viewport.center() - p;
    if delta.length_sq() > 1e-8 {
        state.pan += delta;
    }
}

/// 独立したタブ。キャッシュとドラッグの状態は egui の一時状態に置く。
pub fn show(ui: &mut egui::Ui, app: &mut AppState) {
    let id = ui.make_persistent_id("navigator-state");
    let mut nav = ui
        .ctx()
        .data_mut(|d| d.get_temp::<Navigator>(id))
        .unwrap_or_default();
    nav.sync(ui.ctx(), app);
    let width = ui.available_width().max(1.0);
    let height = (ui.available_height() - 92.0).clamp(32.0, 256.0);
    let (area, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Image,
            true,
            app.lang.t("navigator-navigator"),
        )
    });
    let size = (app.session.doc.width(), app.session.doc.height());
    let miniature = ViewState::default().view(area.shrink(4.0), size.0, size.1);
    let image = miniature.image;
    let painter = ui.painter_at(area);
    // 透明部分にも位置が分かるよう、キャンバスと同じ市松を重ねる。
    for y in 0..(image.height() / 8.0).ceil() as usize {
        for x in 0..(image.width() / 8.0).ceil() as usize {
            let r = Rect::from_min_size(
                image.min + vec2(x as f32 * 8.0, y as f32 * 8.0),
                vec2(8.0, 8.0),
            )
            .intersect(image);
            painter.rect_filled(
                r,
                0.0,
                if (x + y) % 2 == 0 {
                    theme::CHECKER_LIGHT
                } else {
                    theme::CHECKER_DARK
                },
            );
        }
    }
    if let Some(texture) = &nav.texture {
        painter.image(
            texture.id(),
            image,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if let Some(viewport) = app.ui.canvas_rect.filter(|r| r.is_positive()) {
        let view = app.view.view(viewport, size.0, size.1);
        if (response.is_pointer_button_down_on() || response.clicked())
            && !app.is_stroking()
            && !app.dock_grabbed()
        {
            if let Some(p) = response.interact_pointer_pos() {
                let at = miniature.to_canvas(p);
                let offset = *nav.drag_offset.get_or_insert_with(|| {
                    if viewport.contains(view.to_screen(at.0, at.1)) {
                        let center = view.to_canvas(viewport.center());
                        (center.0 - at.0, center.1 - at.1)
                    } else {
                        (0.0, 0.0)
                    }
                });
                let previous = app.view;
                center_on(
                    &mut app.view,
                    viewport,
                    size,
                    (at.0 + offset.0, at.1 + offset.1),
                );
                if app.view != previous {
                    ui.ctx().request_repaint();
                }
            }
        } else {
            nav.drag_offset = None;
        }
        let corners = outline(
            &app.view.view(viewport, size.0, size.1),
            viewport,
            &miniature,
        );
        painter.add(egui::Shape::closed_line(
            corners.to_vec(),
            Stroke::new(3.0, Color32::BLACK),
        ));
        painter.add(egui::Shape::closed_line(
            corners.to_vec(),
            Stroke::new(1.0, theme::ACCENT),
        ));
    }
    // 描いている間も、操作の部品は描き始める前の見た目のまま（押せないことは、下で本当の `enabled` で守る）
    let enabled = app.ui.canvas_rect.is_some() && !app.is_stroking();
    let shown = widgets::look_enabled(ui, ui.make_persistent_id("navigator.controls"), enabled);
    ui.add_enabled_ui(shown, |ui| {
        let viewport = app.ui.canvas_rect.unwrap_or(area);
        let fit = (viewport.width() / size.0 as f32).min(viewport.height() / size.1 as f32);
        let mut zoom = app.view.zoom;
        if ui
            .add(
                egui::Slider::new(&mut zoom, MIN_ZOOM..=MAX_ZOOM)
                    .logarithmic(true)
                    .clamping(egui::SliderClamping::Edits)
                    .text(app.lang.t("navigator-zoom"))
                    .custom_formatter(|v, _| format!("{:.0}%", v * fit as f64 * 100.0))
                    .custom_parser(|text| {
                        let text = text.trim();
                        let percent = text
                            .strip_suffix('%')
                            .unwrap_or(text)
                            .trim()
                            .parse::<f64>()
                            .ok()?;
                        let zoom = percent / (fit as f64 * 100.0);
                        zoom.is_finite().then_some(zoom)
                    }),
            )
            .changed()
            && enabled
        {
            app.view.zoom_to(zoom, None, viewport);
            ui.ctx().request_repaint();
        }
        let mut angle = app.view.angle;
        if ui
            .add(
                egui::Slider::new(&mut angle, -180.0..=180.0)
                    .suffix("°")
                    .text(app.lang.t("navigator-rotation")),
            )
            .changed()
            && enabled
        {
            app.view.set_angle(angle);
            ui.ctx().request_repaint();
        }
        ui.horizontal(|ui| {
            for (i, icon, label) in [
                (0, "flip", app.lang.t("navigator-flip-horizontally")),
                (1, "arrow_maximize", app.lang.t("navigator-fit-canvas")),
                (2, "target", "100%"),
                (3, "restart_alt", app.lang.t("navigator-reset-rotation")),
            ] {
                let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                if widgets::icon_button(
                    ui,
                    r,
                    i,
                    icon,
                    label,
                    i == 0 && app.view.flip,
                    enabled,
                    18.0,
                )
                .clicked()
                {
                    match i {
                        0 => app.view.flip_horizontally(),
                        1 => app.view.fit(),
                        2 => app.view.actual_size(viewport, size.0, size.1),
                        _ => app.view.set_angle(0.0),
                    }
                    ui.ctx().request_repaint();
                }
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, nav));
}
