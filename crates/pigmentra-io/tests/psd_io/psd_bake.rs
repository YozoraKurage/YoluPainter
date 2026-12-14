//! PSD の焼き込み書き出し（チャンネル × 方式）。機能ごとに: 文書を作る → 計画（注記）→ 構築 → 書く → 読み戻す（EditableRaster・診断は注記だけ）
//! → 読み戻した合成が書き出したチャンネルの今の合成と全バイト一致。焼いたレイヤーの名前・属性・並びが元と同じで、文書は 1 バイトも変わらない。
//! Photoshop・CLIP STUDIO の実物では確かめていない（読み直しはこの crate の読みだけ）。
use crate::attach_support;
use attach_support::*;
use pigmentra_core::curve::{Curve, CurvePoint};
use pigmentra_core::generator::{self, anchor::ReadMode, ColorStop, OpacityStop, Ramp, Settings};
use pigmentra_core::{
    AdjustmentSettings, AnchorId, AnchorPlacement, BlendMode as CoreBlend, BrightnessContrast,
    Channel, ChannelBlend, ChannelInfo, ChannelKind, ColorBalance, ColorSpace, Document,
    EffectSettings, FilterId, FilterSpec, FilterTarget, GradientMap, LayerId,
    LayerKind as CoreKind, NormalSettings, NormalYDirection, Posterize, Rgba8, Threshold,
    ToneChannel, ToneCurves,
};
use pigmentra_io::psd::{
    self, BlendMode, CompatibilityMode as Mode, Document as Psd, ExportControl, ExportMode,
    ExportNote, ExportOptions, Exported, Layer, LayerKind, Limits, NoteAction, Refusal,
};
use pigmentra_io::NativeDocument;

// ───────── ツール ─────────

fn options(channel: Channel) -> ExportOptions {
    ExportOptions::new(channel, ExportMode::Bake)
}

/// 計画 → 構築。計画と構築の注記は同じ。
fn exported(d: &Document, channel: Channel) -> Exported {
    let ctl = ExportControl::default();
    let plan = psd::plan_export(d, &options(channel), &ctl).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let out = plan.build(d, &ctl).unwrap();
    assert_eq!(out.notes, plan.notes, "計画と構築の注記");
    out
}

/// 文書の写し（アプリが別のスレッドへ渡すもの）から書いても、文書そのものから書いたのと同じ PSD になる（評価のキャッシュ・Anchor の署名を写さない写しでも）。
fn assert_same_from_a_snapshot(d: &Document, channel: Channel, out: &Exported) {
    let copy = d.capture_snapshot().unwrap();
    let again = exported(&copy, channel);
    assert_eq!(again.document, out.document, "写しからの書き出し");
    assert_eq!(again.notes, out.notes);
}

/// 書いて、読み戻して core の文書へ。EditableRaster で、診断は注記（NotCarriedIntoExport・CompositeDiffers）だけ。
fn read_back(psd: &Psd) -> Document {
    let bytes = psd::write(psd, &Limits::default()).unwrap();
    let read = psd::read(&bytes, &Limits::default()).unwrap();
    assert_eq!(
        read.mode(),
        Mode::EditableRaster,
        "{:?}",
        read.diagnostics()
    );
    assert!(
        read.diagnostics().iter().all(|d| d.is_informational()),
        "{:?}",
        read.diagnostics()
    );
    read.to_core().unwrap()
}

fn look(d: &Document, c: Channel) -> Vec<u8> {
    d.composite_channel(c, d.bounds()).unwrap()
}

/// 丸め（刻みへ寄せた・値のカーブを停止点へ展開した）の注記か。
fn is_rounding(action: &NoteAction) -> bool {
    matches!(
        action,
        NoteAction::Rounded { .. } | NoteAction::ExpandedGradientCurve { .. }
    )
}

/// 丸めの注記の、合成の最大の差。
fn rounding_diff(action: &NoteAction) -> Option<u8> {
    match action {
        NoteAction::Rounded { max_diff, .. }
        | NoteAction::ExpandedGradientCurve { max_diff, .. } => Some(*max_diff),
        _ => None,
    }
}

