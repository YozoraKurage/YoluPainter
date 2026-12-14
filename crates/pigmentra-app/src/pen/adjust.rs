//! 全体の筆圧の調整（CLIP STUDIO の「筆圧の調整」に当たる）: ペンの筆圧を、ブラシへ渡す前に、端末ごとの下限・上限と曲線で直す。
//! ペンの個体ごとに筆圧の出方が違う（軽く触れても出る・強く押しても 1 に届かない）ので、描き手の普段の強さがブラシの 0〜1 に収まるように
//! 合わせる。設定（`settings`）に入り、文書にもブラシにも入らない。
//!
//! 直し方: p（ペンの筆圧 0〜1）→ t = clamp((p − 下限) / (上限 − 下限), 0, 1) → 曲線(t)。既定（下限 0・上限 1・直線）は p をそのまま返す
//! （浮動小数の演算を挟まない）ので、今までと同じ。マウスの筆圧は 1 のままで、ここを通さない。
//!
//! 自動で決める式（[`fit`]）: 描いた線の筆圧（0 を除く）の 10・50・90 パーセンタイル（最近傍の順位）を p10・p50・p90 とし、
//! 幅 w = p90 − p10 として、下限 = p10 − w/8、上限 = p90 + w/8（0〜1 に収める）。これで p10 が 0.1、p90 が 0.9 に写る（直線のとき。
//! 片側が 0 か 1 に収められたときは、その側の写り先が 0.1・0.9 からずれる）。収めたあとの上限 − 下限が [`MIN_SPAN`] に足りなければ、
//! 上限を上げ（1 で止まれば下限を下げ）て広げる。
//! さらに p50 を t50 = (p50 − 下限)/(上限 − 下限) へ写したとき t50 が 0.5 から 0.02 以上ずれていれば、曲線に点 (t50, 0.5) を足して
//! 中央値が 0.5 になるよう曲げる（点は (0,0)・(t50, 0.5)・(1,1) の 3 つで、間隔は 0.1 以上）。曲線を足すと p10・p90 の写り先は
//! 0.1・0.9 でなくなる（中央値を 0.5 に合わせるほうを優先する）。w が 0.08 未満（筆圧がほぼ一定）か、筆圧のある点が 24 未満なら決めない。

use crate::engine::{CoreError, InputResponse};
use pigmentra_core::curve::{Curve, CurvePoint};
use pigmentra_core::Reason;

/// 上限 − 下限の最小。これより狭いと、わずかな筆圧の違いで 0 と 1 を行き来する。
pub const MIN_SPAN: f32 = 0.1;
/// 自動で決めるのに要る、筆圧のある点の数。
pub const MIN_SAMPLES: usize = 24;
/// 自動で決めるのに要る、10〜90 パーセンタイルの幅。
const MIN_FIT_WIDTH: f32 = 0.08;

/// 全体の筆圧の調整（下限・上限・曲線）。作るときに検査するので、持っている値は常に範囲内。曲線の点は画面の精度（f32）に丸める
/// （設定のファイルが f32 で書くので、保存して読み戻しても同じ値になる）。
#[derive(Clone, Debug, PartialEq)]
pub struct PressureAdjust {
    low: f32,
    high: f32,
    /// 最小値 0 の応え（曲線だけを使う）。
    curve: InputResponse,
}

impl Default for PressureAdjust {
    /// 下限 0・上限 1・直線（ペンの筆圧をそのまま使う）。
    fn default() -> Self {
        PressureAdjust {
            low: 0.0,
            high: 1.0,
            curve: InputResponse::default(),
        }
    }
}

impl PressureAdjust {
    /// 下限・上限（0〜1、上限 − 下限が [`MIN_SPAN`] 以上）と曲線の点（空か (0,0)(1,1) は直線）から作る。範囲外は断る。
    pub fn new(low: f32, high: f32, curve: Vec<CurvePoint>) -> Result<PressureAdjust, CoreError> {
        if !low.is_finite()
            || !high.is_finite()
            || low < 0.0
            || high > 1.0
            || high - low < MIN_SPAN - 1e-6
        {
            return Err(CoreError::InvalidArgument(Reason::PenPressureRange));
        }
        Ok(PressureAdjust {
            low,
            high,
            curve: InputResponse::new(0.0, curve)?.rounded_to_f32(),
        })
    }

    pub fn low(&self) -> f32 {
        self.low
    }

    pub fn high(&self) -> f32 {
        self.high
    }

    /// 曲線の点（直線は空）。
    pub fn curve(&self) -> &[CurvePoint] {
        self.curve.curve()
    }

