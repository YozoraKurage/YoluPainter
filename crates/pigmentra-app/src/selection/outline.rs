//! 選択範囲の縁（点線が流れる表示の元）。選ばれた量が半分以上（128 以上）の画素と、そうでない画素の境を、画素の角の座標
//! （左下が原点、y は上向き）の軸に沿った線分にする。キャンバスの外は選ばれていないと数えるので、キャンバスの縁に接する所にも縁が出る。
//! 量のあるタイルだけを見る（無いタイルは全部 0）。タイルごとに作った線分は、つながるものを 1 本にまとめる（点線の流れが
//! タイルの境で切れない）。

use crate::engine::SelectionMask;

/// 縁の線分 1 本（画素の角の座標）。横線なら y が `fixed`、x が `from..to`。縦線なら x が `fixed`、y が `from..to`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub horizontal: bool,
    pub fixed: u32,
    pub from: u32,
    pub to: u32,
}

impl Run {
    /// 端の座標（x0, y0, x1, y1）。
    pub fn ends(&self) -> (f64, f64, f64, f64) {
        let (f, a, b) = (self.fixed as f64, self.from as f64, self.to as f64);
        if self.horizontal {
            (a, f, b, f)
        } else {
            (f, a, f, b)
        }
    }
}

/// 縁として数える量（半分以上。GIMP の見える縁と同じ）。
const EDGE_AMOUNT: u8 = 128;

/// つなげたあとの縁の線分の上限（これを超えるほど入り組んだ選択範囲は、超えた分を落とす。描くときの負荷を抑える）。
pub const MAX_RUNS: usize = 400_000;

/// タイルごとに作る、つなげる前の線分の上限。つなげる（全件の並べ替え）前に作る数と確保を抑えるので、画素数に比例して
/// 増えない（`Run` は 16 バイトなので 12.8 MB まで）。つながるのはタイルの境をまたぐ分だけなので、上限の倍あれば足りる。
#[doc(hidden)]
pub const MAX_RAW_RUNS: usize = MAX_RUNS * 2;

/// 選択範囲の縁。線分が上限で打ち切られたかも返す（作る段階で上限に達したら、残りのタイルは見ない）。
pub fn outline(mask: &SelectionMask) -> (Vec<Run>, bool) {
    let (runs, capped) = raw_runs(mask, MAX_RAW_RUNS);
    let mut merged = merge(runs);
    let truncated = capped || merged.len() > MAX_RUNS;
    merged.truncate(MAX_RUNS);
    (merged, truncated)
}

/// タイルごとの線分（つなげる前）。作った数が `limit` に届いたら、そこでやめて `true` を返す
/// （行ごとに数えるので、上限を超えるのは 1 行ぶん、最大でタイルの幅の半分まで）。
#[doc(hidden)]
pub fn raw_runs(mask: &SelectionMask, limit: usize) -> (Vec<Run>, bool) {
    let (w, h, ts) = (mask.width(), mask.height(), mask.tile_size());
    let n = ts as usize;
    let mut runs: Vec<Run> = Vec::new();
    let mut capped = false;
    let mut amounts = vec![0u8; n * n];
    let mut coords = mask.tile_coords();
    coords.sort_by_key(|c| (c.y, c.x));
    // キャンバスの画素が選ばれているか（キャンバスの外は選ばれていない）
    let on_at = |x: i64, y: i64| -> bool {
        x >= 0
            && y >= 0
            && x < w as i64
            && y < h as i64
            && mask.amount(x as u32, y as u32) >= EDGE_AMOUNT
    };
    'tiles: for c in coords {
        if !mask.copy_tile(c, &mut amounts).unwrap_or(false) {
            continue;
        }
        let (ox, oy) = (c.x * ts, c.y * ts);
        let tw = (w - ox).min(ts) as i64;
        let th = (h - oy).min(ts) as i64;
        // タイルの中の画素。外はほかのタイルの画素を見る
        let on = |lx: i64, ly: i64| -> bool {
            if lx >= 0 && ly >= 0 && lx < tw && ly < th {
                amounts[ly as usize * n + lx as usize] >= EDGE_AMOUNT
            } else {
                on_at(ox as i64 + lx, oy as i64 + ly)
            }
        };
        // 横の縁（下向きに開いた画素の下辺・上向きに開いた画素の上辺）
        for (dy, offset) in [(-1i64, 0u32), (1, 1)] {
            for ly in 0..th {
                if runs.len() >= limit {
                    capped = true;
                    break 'tiles;
                }
                let mut start: Option<i64> = None;
                for lx in 0..=tw {
                    let edge = lx < tw && on(lx, ly) && !on(lx, ly + dy);
                    match (edge, start) {
                        (true, None) => start = Some(lx),
                        (false, Some(s)) => {
                            runs.push(Run {
                                horizontal: true,
                                fixed: oy + ly as u32 + offset,
                                from: ox + s as u32,
                                to: ox + lx as u32,
                            });
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        // 縦の縁（左へ開いた画素の左辺・右へ開いた画素の右辺）
        for (dx, offset) in [(-1i64, 0u32), (1, 1)] {
            for lx in 0..tw {
                if runs.len() >= limit {
                    capped = true;
                    break 'tiles;
                }
                let mut start: Option<i64> = None;
                for ly in 0..=th {
                    let edge = ly < th && on(lx, ly) && !on(lx + dx, ly);
                    match (edge, start) {
                        (true, None) => start = Some(ly),
                        (false, Some(s)) => {
                            runs.push(Run {
                                horizontal: false,
                                fixed: ox + lx as u32 + offset,
                                from: oy + s as u32,
                                to: oy + ly as u32,
                            });
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    (runs, capped)
}

/// 同じ線の上でつながる（端が接する）線分を 1 本にする。
fn merge(mut runs: Vec<Run>) -> Vec<Run> {
    runs.sort_by_key(|r| (!r.horizontal, r.fixed, r.from, r.to));
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs {
        match out.last_mut() {
            Some(last)
                if last.horizontal == r.horizontal
                    && last.fixed == r.fixed
                    && r.from <= last.to =>
            {
                last.to = last.to.max(r.to);
            }
            _ => out.push(r),
        }
    }
    out
}