/// 刻みへ丸めた調整があれば、その設定だけを（読み戻した PSD の値で）替えた写しの、書き出したチャンネルの合成。丸めた調整が無ければ今の合成。
/// 調整はレイヤーの名前で引く（名前が重ならない文書で）。
fn rounded_look(d: &Document, channel: Channel, out: &Exported, back: &Document) -> Vec<u8> {
    let replaced: Vec<(LayerId, AdjustmentSettings)> = out
        .notes
        .iter()
        .filter(|n| is_rounding(&n.action))
        .map(|n| {
            let written = back.layers().iter().find(|l| l.name() == n.layer);
            let settings = written
                .and_then(|l| l.adjustment())
                .unwrap_or_else(|| panic!("読み戻した調整「{}」が無い", n.layer));
            (id_of(d, &n.layer), settings.clone())
        })
        .collect();
    if replaced.is_empty() {
        look(d, channel)
    } else {
        look(&d.with_adjustments_replaced(&replaced).unwrap(), channel)
    }
}

/// `round_trip` で、各バイトの差が `tolerance` までなら一致とする。反転したマスクを画素に焼くと、マスクの値の反転が `1 - h` と `(255 - 隠す量) / 255` の
/// 浮動小数の最後の桁で違い、まれに 1 画素が 1 ずれる（`inverted_mask_can_differ_in_the_last_digit`）。それ以外は全バイト一致。
fn round_trip_within(d: &Document, channel: Channel, tolerance: u8) -> (Exported, Document) {
    let out = exported(d, channel);
    let back = read_back(&out.document);
    let want = rounded_look(d, channel, &out, &back);
    let got = look(&back, Channel::Color);
    let off = want
        .iter()
        .zip(&got)
        .filter(|(a, b)| a.abs_diff(**b) > tolerance)
        .count();
    assert_eq!(
        off, 0,
        "読み戻した合成が {channel:?} の合成と違う（許す差 {tolerance}）"
    );
    if tolerance > 0 {
        let differing = want.iter().zip(&got).filter(|(a, b)| a != b).count();
        assert!(
            differing * 100 <= want.len(),
            "ずれがまれでない: {differing} / {}",
            want.len()
        );
    }
    (out, back)
}

/// レイヤーに反転したマスクがあるか（焼くと、合成の最後の桁がずれ得る）。
fn has_inverted_mask(d: &Document) -> bool {
    d.layers()
        .iter()
        .any(|l| l.mask().is_some_and(|m| m.inverted()))
}

fn find_in<'a>(l: &'a Layer, name: &str) -> Option<&'a Layer> {
    if l.name == name {
        return Some(l);
    }
    match &l.kind {
        LayerKind::Group { children, .. } => children.iter().find_map(|c| find_in(c, name)),
        _ => None,
    }
}

/// PSD のレイヤーの画素をキャンバスの大きさ（下から上）に広げる（外は透明）。
fn expand(l: &Layer, width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    for r in 0..l.height {
        let y_up = height as i64 - 1 - (i64::from(l.top) + i64::from(r));
        for c in 0..l.width {
            let x = i64::from(l.left) + i64::from(c);
            if (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y_up) {
                let to = ((y_up as u32 * width + x as u32) * 4) as usize;
                let from = ((r * l.width + c) * 4) as usize;
                out[to..to + 4].copy_from_slice(&l.pixels_rgba[from..from + 4]);
            }
        }
    }
    out
}

/// 行（`row_bytes` バイト）の並びを上下に入れ替える。
fn rows_reversed(bytes: &[u8], row_bytes: usize) -> Vec<u8> {
    bytes
        .chunks_exact(row_bytes)
        .rev()
        .flatten()
        .copied()
        .collect()
}

/// 完全に透明な画素の RGB を 0 にそろえる（合成は透明の下の色を持たない）。
fn quiet(mut bytes: Vec<u8>) -> Vec<u8> {
    for p in bytes.as_chunks_mut::<4>().0 {
        if p[3] == 0 {
            p.fill(0);
        }
    }
    bytes
}

/// 文書の状態（正本のバイト・版・Undo・確保量・Color の合成）。書き出しの前後で 1 バイトも変わらない。
fn state(d: &Document) -> (Vec<u8>, u64, usize, bool, u64, Vec<u8>) {
    (
        NativeDocument::from_core(d).unwrap().to_bytes(),
        d.revision(),
        d.undo_count(),
        d.can_redo(),
        d.allocated_bytes(),
        look(d, Channel::Color),
    )
}