    /// 編集の部品（`ui::curve::curve_editor`）へ渡す曲線（直線なら両端の 2 点の直線）。
    pub fn curve_shape(&self) -> Curve {
        self.curve.curve_shape()
    }

    /// 既定（下限 0・上限 1・直線）か。
    pub fn is_default(&self) -> bool {
        self.low == 0.0 && self.high == 1.0 && self.curve.is_identity()
    }

    /// 下限・上限を変えた写し。範囲は収める（下限 0〜上限 − [`MIN_SPAN`]、上限 下限 + [`MIN_SPAN`]〜1）。動かしたほうが、
    /// 相手から [`MIN_SPAN`] の所で止まる（相手は動かさない。今の値が [`MIN_SPAN`] 以上の幅なら、相手を動かす必要は起きない）。
    pub fn with_range(&self, low: f32, high: f32, moved_low: bool) -> PressureAdjust {
        let (mut low, mut high) = (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0));
        if moved_low {
            // 下限を動かした: 上限の手前で止める。上限が MIN_SPAN に満たない（作るときの検査があるので起きない）ときだけ上限を上げる
            if high >= MIN_SPAN {
                low = low.min(high - MIN_SPAN);
            } else {
                low = 0.0;
                high = MIN_SPAN;
            }
        } else if low + MIN_SPAN <= 1.0 {
            high = high.max(low + MIN_SPAN);
        } else {
            low = 1.0 - MIN_SPAN;
            high = 1.0;
        }
        PressureAdjust {
            low,
            high,
            curve: self.curve.clone(),
        }
    }

    /// 曲線を替えた写し（編集の部品が返した、検査済みの曲線を入れる。画面の精度 f32 に丸める）。
    pub fn with_curve_shape(&self, curve: Curve) -> Result<PressureAdjust, CoreError> {
        Ok(PressureAdjust {
            low: self.low,
            high: self.high,
            curve: InputResponse::from_curve(0.0, curve)?.rounded_to_f32(),
        })
    }

    /// ペンの筆圧 p（0〜1）をブラシへ渡す筆圧にする。既定なら p そのもの。
    pub fn apply(&self, pressure: f32) -> f32 {
        if self.is_default() {
            return pressure;
        }
        let p = if pressure.is_finite() {
            pressure.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let t = ((p - self.low) / (self.high - self.low)).clamp(0.0, 1.0);
        self.curve.apply(t as f64).clamp(0.0, 1.0) as f32
    }
}

/// 自動で決められなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitError {
    /// 筆圧のある点が [`MIN_SAMPLES`] 未満。
    TooFew,
    /// 筆圧がほぼ一定（10〜90 パーセンタイルの幅が 0.08 未満）。
    TooNarrow,
}

/// 描いた線の筆圧（ペンの値。0 を含んでよい）から、調整を決める（式はモジュールの説明）。純粋で決定的。
pub fn fit(samples: &[f32]) -> Result<PressureAdjust, FitError> {
    let mut sorted: Vec<f32> = samples
        .iter()
        .copied()
        .filter(|p| p.is_finite() && *p > 0.0)
        .map(|p| p.min(1.0))
        .collect();
    if sorted.len() < MIN_SAMPLES {
        return Err(FitError::TooFew);
    }
    sorted.sort_by(f32::total_cmp);
    let quantile = |q: f32| sorted[((sorted.len() - 1) as f32 * q).round() as usize];
    let (p10, p50, p90) = (quantile(0.1), quantile(0.5), quantile(0.9));
    let width = p90 - p10;
    if width < MIN_FIT_WIDTH {
        return Err(FitError::TooNarrow);
    }
    let mut low = (p10 - width / 8.0).max(0.0);
    let mut high = (p90 + width / 8.0).min(1.0);
    // 幅が 0.08 以上でも、片側だけ 0 か 1 に収められると上限 − 下限は 0.1 に届かないことがある（1.125 w〜1.25 w の間）。
    // 上限を上げ、1 で止まったぶんは下限を下げて、広げる
    if high - low < MIN_SPAN {
        high = (low + MIN_SPAN).min(1.0);
        low = low.min(high - MIN_SPAN).max(0.0);
    }
    let t50 = (p50 - low) / (high - low);
    let curve = if (t50 - 0.5).abs() > 0.02 {
        let t50 = t50.clamp(0.1, 0.9) as f64;
        vec![
            CurvePoint { x: 0.0, y: 0.0 },
            CurvePoint { x: t50, y: 0.5 },
            CurvePoint { x: 1.0, y: 1.0 },
        ]
    } else {
        Vec::new()
    };
    PressureAdjust::new(low, high, curve).map_err(|_| FitError::TooNarrow)
}

