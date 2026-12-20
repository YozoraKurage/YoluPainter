//! BIZ UDPGothic 本体で ClearType 向けの `symmetric_rendering` を切り、12 px（100%）の「8」などが欠けないことを確かめる。

use crate::common;
use egui::epaint::text::{HintingTarget, SmoothHinting};
use egui::{vec2, Color32, FontFamily, FontId, Pos2, Rect};
use pigmentra_app::ui::fonts;

#[test]
fn biz_fonts_disable_symmetric_rendering_and_keep_eight_intact() {
    let defs = fonts::definitions();
    for name in [fonts::REGULAR_NAME, fonts::BOLD_NAME] {
        let data = defs.font_data.get(name).expect("bundled font exists");
        assert!(
            matches!(
                data.tweak.hinting_target,
                HintingTarget::Smooth(SmoothHinting {
                    symmetric_rendering: false,
                    ..
                })
            ),
            "{name} should disable symmetric_rendering"
        );
    }

    // 100% (1.0x) 12 px で "8" を描き、上端から下端までの各行が途中で途切れていないことを確かめる。
    let mut h = common::gpu_thread::builder()
        .with_size(vec2(40.0, 28.0))
        .with_pixels_per_point(1.0)
        .renderer(common::shared_gpu::renderer())
        .build_ui(move |ui| {
            let id = egui::Id::new("fonts_set");
            if !ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
                ui.ctx().set_fonts(defs.clone());
                ui.ctx().data_mut(|d| d.insert_temp(id, true));
                ui.ctx().request_repaint();
                return;
            }
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::ZERO, vec2(40.0, 28.0)),
                0.0,
                Color32::from_rgb(0x18, 0x18, 0x1A),
            );
            ui.painter().text(
                egui::pos2(8.0, 14.0),
                egui::Align2::LEFT_CENTER,
                "8",
                FontId::new(12.0, FontFamily::Proportional),
                Color32::from_rgb(0xD9, 0xD9, 0xDC),
            );
        });
    h.run();
    let img = h.render().unwrap();
    let rows: Vec<u8> = (0..img.height())
        .map(|y| {
            (0..img.width())
                .map(|x| img.get_pixel(x, y)[0])
                .max()
                .unwrap()
        })
        .filter(|&luma| luma > 40)
        .collect();
    assert!(rows.len() >= 8, "expected full glyph height, got {rows:?}");
    let min_row = *rows.iter().min().unwrap();
    assert!(
        min_row >= 120,
        "glyph '8' has a broken/dim row (min peak {min_row}): {rows:?}"
    );
}