fn blur(d: &mut Document, layer: LayerId, channels: &[Channel]) -> FilterId {
    d.add_filter(
        layer,
        FilterTarget::Content,
        FilterSpec::new(EffectSettings::blur(3)).channels(channels),
    )
    .unwrap()
}

/// レイヤーの PSD での属性（書き出すチャンネルの値）: 名前・不透明度・モード・クリッピング・ロック・表示。
type Attrs = (String, u8, BlendMode, bool, u32, bool);
fn attrs(l: &Layer) -> Attrs {
    (
        l.name.clone(),
        l.opacity,
        l.blend_mode,
        l.clipping,
        l.locks,
        l.visible,
    )
}

// ───────── レイヤーの中身のフィルター・Generator ─────────

// ───────── マスク ─────────

// ───────── 塗りつぶし ─────────

// ───────── Anchor・パス ─────────

// ───────── クリッピングされたグループ ─────────

// ───────── 刻みの間の調整 ─────────

// ───────── 色調補正 6 種の刻みの間 ─────────

fn curve_of(points: &[(f64, f64)]) -> Curve {
    Curve::new(points.iter().map(|&(x, y)| CurvePoint { x, y }).collect()).unwrap()
}
fn color_stop(position: f64, midpoint: f64, rgb: [u8; 3]) -> ColorStop {
    ColorStop {
        position,
        color: Rgba8::new(rgb[0], rgb[1], rgb[2], 255),
        midpoint,
    }
}
fn opacity_stop(position: f64, opacity: f64, midpoint: f64) -> OpacityStop {
    OpacityStop {
        position,
        opacity,
        midpoint,
    }
}
fn flat_opacities() -> Vec<OpacityStop> {
    vec![opacity_stop(0.0, 1.0, 0.5), opacity_stop(1.0, 1.0, 0.5)]
}
fn gradient_map(
    colors: Vec<ColorStop>,
    opacities: Vec<OpacityStop>,
    curve: Option<&[(f64, f64)]>,
    reverse: bool,
) -> AdjustmentSettings {
    let curve = curve.map(|c| c.iter().map(|&(x, y)| CurvePoint { x, y }).collect());
    AdjustmentSettings::gradient_map(GradientMap::new(
        Ramp::new(colors, opacities, curve).unwrap(),
        reverse,
    ))
}

// ───────── チャンネルごと ─────────

// ───────── Normal ─────────

/// 緑を反転する（`quiet` した値の向きを替える。透明な画素は RGB を持たないので触らない）。
fn flipped(mut v: Vec<u8>) -> Vec<u8> {
    for p in v.as_chunks_mut::<4>().0 {
        if p[3] != 0 {
            p[1] = 255 - p[1]
        }
    }
    v
}

fn id_of(d: &Document, name: &str) -> LayerId {
    d.layers().iter().find(|l| l.name() == name).unwrap().id()
}

// ───────── 平らに 1 枚 ─────────

// ───────── 文書・予算・取消 ─────────

// ───────── 乱数で組んだ文書 ─────────

