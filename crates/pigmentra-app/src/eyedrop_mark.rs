//! スポイトの印: スポイトで色を取っている間（スポイトのツールでポインタを乗せている間・2D で右ボタンを押している間・3D で右ボタンを押して
//! まだ動かしていない間）、ポインタに出す。ポインタの周りの輪（上半分が今の色、下半分がポインタの下の色。スカラーのチャンネルは灰色の濃さ）と、
//! 右上のスポイトの絵（白に黒の縁）。OS の矢印は出さない（呼ぶ側が隠す）。文は出さない。

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// 輪の半径（輪の太さの真ん中。画面の点）と、輪の太さ。
pub const RING_RADIUS: f32 = 28.0;
pub const RING_WIDTH: f32 = 7.0;
/// スポイトの絵の大きさ。ポインタの右上に、絵の左下の先がポインタの位置の近くへ来るように置く。
const ICON_SIZE: f32 = 22.0;
/// ポインタの下に色が無いとき（透明・キャンバスの外・読めない）の下半分。
#[doc(hidden)]
pub const NO_SAMPLE: Color32 = Color32::from_rgba_premultiplied(45, 45, 45, 90);

/// `at` に印を描く。`current` は今の色、`sample` はポインタの下の色（無ければ None）。
pub fn paint(painter: &Painter, at: Pos2, current: Color32, sample: Option<Color32>) {
    let outline = Stroke::new(RING_WIDTH + 3.0, Color32::from_black_alpha(150));
    painter.circle_stroke(at, RING_RADIUS, outline);
    // 上半分が今の色、下半分がポインタの下の色（円弧は左から時計回りに上を通る / 右から下を通って左まで）
    painter.add(Shape::line(
        arc(at, std::f32::consts::PI, std::f32::consts::TAU),
        Stroke::new(RING_WIDTH, current),
    ));
    painter.add(Shape::line(
        arc(at, 0.0, std::f32::consts::PI),
        Stroke::new(RING_WIDTH, sample.unwrap_or(NO_SAMPLE)),
    ));
    // 明るい細い縁（暗い色でも輪が読めるように）
    let rim = Stroke::new(1.0, Color32::from_white_alpha(190));
    painter.circle_stroke(at, RING_RADIUS + RING_WIDTH / 2.0, rim);
    painter.circle_stroke(at, RING_RADIUS - RING_WIDTH / 2.0, rim);
    // ポインタの位置
    painter.circle_filled(at, 2.5, Color32::from_black_alpha(170));
    painter.circle_filled(at, 1.5, Color32::WHITE);
    // スポイトの絵（白に黒の縁）
    let center = at + vec2(ICON_SIZE / 2.0 + 1.5, -(ICON_SIZE / 2.0 + 1.5));
    let icon_at = |offset: Pos2| Rect::from_center_size(offset, vec2(ICON_SIZE, ICON_SIZE));
    for (dx, dy) in [
        (-1.0, 0.0),
        (1.0, 0.0),
        (0.0, -1.0),
        (0.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 1.0),
    ] {
        crate::ui::icons::paint(
            painter,
            icon_at(pos2(center.x + dx, center.y + dy)),
            "tools/eyedropper",
            Color32::BLACK,
            ICON_SIZE,
        );
    }
    crate::ui::icons::paint(
        painter,
        icon_at(center),
        "tools/eyedropper",
        Color32::WHITE,
        ICON_SIZE,
    );
}

/// 輪の円弧の点（角度は画面で時計回りが正、0 が右、π が左）。
fn arc(center: Pos2, from: f32, to: f32) -> Vec<Pos2> {
    const SEGMENTS: usize = 32;
    (0..=SEGMENTS)
        .map(|i| {
            let a = from + (to - from) * i as f32 / SEGMENTS as f32;
            center + vec2(a.cos(), a.sin()) * RING_RADIUS
        })
        .collect()
}
