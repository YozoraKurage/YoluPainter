//! 描いている間のパネルの見た目。線を引いている間（マウスでもペンでも、2D のキャンバスでも 3D ビューでも）、キャンバス・3D ビューの外の画素は、
//! 描き始める前の絵のまま変わらない（押せない部品が灰色に変わって、離すと戻る点滅が出ない）。ドックの全タブ・全ツールの欄・プロパティのタブと
//! レイヤーの種類ごとの欄・描き始めたフレームの途中も同じ。押せないこと（操作を受けないこと）は変わらず、描き始める前から押せなかった部品は押せない
//! 見た目のまま、離した後は今の状態の見た目に戻る。部品だけを並べたウィンドウでも、同じ決まりを部品ごとに確かめる。
//! 絵の差は、差のある矩形を失敗の文に出す。`STROKE_LOOK_DUMP=<フォルダ>` を付けると、比べた 2 枚の絵をそのフォルダへ書く。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui::{pos2, vec2, PointerButton, Pos2, Rect};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use image::RgbaImage;
use pigmentra_app::m2::Edit;
use pigmentra_app::newproject::NpAction;
use pigmentra_app::state::{Action, Tool};
use pigmentra_app::PigmentraApp;

type H = Harness<'static, PigmentraApp>;

const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = 1000.0;

/// レイヤー（描くレイヤー・塗りつぶしレイヤー）・ブラシのパネル・テクスチャセット・プロパティが写るウィンドウ。描くレイヤーを選んでいる。
fn window() -> H {
    window_sized(HEIGHT)
}

/// `window` の、高さを選べる形（欄の下の方の行までウィンドウに入れるとき）。
fn window_sized(height: f32) -> H {
    let mut h = app(WIDTH, height, 128);
    {
        let s = h.app_mut();
        // 2 つ目のテクスチャセット（今のセットになる）に、描くレイヤー・塗りつぶしレイヤー・描くレイヤーを重ねる
        s.act(Action::Project(NpAction::AddSet));
        s.act(Action::NewLayer);
        s.act(Action::M2(Edit::NewFill));
        s.act(Action::NewLayer);
    }
    h.run();
    // 1 本描いておく（描いた色が最近の色に入る。描き始めに増える物を、描いている間の差と取り違えない）
    let c = canvas_rect(&h).center();
    drag(&mut h, &[c - vec2(40.0, 0.0), c + vec2(40.0, 10.0)]);
    // 知らせ（追加したレイヤー・セット）が消えるまで待つ（出入りの動きを、描いている間の差と取り違えない）
    for _ in 0..((pigmentra_app::toast::INFO_SECONDS + 1.0) * 60.0) as usize {
        h.step();
    }
    h.run();
    h
}

/// 描いている間に変わってよい所: 描いているビュー（キャンバス・3D ビュー）、レイヤーの画素の縮小図とナビゲーターの全体像（描いた点が写る）。
fn live_areas(h: &H, view: Rect) -> Vec<Rect> {
    let mut areas = vec![view];
    for label in [
        "レイヤーの画素",
        "Layer pixels",
        "レイヤーマスク（押すとマスクが対象）",
        "Layer mask (click to target the mask)",
        "ナビゲーター",
        "Navigator",
    ] {
        areas.extend(h.query_all_by_label(label).map(|n| n.rect().expand(3.0)));
    }
    areas
}

fn shot(h: &mut H) -> RgbaImage {
    h.render().expect("描画")
}