/// 種から 1 つの文書を組む: ラスター・塗りつぶし・調整・グループを重ね、レイヤーごとに不透明度（1/255 の刻み）・合成モード・表示・クリッピング・
/// チャンネルごとの合成・マスク（反転・フィルター）・内容のフィルター・Generator・Anchor を乱数で付ける。PSD の刻みに乗る調整だけ（丸めは別の試験）。
fn random_document(seed: u64) -> (Document, Channel) {
    let mut rng = Rng(seed);
    let mut d = Document::with_tile_size(W, H, 8).unwrap();
    d.set_filter_block_pixels(16).unwrap();
    d.set_effect_inputs(inputs(0)).unwrap();
    let user = d
        .add_channel(ChannelInfo {
            name: "Custom".into(),
            kind: ChannelKind::Scalar,
            color_space: ColorSpace::Linear,
            default: Rgba8::new(0, 0, 0, 255),
        })
        .unwrap();
    let channels = [
        Channel::Color,
        Channel::Roughness,
        Channel::Height,
        Channel::Normal,
        user,
    ];
    let modes = [
        CoreBlend::Normal,
        CoreBlend::Multiply,
        CoreBlend::Screen,
        CoreBlend::Overlay,
        CoreBlend::Difference,
    ];
    let steps = [255u32, 200, 128, 64, 255, 255];
    let mut ids: Vec<LayerId> = Vec::new();
    let mut anchors: Vec<AnchorId> = Vec::new();
    for n in 0..3 + rng.below(5) {
        let id = match rng.below(10) {
            0 | 1 => {
                let translucent = rng.below(2) == 0;
                let a = if translucent {
                    90 + rng.below(100) as u8
                } else {
                    255
                };
                let id = d
                    .add_fill_layer(
                        &format!("塗り{n}"),
                        &[
                            (
                                Channel::Color,
                                Rgba8::new(rng.below(256) as u8, 120, 200, a),
                            ),
                            (Channel::Roughness, Rgba8::new(90, 90, 90, a)),
                            (Channel::Normal, Rgba8::new(100, 60, 240, a)),
                            (user, Rgba8::new(70, 70, 70, a)),
                        ],
                        None,
                    )
                    .unwrap();
                if rng.below(3) == 0 {
                    d.set_fill_image(id, Channel::Color, Some(image(0)))
                        .unwrap();
                }
                id
            }
            2 => {
                let settings = match rng.below(14) {
                    0 => AdjustmentSettings::invert(),
                    1 => AdjustmentSettings::levels(
                        20.0 / 255.0,
                        230.0 / 255.0,
                        1.37,
                        10.0 / 255.0,
                        240.0 / 255.0,
                    )
                    .unwrap(),
                    2 => AdjustmentSettings::hue_saturation(-73.0, 0.42, -0.18).unwrap(),
                    // 刻みの間（PSD の刻みへ丸める。読み戻した合成は丸めた設定の合成と比べる）
                    3 => AdjustmentSettings::levels(0.3, 0.9, 1.234, 0.05, 0.97).unwrap(),
                    4 => AdjustmentSettings::hue_saturation(10.5, 0.333, -0.123).unwrap(),
                    // 色調補正の 6 種（刻みの上のものと、刻みの間・値のカーブのもの）
                    5 => AdjustmentSettings::tone_curve(ToneCurves::identity().with_curve(
                        ToneChannel::Composite,
                        curve_of(&[(0.0, 0.0), (64.0 / 255.0, 100.0 / 255.0), (1.0, 1.0)]),
                    )),
                    6 => AdjustmentSettings::tone_curve(
                        ToneCurves::identity()
                            .with_curve(
                                ToneChannel::Composite,
                                curve_of(&[(0.0, 0.05), (0.301, 0.31), (0.702, 0.65), (1.0, 0.97)]),
                            )
                            .with_curve(
                                ToneChannel::Green,
                                curve_of(&[(0.0, 0.0), (0.02, 0.101), (0.04, 0.202), (1.0, 1.0)]),
                            ),
                    ),
                    7 => AdjustmentSettings::color_balance(
                        ColorBalance::new(
                            [10.0, -20.0, 0.0],
                            [0.0, 30.0, -15.0],
                            [5.0, 0.0, 40.0],
                            true,
                        )
                        .unwrap(),
                    ),
                    8 => AdjustmentSettings::color_balance(
                        ColorBalance::new(
                            [10.4, -20.6, 0.0],
                            [0.5, 30.2, -15.5],
                            [5.0, 0.0, 40.0],
                            false,
                        )
                        .unwrap(),
                    ),
                    9 => AdjustmentSettings::brightness_contrast(
                        BrightnessContrast::new(rng.below(60) as f64 - 20.0 + 0.5, 20.0).unwrap(),
                    ),
                    10 => AdjustmentSettings::threshold(
                        Threshold::new(1 + rng.below(255) as u32).unwrap(),
                    ),
                    11 => AdjustmentSettings::posterize(
                        Posterize::new(2 + rng.below(8) as u32).unwrap(),
                    ),
                    12 => gradient_map(
                        vec![
                            color_stop(0.0, 0.5, [20, 10, 80]),
                            color_stop(0.3, 0.333, [220, 60, 30]),
                            color_stop(1.0, 0.5, [250, 240, 160]),
                        ],
                        vec![opacity_stop(0.0, 1.0, 0.5), opacity_stop(1.0, 0.5, 0.5)],
                        None,
                        rng.below(2) == 0,
                    ),
                    _ => gradient_map(
                        vec![
                            color_stop(0.0, 0.5, [20, 10, 80]),
                            color_stop(1.0, 0.5, [250, 240, 160]),
                        ],
                        flat_opacities(),
                        Some(&[(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)]),
                        rng.below(2) == 0,
                    ),
                };
                d.add_adjustment_layer(&format!("調整{n}"), settings, None, None)
                    .unwrap()
            }
            _ => {
                let id = d.add_layer(&format!("レイヤー{n}")).unwrap();
                for c in channels {
                    if c == Channel::Color || rng.below(2) == 0 {
                        paint(
                            &mut d,
                            id,
                            c,
                            (seed as u32).wrapping_add(n as u32 * 7 + c.index() as u32),
                        );
                    }
                }
                id
            }
        };
        let layer_kind = d.layer(id).unwrap().kind();
        d.set_layer_opacity(id, f64::from(steps[rng.below(steps.len())]) / 255.0, false)
            .unwrap();
        if layer_kind != CoreKind::Adjustment {
            d.set_layer_blend_mode(id, modes[rng.below(modes.len())])
                .unwrap();
        } else if rng.below(3) == 0 {
            d.set_layer_blend_mode(id, CoreBlend::Multiply).unwrap();
        }
        if rng.below(10) == 0 {
            d.set_layer_visible(id, false).unwrap();
        }
        if rng.below(10) < 3 && !ids.is_empty() {
            d.set_layer_clipping(id, true).unwrap();
        }
        // そのチャンネルでは有効でないレイヤー（そのチャンネルの PSD では隠したレイヤーになる）
        if rng.below(10) < 2 {
            let off = [Channel::Roughness, Channel::Normal, Channel::Height, user];
            d.set_channel_enabled(id, off[rng.below(off.len())], false)
                .unwrap();
        }
        if rng.below(10) < 2 {
            d.set_channel_blend(
                id,
                Channel::Roughness,
                ChannelBlend::new(Some(CoreBlend::Screen), Some(128.0 / 255.0)),
                false,
            )
            .unwrap();
        }
        if rng.below(10) < 3 {
            d.add_layer_mask(id).unwrap();
            for y in (rng.below(H as usize) as u32..H).step_by(5) {
                for x in 0..W {
                    d.set_mask_pixel(id, x, y, (x * 6) as u8).unwrap();
                }
            }
            if rng.below(2) == 0 {
                d.set_layer_mask_inverted(id, true).unwrap();
            }
            if rng.below(3) == 0 {
                d.add_filter(
                    id,
                    FilterTarget::Mask,
                    FilterSpec::new(EffectSettings::noise(0.5, rng.below(9) as i32, true)),
                )
                .unwrap();
            }
            if rng.below(6) == 0 {
                d.set_layer_mask_density(id, 128.0 / 255.0, false).unwrap();
            }
            if rng.below(8) == 0 {
                d.set_layer_mask_enabled(id, false).unwrap();
            }
        }
        if matches!(layer_kind, CoreKind::Raster | CoreKind::Fill) {
            match rng.below(7) {
                0 => {
                    blur(&mut d, id, &[Channel::Color]);
                }
                4 => {
                    blur(&mut d, id, &[Channel::Normal]);
                }
                1 => {
                    d.add_filter(
                        id,
                        FilterTarget::Content,
                        FilterSpec::new(EffectSettings::noise(0.3, 4, true))
                            .channels(&[Channel::Color, Channel::Height]),
                    )
                    .unwrap();
                }
                2 => {
                    let f = d
                        .add_filter(
                            id,
                            FilterTarget::Content,
                            FilterSpec::new(EffectSettings::blur(2))
                                .channels(&[Channel::Roughness]),
                        )
                        .unwrap();
                    if rng.below(2) == 0 {
                        d.set_filter_enabled(id, f, false).unwrap();
                    }
                }
                3 => {
                    let mut wear = Settings::new(generator::Kind::EdgeWear);
                    wear.blend = generator::Blend::Multiply;
                    d.add_filter(
                        id,
                        FilterTarget::Content,
                        FilterSpec::new(EffectSettings::generator(wear))
                            .channels(&[Channel::Color, Channel::Height]),
                    )
                    .unwrap();
                }
                _ => {}
            }
            if rng.below(6) == 0 {
                if let Ok(a) = d.add_anchor(id, AnchorPlacement::Layer, None, None) {
                    anchors.push(a);
                }
            }
        }
        if layer_kind == CoreKind::Raster && !anchors.is_empty() && rng.below(5) == 0 {
            let mut g = Settings::new(generator::Kind::Anchor);
            g.blend = generator::Blend::Multiply;
            if let Ok(stage) = d.add_filter(
                id,
                FilterTarget::Content,
                FilterSpec::new(EffectSettings::generator(g)).channels(&[Channel::Color]),
            ) {
                let a = anchors[rng.below(anchors.len())];
                let _ = d.set_generator_anchor(
                    id,
                    stage,
                    Some(a),
                    Channel::Color,
                    ReadMode::Value,
                    false,
                );
            }
        }
        ids.push(id);
        // ときどき直前の数枚をグループにする（クリッピングされたグループも）
        if ids.len() >= 2 && rng.below(4) == 0 {
            let take = 2.min(ids.len());
            let members: Vec<LayerId> = ids.split_off(ids.len() - take);
            if members
                .iter()
                .all(|m| d.layer(*m).unwrap().parent().is_none())
            {
                let g = d.group_layers(&members, &format!("組{n}")).unwrap();
                match rng.below(4) {
                    0 => d.set_layer_clipping(g, true).unwrap(),
                    1 => d.set_layer_blend_mode(g, CoreBlend::Multiply).unwrap(),
                    _ => {}
                }
                d.set_layer_opacity(g, f64::from(steps[rng.below(steps.len())]) / 255.0, false)
                    .unwrap();
                ids.push(g);
            } else {
                ids.extend(members);
            }
        }
    }
    (d, user)
}

