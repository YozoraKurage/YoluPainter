use pigmentra_core::{BlendMode, Channel, Document, Rgba8, TileCoord};
#[path = "support/gpu_lease.rs"]
mod gpu_lease;
#[path = "support/require_gpu.rs"]
mod require_gpu;
use pigmentra_gpu::{GpuPainter, Options};
fn gpu() -> Option<GpuPainter> {
    gpu_lease::lease();
    match GpuPainter::new(Options::default()) {
        Ok(g) => {
            eprintln!("GPU テスト: {:?}", g.adapter_info());
            Some(g)
        }
        Err(e) => {
            assert!(
                e.to_string().starts_with("GPU 利用不可:"),
                "GPU 実装の初期化失敗: {e}"
            );
            require_gpu::skipped("GPU テスト", &e.to_string());
            None
        }
    }
}
fn coords(d: &Document) -> Vec<TileCoord> {
    (0..d.height().div_ceil(d.tile_size()))
        .flat_map(|y| (0..d.width().div_ceil(d.tile_size())).map(move |x| TileCoord::new(x, y)))
        .collect()
}
fn diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}
fn compare(g: &mut GpuPainter, d: &Document, c: &[TileCoord], tolerance: u8) -> u8 {
    let r = g.composite_tiles(d, Channel::Color, c).unwrap();
    assert!(r.is_current(d));
    let mut max = 0;
    for t in r.tiles {
        max = max.max(diff(&d.composite(t.rect).unwrap(), &t.pixels));
    }
    assert!(max <= tolerance, "最大差 {max} > {tolerance}");
    max
}
#[test]
fn all_modes_stack_and_clip() {
    let Some(mut g) = gpu() else { return };
    for mode in BlendMode::LAYER_MODES {
        let mut worst = 0;
        for clip in [false, true] {
            for opacity in [0.0, 0.37, 0.85, 1.0] {
                let mut d = Document::with_tile_size(67, 35, 16).unwrap();
                let a = d.add_layer("下地").unwrap();
                let b = d.add_layer("上").unwrap();
                let mut seed = 0x12345678u32;
                let mut byte = || {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                };
                for y in 0..35 {
                    for x in 0..67 {
                        let alpha = [0, 1, 90, 120, 254, 255][(x % 6) as usize];
                        d.set_pixel(a, x, y, Rgba8::new(byte(), byte(), byte(), alpha))
                            .unwrap();
                        d.set_pixel(
                            b,
                            x,
                            y,
                            Rgba8::new(byte(), byte(), byte(), [0, 1, 90, 255][(y % 4) as usize]),
                        )
                        .unwrap();
                    }
                }
                d.set_layer_blend_mode(b, mode).unwrap();
                d.set_layer_opacity(b, opacity, false).unwrap();
                d.set_layer_clipping(b, clip).unwrap();
                worst = worst.max(compare(&mut g, &d, &coords(&d), 1));
            }
        }
        eprintln!("合成 {mode:?}: 最大差 {worst}");
    }
}