/// 2 枚の絵の差のある画素のうち、`holes`（キャンバスなど、変わってよい矩形）の外のものを、近い画素どうしの矩形にまとめて返す。
/// 各行は「矩形: 差のある画素の数（前の色 → 後の色）」。
fn differences(before: &RgbaImage, after: &RgbaImage, holes: &[Rect]) -> Vec<String> {
    assert_eq!(before.dimensions(), after.dimensions());
    const CELL: u32 = 8;
    let (w, h) = before.dimensions();
    let (cols, rows) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut cells = vec![0u32; (cols * rows) as usize];
    let mut sample: Vec<Option<([u8; 4], [u8; 4])>> = vec![None; (cols * rows) as usize];
    for y in 0..h {
        for x in 0..w {
            let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
            if holes.iter().any(|hole| hole.contains(at)) {
                continue;
            }
            let (a, b) = (before.get_pixel(x, y).0, after.get_pixel(x, y).0);
            if a != b {
                let i = ((y / CELL) * cols + x / CELL) as usize;
                cells[i] += 1;
                sample[i].get_or_insert((a, b));
            }
        }
    }
    // 隣り合う（斜めも）セルをまとめる
    let mut seen = vec![false; cells.len()];
    let mut out = Vec::new();
    for start in 0..cells.len() {
        if cells[start] == 0 || seen[start] {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1, mut count) = (u32::MAX, u32::MAX, 0, 0, 0);
        let first = sample[start];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (cx, cy) = (i as u32 % cols, i as u32 / cols);
            x0 = x0.min(cx * CELL);
            y0 = y0.min(cy * CELL);
            x1 = x1.max((cx + 1) * CELL);
            y1 = y1.max((cy + 1) * CELL);
            count += cells[i];
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= cols as i32 || ny >= rows as i32 {
                        continue;
                    }
                    let n = (ny as u32 * cols + nx as u32) as usize;
                    if cells[n] > 0 && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        let (a, b) = first.unwrap();
        out.push(format!(
            "x {x0}..{x1} y {y0}..{y1}: {count} 画素（{a:?} → {b:?}）"
        ));
    }
    out
}

fn assert_same_outside(before: &RgbaImage, after: &RgbaImage, holes: &[Rect], what: &str) {
    let diffs = differences(before, after, holes);
    if let Ok(dir) = std::env::var("STROKE_LOOK_DUMP") {
        let name: String = what.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        before.save(format!("{dir}/{name}-before.png")).unwrap();
        after.save(format!("{dir}/{name}-after.png")).unwrap();
    }
    assert!(
        diffs.is_empty(),
        "{what}: 描いている間にビューの外の絵が変わった（{} か所）\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

fn stroking(h: &H) -> bool {
    h.app().is_stroking()
}

fn mouse_stroke(h: &mut H, c: Pos2) -> Pos2 {
    press(h, c, PointerButton::Primary);
    h.step();
    move_to(h, c + vec2(30.0, 10.0));
    h.step();
    move_to(h, c + vec2(60.0, 20.0));
    h.step();
    c + vec2(60.0, 20.0)
}

/// ツールごとに、オプションバー・左のパネルの見た目が変わらない（描き始めるツールだけ。ほかは描き始めないので何も確かめない）。
#[test]
fn every_tool_keeps_its_look_while_stroking() {
    let mut h = window();
    let canvas = canvas_rect(&h);
    let mut tried = Vec::new();
    for tool in Tool::ALL {
        h.act(Action::SelectTool(tool));
        h.run();
        move_to(&h, canvas.center());
        h.run();
        let before = shot(&mut h);
        let holes = live_areas(&h, canvas);
        let end = mouse_stroke(&mut h, canvas.center());
        if stroking(&h) {
            let during = shot(&mut h);
            assert_same_outside(&before, &during, &holes, &format!("ツール {}", tool.id()));
            tried.push(tool.id());
        }
        release(&h, end, PointerButton::Primary);
        h.run();
        // 押したままの途中の状態を捨てる（次のツールへ）
        key(&h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run();
        assert!(!stroking(&h), "{}: 離しても描き終わらない", tool.id());
    }
    assert!(tried.len() >= 3, "描き始めたツールが少ない: {tried:?}");
}

// ───────── 部品だけの試験（描いている間の見た目の決まりを、部品ごとに） ─────────
