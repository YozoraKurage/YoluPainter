//! PSD DTO 上の参照合成。画素の式のみ core と共有し、文書モデルには依存しない。
use super::*;
use crate::{Error, Result};
use pigmentra_core::{
    blend::{blend, clip_onto, fade, mix_rgb},
    CoreError, Rgba8,
};
use std::sync::atomic::{AtomicBool, Ordering};
fn mode(m: BlendMode) -> pigmentra_core::BlendMode {
    pigmentra_core::BlendMode::from_index(m as u8).unwrap()
}
fn byte(v: f64) -> u8 {
    (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}
struct Entry<'a> {
    layer: &'a Layer,
    children: Vec<Entry<'a>>,
    clips: Vec<Entry<'a>>,
    /// すぐ上にクリッピングされたレイヤーが 1 枚でもある（見えるかどうかによらない）。通過のグループを分離させる（core の `Entry::clipped_above` と同じ）。
    clipped_above: bool,
    /// 反転・レベル補正のほかの調整は、core の式（表を 1 回だけ作る）で当てる。ほかの調整と変換できない値は None。
    core: Option<pigmentra_core::AdjustmentSettings>,
}
fn entry(l: &Layer) -> Option<Entry<'_>> {
    if !l.visible || l.opacity == 0 {
        return None;
    }
    let children = match &l.kind {
        LayerKind::Group { children, .. } => {
            let p = plan(children);
            if p.is_empty() {
                return None;
            }
            p
        }
        _ => Vec::new(),
    };
    let core = match &l.kind {
        LayerKind::Adjustment(a) if is_core_only(a) => super::bridge::core_adjustment(a).ok(),
        _ => None,
    };
    Some(Entry {
        layer: l,
        children,
        clips: Vec::new(),
        clipped_above: false,
        core,
    })
}
/// core の式で当てる調整（反転・レベル補正のほか）か。色相/彩度も core の f32 の式で当て、文書の合成と同じ値にする。
fn is_core_only(a: &Adjustment) -> bool {
    !matches!(a, Adjustment::Invert | Adjustment::Levels { .. })
}
fn plan(layers: &[Layer]) -> Vec<Entry<'_>> {
    let bottom: Vec<_> = layers.iter().rev().collect();
    let mut p = Vec::new();
    for (i, l) in bottom.iter().enumerate() {
        if i > 0 && l.clipping {
            continue;
        }
        let Some(mut e) = entry(l) else { continue };
        if !matches!(l.kind, LayerKind::Adjustment(_)) {
            for c in bottom.iter().skip(i + 1).take_while(|c| c.clipping) {
                e.clipped_above = true;
                if let Some(c) = entry(c) {
                    e.clips.push(c)
                }
            }
        }
        p.push(e)
    }
    p
}
fn amount(l: &Layer, x: i64, y: i64) -> f64 {
    let opacity = f64::from(l.opacity) / 255.0;
    match &l.mask {
        Some(m) if m.enabled => {
            opacity * (1.0 - f64::from(m.density) / 255.0 * (f64::from(255 - m.at(x, y)) / 255.0))
        }
        _ => opacity,
    }
}
fn pixel(l: &Layer, x: i64, y: i64) -> Rgba8 {
    if let LayerKind::SolidColor([r, g, b]) = l.kind {
        return Rgba8::new(r, g, b, 255);
    }
    let x = x - i64::from(l.left);
    let y = y - i64::from(l.top);
    if x < 0 || y < 0 || x >= i64::from(l.width) || y >= i64::from(l.height) {
        Rgba8::TRANSPARENT
    } else {
        Rgba8::from_slice(&l.pixels_rgba[(y * i64::from(l.width) + x) as usize * 4..])
    }
}
fn evaluate(p: &[Entry], mut below: Rgba8, x: i64, y: i64) -> Rgba8 {
    for e in p {
        let l = e.layer;
        let a = amount(l, x, y);
        if let LayerKind::Adjustment(adj) = &l.kind {
            below = adjust(adj, e.core.as_ref(), below, a, l.blend_mode);
            continue;
        }
        let group = matches!(l.kind, LayerKind::Group { .. });
        if group && l.blend_mode == BlendMode::PassThrough && !e.clipped_above {
            below = fade(below, evaluate(&e.children, below, x, y), a);
            continue;
        }
        let mut g = if group {
            evaluate(&e.children, Rgba8::TRANSPARENT, x, y)
        } else {
            pixel(l, x, y)
        };
        for c in &e.clips {
            let l = c.layer;
            if let LayerKind::Adjustment(adj) = &l.kind {
                g = adjust(adj, c.core.as_ref(), g, amount(l, x, y), l.blend_mode)
            } else {
                let px = if matches!(l.kind, LayerKind::Group { .. }) {
                    evaluate(&c.children, Rgba8::TRANSPARENT, x, y)
                } else {
                    pixel(l, x, y)
                };
                g = clip_onto(g, px, amount(l, x, y), mode(l.blend_mode))
            }
        }
        below = blend(below, g, a, mode(l.blend_mode))
    }
    below
}
/// 1 行ずつ重ねる。行の前に `before_row` を呼び、`Err` ならそこで止める（取消の確かめの間隔はキャンバスの幅の画素。画素ごとの式は 1 つのスレッドで評価する）。
#[doc(hidden)]
pub fn composite_with(d: &Document, mut before_row: impl FnMut() -> Result<()>) -> Result<Vec<u8>> {
    let p = plan(&d.layers);
    let mut out = vec![0; d.width as usize * d.height as usize * 4];
    for y in 0..d.height {
        before_row()?;
        for x in 0..d.width {
            let i = (y as usize * d.width as usize + x as usize) * 4;
            out[i..i + 4].copy_from_slice(
                &evaluate(&p, Rgba8::TRANSPARENT, i64::from(x), i64::from(y)).to_array(),
            )
        }
    }
    Ok(out)
}
/// 取消の旗を行ごとに見て重ねる（立っていたら `Cancelled`）。
#[doc(hidden)]
pub fn composite_cancellable(d: &Document, cancel: Option<&AtomicBool>) -> Result<Vec<u8>> {
    composite_with(d, || {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            Err(Error::Core(CoreError::Cancelled))
        } else {
            Ok(())
        }
    })
}
#[doc(hidden)]
pub fn composite(d: &Document) -> Vec<u8> {
    composite_cancellable(d, None).expect("取消の旗が無ければ止まらない")
}
pub(super) fn matte(p: &mut [u8]) {
    for c in p.as_chunks_mut::<4>().0 {
        let a = f64::from(c[3]) / 255.0;
        let white = 255.0 * (1.0 - a);
        for v in &mut c[..3] {
            *v = (f64::from(*v) * a + white + 0.5).floor().clamp(0.0, 255.0) as u8
        }
    }
}
fn adjust(
    a: &Adjustment,
    core: Option<&pigmentra_core::AdjustmentSettings>,
    c: Rgba8,
    amount: f64,
    m: BlendMode,
) -> Rgba8 {
    if amount <= 0.0 || c.a == 0 {
        return c;
    }
    if is_core_only(a) {
        // core の調整の式で当て、合成モードと量は同じ式で混ぜる（変換できない値は何も変えない）
        return core.map_or(c, |s| s.composite(c, amount, mode(m)));
    }
    let rgb = match *a {
        Adjustment::Invert => [255 - c.r, 255 - c.g, 255 - c.b],
        Adjustment::Levels {
            input_black,
            input_white,
            output_black,
            output_white,
            gamma,
        } => [c.r, c.g, c.b].map(|v| {
            let ib = f64::from(input_black) / 255.0;
            let iw = f64::from(input_white) / 255.0;
            let ob = f64::from(output_black) / 255.0;
            let ow = f64::from(output_white) / 255.0;
            let t = ((f64::from(v) / 255.0 - ib) / (iw - ib))
                .clamp(0.0, 1.0)
                .powf(1.0 / (f64::from(gamma) / 100.0));
            byte(ob + t * (ow - ob))
        }),
        // ほかは上で core の式に任せて戻っている
        _ => [c.r, c.g, c.b],
    };
    // 合成モードと量の混ぜは core の調整レイヤーと同じ式
    mix_rgb(c, Rgba8::new(rgb[0], rgb[1], rgb[2], c.a), amount, mode(m))
}
