//! 3D のストロークを塗るペース: 1 フレームに塗りと表示の同期に使ってよい時間（枠）を、溜まった仕事の見込みで決める。
//!
//! 枠が一定（8 ms）だと、大きいブラシ（1 ダブ 3〜4 ms）は 1 フレームに 2 ダブほどしか塗れず、ペンの動きが速く長いと待ち行列が伸び続ける。
//! 描いている間の遅れが伸び、離してから確定までも線の長さに比例して伸びる。そこで、溜まった仕事の見込み（待ちのダブの数 × 1 ダブの
//! 平均の時間）が目標（[`LAG_TARGET`]）を超えたら、超えた分に比例して枠を最大（[`BUDGET_MAX`]）まで広げる。
//!
//! 1 ダブの時間は、塗る時間と、その分の絵を 3D の表示へ上げる同期（変わったタイルの合成・上げ・ミップ）の時間の和で見積もる。同期は塗った
//! ダブの数にほぼ比例して重くなる（4096² の文書で、1 ダブあたり塗りと同じほどになる）ので、塗りだけを枠に収めてもフレームは枠を超える。
//!
//! - 1 フレームの塗り＋同期は、枠が最大でも 40 ms。フレーム全体は、そのほかの約 10 ms（画面の組み立て・描画）を足して約 50 ms
//!   （最初の 1 つのダブが枠より長いときだけ、その分延びる）。
//! - 描いている間の遅れは、塗る力（枠 ÷ (枠 + そのほかのフレームの時間)）が入ってくる仕事の量に届く間は、目標の近く（目標〜目標の 2 倍）に収まる。
//!   そのほかが 10 ms なら、最大の枠で届くのは、入ってくる仕事が 1 秒に 0.8 秒分までの速さ。それを超える速さの入力では、遅れが伸びる
//!   （塗る量を減らす手はない: ダブを飛ばすと結果が変わる）。
//! - 離したあとは入力が無いので、最大の枠で塗る。確定までは、残りの見込み × 1.25（そのほかが 10 ms のとき）。

use std::time::Duration;

/// 枠の最小。溜まった仕事が目標以下のあいだの 1 フレームの塗り＋同期の時間（60 Hz の 1 フレームの半分ほど）。
pub const BUDGET_MIN: Duration = Duration::from_millis(8);
/// 枠の最大。フレーム全体で約 50 ms（そのほかの約 10 ms を足して）になる値。
pub const BUDGET_MAX: Duration = Duration::from_millis(40);
/// 描いている間の遅れ（溜まった仕事の見込み）の目標。
pub const LAG_TARGET: Duration = Duration::from_millis(300);

/// 溜まった仕事の見込み `backlog` から、このフレームに塗り＋同期に使ってよい時間を決める。目標以下なら最小、目標の 2 倍以上なら最大、
/// その間は直線。`released`（離したあと）は、入力が無いので最大。
pub fn frame_budget(backlog: Duration, released: bool) -> Duration {
    if released {
        return BUDGET_MAX;
    }
    if backlog <= LAG_TARGET {
        return BUDGET_MIN;
    }
    let over = (backlog - LAG_TARGET).as_secs_f64() / LAG_TARGET.as_secs_f64();
    BUDGET_MIN + (BUDGET_MAX - BUDGET_MIN).mul_f64(over.min(1.0))
}

/// 1 ダブの平均の時間（塗りと、表示の同期の分）。フレームごとの平均の指数移動平均（場所によってダブの重さが変わる）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DabClock {
    paint: Option<Duration>,
    sync: Option<Duration>,
}

/// 新しいフレームの平均に掛ける重み。
const NEW_WEIGHT: f64 = 0.3;
/// 同期の 1 ダブあたりの時間の上限（描画のドライバーの 1 度きりの待ちで 1 フレームが数百 ミリ秒になっても、見積もりを引きずらない）。
const SYNC_PER_DAB_MAX: Duration = Duration::from_millis(20);

fn blend(old: Option<Duration>, sample: Duration) -> Option<Duration> {
    Some(match old {
        None => sample,
        Some(old) => old.mul_f64(1.0 - NEW_WEIGHT) + sample.mul_f64(NEW_WEIGHT),
    })
}

impl DabClock {
    /// このフレームに `painted` 個を `elapsed` で塗った。何も塗っていなければ変えない。
    pub fn record(&mut self, painted: usize, elapsed: Duration) {
        if painted > 0 {
            self.paint = blend(self.paint, elapsed.div_f64(painted as f64));
        }
    }

    /// このフレームに塗った `painted` 個の絵を、3D の表示へ上げる同期に `sync` かかった。何も塗っていなければ変えない。
    pub fn record_sync(&mut self, painted: usize, sync: Duration) {
        if painted > 0 {
            let per_dab = sync.div_f64(painted as f64).min(SYNC_PER_DAB_MAX);
            self.sync = blend(self.sync, per_dab);
        }
    }

    /// 1 ダブの平均の時間（塗り＋同期。まだ 1 つも塗っていなければ None）。
    fn cost(&self) -> Option<Duration> {
        self.paint.map(|p| p + self.sync.unwrap_or_default())
    }

    /// 待ちのダブが `queued` 個あるときの、溜まった仕事の見込み（まだ 1 つも塗っていなければ 0）。
    pub fn backlog(&self, queued: usize) -> Duration {
        self.cost()
            .map_or(Duration::ZERO, |c| c.mul_f64(queued as f64))
    }

    /// 枠 `frame`（塗り＋同期）のうち、塗りに使う時間（同期の分を引く）。まだ測っていなければ枠のまま。
    pub fn paint_budget(&self, frame: Duration) -> Duration {
        match (self.paint, self.cost()) {
            (Some(paint), Some(cost)) if !cost.is_zero() => {
                frame.mul_f64(paint.as_secs_f64() / cost.as_secs_f64())
            }
            _ => frame,
        }
    }
}