/// 書き出して読み戻した合成が、書き出したチャンネルの今の合成と違うか。
fn mismatch(d: &Document, channel: Channel) -> bool {
    let ctl = ExportControl::default();
    let Ok(plan) = psd::plan_export(d, &options(channel), &ctl) else {
        return false;
    };
    let Ok(out) = plan.build(d, &ctl) else {
        return false;
    };
    let bytes = psd::write(&out.document, &Limits::default()).unwrap();
    let Ok(back) = psd::read(&bytes, &Limits::default()).unwrap().to_core() else {
        return false;
    };
    let tolerance = u8::from(has_inverted_mask(d));
    rounded_look(d, channel, &out, &back)
        .iter()
        .zip(&look(&back, Channel::Color))
        .any(|(a, b)| a.abs_diff(*b) > tolerance)
}

/// 食い違う文書からレイヤーを 1 つずつ外して、食い違いが残るかぎり小さくし、レイヤーの一覧にして返す（食い違ったときの調べ物のツール）。
fn minimal_mismatch(d: &Document, channel: Channel) -> String {
    let mut d = d.capture_snapshot().unwrap();
    'again: loop {
        for l in d.layers().to_vec() {
            let mut t = d.capture_snapshot().unwrap();
            if t.remove_layer(l.id()).is_ok() && !t.layers().is_empty() && mismatch(&t, channel) {
                d = t;
                continue 'again;
            }
        }
        break;
    }
    let mut out = format!("{channel:?}:");
    for (i, l) in d.layers().iter().enumerate() {
        out += &format!(
            "\n  {i} {:?} {:?} parent={:?} visible={} opacity={} mode={:?} clip={} mask={:?} filters={:?} fill={:?}",
            l.name(),
            l.kind(),
            l.parent().and_then(|p| d.layer_index(p)),
            l.visible(),
            l.opacity_in(channel),
            l.blend_mode_in(channel),
            l.clipping(),
            l.mask().map(|m| (m.enabled(), m.inverted(), m.density(), m.filters().len())),
            l.filters().iter().map(|f| f.settings().name()).collect::<Vec<_>>(),
            l.fill_value(channel),
        );
    }
    out
}

