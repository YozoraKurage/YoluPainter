//! Generator の段の行: 値を作る画素の範囲。

/// 透明な隙間がこれより短ければ、前後の範囲をつないで 1 回の行の評価にする（隙間の画素の値も作るが使わない）。
/// 行の評価の 1 回の呼びの手間（作業領域の用意・格子の覚えの引き当て）と、隙間の画素を作る手間の釣り合い。
#[doc(hidden)]
pub const GAP: usize = 16;

/// 行の中で Generator の値を使う画素の範囲 `[始め, 終わり)` を、左から順に `f` へ渡す。マスクは行の全部。色・スカラーは
/// 不透明度が 0 でない画素の連なり（透明な画素は段が読まない。`GAP` より短い透明な隙間はつなぐ）。全部透明な行は 1 度も呼ばない。
pub fn spans(row: &[u8], all: bool, mut f: impl FnMut(usize, usize)) {
    let n = row.len() / 4;
    if all {
        if n > 0 {
            f(0, n);
        }
        return;
    }
    let opaque = |i: usize| row[i * 4 + 3] != 0;
    let mut open: Option<(usize, usize)> = None;
    for i in (0..n).filter(|&i| opaque(i)) {
        open = match open {
            Some((start, end)) if i - end < GAP => Some((start, i + 1)),
            Some((start, end)) => {
                f(start, end);
                Some((i, i + 1))
            }
            None => Some((i, i + 1)),
        };
    }
    if let Some((start, end)) = open {
        f(start, end);
    }
}
