//! 効果のつなぎ目の試験のツール: 効果をひと通り持つ文書（`rig`）と 2D のパス。人工データだけ。
use super::attach_support::*;
use pigmentra_core::paths::{render_canvas, CanvasPath, CanvasPoint, Options, PathBrush};
use pigmentra_core::{BrushSettings, Channel, Rgba8};

pub fn path_points(shift: f64) -> CanvasPath {
    CanvasPath {
        style: Default::default(),
        id: 0x77,
        channel: Channel::Color,
        brush: PathBrush(
            BrushSettings {
                radius: 3.0,
                spacing: 0.17,
                color: Rgba8::new(201, 37, 89, 219),
                ..BrushSettings::default()
            },
            pigmentra_core::PressureSwitches::default(),
        ),
        points: vec![
            CanvasPoint::new(4.5 + shift, 7.25, 0.3).unwrap(),
            CanvasPoint::new(29.5, 21.5 - shift, 0.9).unwrap(),
            CanvasPoint::new(37.25, 5.75, 0.55).unwrap(),
        ],
        material: None,
    }
}

pub fn rendered(path: &CanvasPath) -> Vec<(Channel, pigmentra_core::Surface)> {
    render_canvas(
        path,
        &Options {
            width: W,
            height: H,
            tile_size: 8,
            ..Options::default()
        },
    )
    .unwrap()
    .channels
}