/// PSD のレイヤーを、グループの中も含めて上から下へ（グループの次にその中身）並べる。
fn flat(layers: &[Layer]) -> Vec<&Layer> {
    let mut out = Vec::new();
    for l in layers {
        out.push(l);
        if let LayerKind::Group { children, .. } = &l.kind {
            out.extend(flat(children))
        }
    }
    out
}

/// 名前のレイヤー（グループの中も）。無ければ None（グループに焼かれたレイヤーなど）。
fn find_opt<'a>(layers: &'a [Layer], name: &str) -> Option<&'a Layer> {
    layers.iter().find_map(|l| find_in(l, name))
}

/// Normal は、どちらのファイルの向きでも、書いたレイヤーの画素が文書の値から並び（OpenGL はそのまま）、読み戻せて、統合画像は書いたレイヤーを重ねたものと同じ。
/// DirectX は OpenGL の書き出しと緑だけが違う（レイヤー・マスク・属性・並びは同じ）。DirectX のレベル補正は、PSD の 1 つのレベル補正で書けないので断る。
/// レイヤーが重なる所の合成は Pigmentra の法線の重ね方と違い得るので、チャンネルの合成との一致は言わない（注記で知らせる）。
fn check_normal(d: &Document, label: &str) {
    let with = |direction| {
        let mut copy = d.capture_snapshot().unwrap();
        copy.set_normal_settings(
            NormalSettings::default().with_file_direction(direction),
            false,
        )
        .unwrap();
        copy
    };
    let (gl, dx) = (
        with(NormalYDirection::OpenGL),
        with(NormalYDirection::DirectX),
    );
    let ctl = ExportControl::default();
    let plan_gl = psd::plan_export(&gl, &options(Channel::Normal), &ctl).unwrap();
    assert!(
        plan_gl.blockers.is_empty(),
        "{label}: {:?}",
        plan_gl.blockers
    );
    let out_gl = plan_gl.build(&gl, &ctl).unwrap();
    // OpenGL: レイヤーの画素は、文書のレイヤー（グループは焼いた合成）の出力と同じ
    for l in gl.layers() {
        let Some(written) = find_opt(&out_gl.document.layers, l.name()) else {
            continue; // クリッピングされたグループの中身は、グループの 1 枚になった
        };
        if !written.visible || !matches!(written.kind, LayerKind::Raster) {
            continue;
        }
        let source = if l.is_group() {
            gl.group_output(l.id(), Channel::Normal, gl.bounds())
        } else {
            gl.layer_output(l.id(), Channel::Normal, gl.bounds())
        }
        .unwrap();
        assert_eq!(
            quiet(expand(written, W, H)),
            quiet(source),
            "{label}: OpenGL のレイヤー「{}」",
            l.name()
        );
    }
    let back = read_back(&out_gl.document);
    assert_eq!(
        out_gl.document.composite_rgba.as_ref().unwrap(),
        &rows_reversed(&look(&back, Channel::Color), W as usize * 4),
        "{label}: OpenGL の統合画像は書いたレイヤーの重ね"
    );
    // DirectX: レベル補正が効くレイヤーがあれば断る。無ければ、OpenGL と緑だけが違う
    let plan_dx = psd::plan_export(&dx, &options(Channel::Normal), &ctl).unwrap();
    if !plan_dx.blockers.is_empty() {
        assert!(
            plan_dx
                .blockers
                .iter()
                .all(|b| b.refusal == Refusal::NormalLevels),
            "{label}: {:?}",
            plan_dx.blockers
        );
        assert!(plan_dx.build(&dx, &ctl).is_err(), "{label}");
        return;
    }
    let out_dx = plan_dx.build(&dx, &ctl).unwrap();
    assert_eq!(out_gl.notes, out_dx.notes, "{label}: 注記は向きに依らない");
    let (a, b) = (flat(&out_gl.document.layers), flat(&out_dx.document.layers));
    assert_eq!(a.len(), b.len(), "{label}");
    for (x, y) in a.iter().zip(&b) {
        let what = format!("{label}: 「{}」", x.name);
        assert_eq!(attrs(x), attrs(y), "{what}");
        assert_eq!(x.mask, y.mask, "{what}: マスクは向きに依らない");
        assert_eq!(
            (x.id, x.left, x.top, x.width, x.height),
            (y.id, y.left, y.top, y.width, y.height),
            "{what}"
        );
        match (&x.kind, &y.kind) {
            (LayerKind::Raster, LayerKind::Raster) => assert_eq!(
                quiet(y.pixels_rgba.clone()),
                flipped(quiet(x.pixels_rgba.clone())),
                "{what}: DirectX は緑だけ反転"
            ),
            (LayerKind::SolidColor(p), LayerKind::SolidColor(q)) => {
                assert_eq!(*q, [p[0], 255 - p[1], p[2]], "{what}")
            }
            (LayerKind::Group { divider_id: p, .. }, LayerKind::Group { divider_id: q, .. }) => {
                assert_eq!(p, q, "{what}")
            }
            (p, q) => assert_eq!(p, q, "{what}"),
        }
    }
    let back = read_back(&out_dx.document);
    assert_eq!(
        out_dx.document.composite_rgba.as_ref().unwrap(),
        &rows_reversed(&look(&back, Channel::Color), W as usize * 4),
        "{label}: DirectX の統合画像は書いたレイヤーの重ね"
    );
}

/// 丸めた調整が 1 つだけなら、注記の「合成の最大の差」は、書き出したチャンネルの今の合成と丸めた設定の合成の最大の差と同じ。
fn assert_rounding_difference(d: &Document, channel: Channel, out: &Exported, back: &Document) {
    let rounded: Vec<&ExportNote> = out
        .notes
        .iter()
        .filter(|n| is_rounding(&n.action))
        .collect();
    if let [note] = rounded.as_slice() {
        let max_diff = rounding_diff(&note.action).expect("丸めの注記");
        let (now, rounded) = (look(d, channel), rounded_look(d, channel, out, back));
        let worst = now.iter().zip(&rounded).map(|(a, b)| a.abs_diff(*b)).max();
        assert_eq!(
            Some(max_diff),
            worst,
            "{channel:?}「{}」の最大の差",
            note.layer
        );
    }
}

/// 乱数で組んだ文書は、どのチャンネル（Color・Roughness・Height・ユーザー）でも、書き出して読み戻した合成が書き出したチャンネルの今の合成
/// （刻みの間の調整は丸めた設定の合成）と全バイト一致し、丸めた差は注記のとおりで、文書は変わらず、文書の写しから書いても同じ PSD になる。
/// Normal は上の合成の一致を言わず（レイヤーが重なる所は色の式）、`check_normal` の性質を、OpenGL と DirectX の両方で確かめる。
/// 食い違ったら、レイヤーを外して小さくした文書を言う。
#[test]
fn random_documents_bake_to_the_same_look_in_every_channel() {
    let mut baked = 0;
    let mut rounded = 0;
    // 種の数は環境変数 PIGMENTRA_PSD_SEEDS で増やせる（既定 300）
    let seeds: u64 = std::env::var("PIGMENTRA_PSD_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    for seed in 0..seeds {
        let (d, user) = random_document(seed * 7919 + 1);
        let before = state(&d);
        for channel in [Channel::Color, Channel::Roughness, Channel::Height, user] {
            assert!(
                !mismatch(&d, channel),
                "seed {seed}: {}",
                minimal_mismatch(&d, channel)
            );
            // 反転したマスクがある文書は、浮動小数の最後の桁で 1 だけずれ得る（それ以外は全バイト一致）
            let (out, back) = round_trip_within(&d, channel, u8::from(has_inverted_mask(&d)));
            baked += out.notes.len();
            rounded += out.notes.iter().filter(|n| is_rounding(&n.action)).count();
            assert_rounding_difference(&d, channel, &out, &back);
            assert_same_from_a_snapshot(&d, channel, &out);
        }
        check_normal(&d, &format!("seed {seed}"));
        assert_eq!(state(&d), before, "seed {seed}");
    }
    assert!(
        baked > seeds as usize * 2 / 3,
        "焼く・落とすものが十分にある: {baked}"
    );
    assert!(
        rounded > seeds as usize / 4,
        "刻みの間の調整が十分にある: {rounded}"
    );
}
