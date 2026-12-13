//! 散布効果（CLIP STUDIO の「散布効果」に当たる）: 描点 1 つに、ブラシの届く円の中へ先端の粒子を散らして置く。
//!
//! 散布が入ったブラシの描点は、[`Jitter::scatter`]・[`Jitter::count`] の代わりに、この粒子の道を通る（散布の間、その 2 つは使わない）。
//! 粒子 1 つは 1 つのダブで、不透明度・流量・硬さ・質感・色・筆先の選びは、今のダブと同じ [`Brush::next_dab`] から取り、位置・大きさ・角度
//! だけを [`SprayRun::place`] が差し替える。
//!
//! - 数 = `round(密度 × 密度の影響元の係数 ×` [`DENSITY_PER_STAMP`]`)`（0 なら置かない）。
//! - 位置 = 描点の中心 + 半径 R（そのダブの半径）の円の中の点。角度は一様、中心からの距離は [`spray_distance`]。
//! - 直径 = 粒子サイズ × 粒子サイズの影響元の係数（ブラシサイズに連動なら、さらに そのダブの直径 ÷ 設定の直径）。
//! - 向き = 粒子の向き + 向きの選び（[`SprayDirection`]）+ ランダム（強さ × 一様 ±180°）。
//!
//! 乱数は自分の列（ゆらぎ・色・影響元・デュアル・反転・並べ替え・色の変化の列と重ならない）から、描点ごとに密度のランダム（使うとき）、
//! 粒子ごとに 粒子サイズのランダム（使うとき）→ 距離 → 角度 → 向きのランダム（使うとき）の順に引く。2D の描点と 3D の面のダブは
//! 同じ [`SprayRun`] の関数を呼ぶので、同じ設定・同じ入力の点の列なら同じ粒子の列になる（座標の枠は呼び手のもの）。

use std::f64::consts::PI;

use super::*;

/// 散布の乱数の列の種へ混ぜる値。
#[doc(hidden)]
pub const SPRAY_STREAM: i32 = 0x1F83_D9AB;

/// 粒子密度 1 あたりの、描点 1 つの粒子の数。
///
/// 実機で測って決めたい物: この換算（密度が間隔あたりか面積あたりか）、散布偏向の式（[`spray_distance`]）、粒子サイズの単位と連動の基準、
/// 粒子の向きの影響元の旗のビット（`.sut` の取り込み側）、ブラシの半径が 0 の描点（筆圧 0・入り抜きの端・大きさのゆらぎで 0）に粒子を
/// 置くか（今は置かない。半径 0 のダブは [`Brush::next_dab`] が先に None を返す）。
pub const DENSITY_PER_STAMP: f64 = 1.0;

/// 粒子サイズの上限（文書の画素の直径）。
pub const MAX_SPRAY_SIZE: f64 = 10000.0;

/// 散布効果の設定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spray {
    /// 粒子の直径（文書の画素。0 より大きく [`MAX_SPRAY_SIZE`] まで）。影響元は [`SprayItem::Size`]。
    pub size: f64,
    /// ブラシサイズに連動（粒子の直径に、そのダブの直径 ÷ 設定のブラシの直径を掛ける）。
    pub link_size: bool,
    /// 粒子密度（1〜100）。影響元は [`SprayItem::Density`]。
    pub density: f64,
    /// 散布偏向（−1〜1。+1 で中心に寄り、−1 で縁に寄る。0 は円の中に一様）。
    pub bias: f64,
    /// 粒子の向き（度。−360〜360）。
    pub angle: f64,
    /// 粒子の向きに足す向き。
    pub direction: SprayDirection,
    /// 粒子の向きのランダムの強さ（0〜1。1 で ±180°。None は無し）。ほかの向きと組める。
    pub random_angle: Option<f64>,
}

impl Default for Spray {
    fn default() -> Self {
        Spray {
            size: 10.0,
            link_size: false,
            density: 5.0,
            bias: 0.0,
            angle: 0.0,
            direction: SprayDirection::None,
            random_angle: None,
        }
    }
}

/// 粒子の向きに足す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SprayDirection {
    /// 足さない（粒子の向きのまま）。
    #[default]
    None,
    /// 線の向き。
    Line,
    /// 散布全体の向き（ブラシ先端の角度の設定）。
    Whole,
    /// 粒子の位置から描点の中心への向き。
    Center,
}

impl SprayDirection {
    /// すべての向き（並びは保存の順）。
    pub const ALL: [SprayDirection; 4] = [
        SprayDirection::None,
        SprayDirection::Line,
        SprayDirection::Whole,
        SprayDirection::Center,
    ];

    /// 保存に使う名前。
    pub fn id(self) -> &'static str {
        match self {
            SprayDirection::None => "none",
            SprayDirection::Line => "line",
            SprayDirection::Whole => "whole",
            SprayDirection::Center => "center",
        }
    }
}

impl Spray {
    /// 範囲を確かめる（有限で範囲の中）。
    #[doc(hidden)]
    pub fn validate(&self) -> Result<(), CoreError> {
        let mut checks = vec![
            (self.density, 1.0, 100.0),
            (self.bias, -1.0, 1.0),
            (self.angle, -360.0, 360.0),
        ];
        if let Some(r) = self.random_angle {
            checks.push((r, 0.0, 1.0));
        }
        require_finite(self.size, Reason::Spray)?;
        if !(self.size > 0.0 && self.size <= MAX_SPRAY_SIZE) {
            return Err(CoreError::InvalidArgument(Reason::SprayRange));
        }
        for (v, lo, hi) in checks {
            require_finite(v, Reason::Spray)?;
            if !(lo..=hi).contains(&v) {
                return Err(CoreError::InvalidArgument(Reason::SprayRange));
            }
        }
        Ok(())
    }
}

/// 一様乱数 u（[0, 1)）から、粒子の中心からの距離（R を 1 とした割合）。`u^(0.5 × 4^bias)`: bias 0 で円の中に一様（面積で一様）、
/// +1 で中心に寄り（指数 2）、−1 で縁に寄る（指数 1/8）。
#[doc(hidden)]
pub fn spray_distance(u: f64, bias: f64) -> f64 {
    u.powf(0.5 * 4f64.powf(bias))
}

/// 粒子の置き方を呼び手の枠へ直す値（ダブの半径 R、つまり [`DabPlan::radius`] 1 あたり。位置と大きさの単位が違う呼び手のため）。
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct SprayFrame {
    /// [`DabPlan::radius`] 1 あたりの、届く半径（位置の単位）。
    pub reach: f64,
    /// [`DabPlan::radius`] 1 あたりの、そのダブの直径 ÷ 設定のブラシの直径（ブラシサイズに連動の係数）。
    pub ratio: f64,
    /// 文書の画素 1 の半径の、[`DabPlan::radius`] の単位での大きさ。
    pub radius: f64,
    /// 粒子の半径の下限（[`DabPlan::radius`] の単位。最低 1 ピクセル。0 は下限なし）。
    pub min_radius: f64,
}

impl SprayFrame {
    /// 位置も大きさも文書の画素の枠（2D の描点）。`radius` は設定のブラシの半径、`min_radius` は粒子の半径の下限。
    #[doc(hidden)]
    pub fn document(radius: f64, min_radius: f64) -> SprayFrame {
        SprayFrame {
            reach: 1.0,
            ratio: 1.0 / radius,
            radius: 1.0,
            min_radius,
        }
    }
}

/// 粒子を置くときに読む設定: 散布の設定、筆圧・傾き・速度の係数（[`StampControls::spray`] の値。使わなければ 1）と影響元（ランダムを
/// 引くか）、散布全体の向き（度。[`SprayDirection::Whole`] が足す筆先の角度）。主のブラシと 2 つ目の筆先が同じ関数に渡す。
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct SprayUse<'a> {
    pub spray: &'a Spray,
    pub factor: f64,
    pub influence: &'a Influence,
    pub whole: f64,
}

impl SprayUse<'_> {
    /// 影響元を持たない散布（2 つ目の筆先）。`whole` は散布全体の向き（度）。
    pub(crate) fn plain(spray: &Spray, whole: f64) -> SprayUse<'_> {
        SprayUse {
            spray,
            factor: 1.0,
            influence: &Influence::OFF,
            whole,
        }
    }
}

/// ストロークの散布の進み（2D のストロークと 3D の面のストロークが 1 つずつ持つ）。
#[derive(Clone, Debug, Default)]
#[doc(hidden)]
pub struct SprayRun {
    /// 散布の乱数の列（散布が入ったブラシだけ）。
    random: Option<NetRandom>,
}

impl SprayRun {
    pub(crate) fn new(brush: &Brush) -> SprayRun {
        SprayRun::seeded(brush.spray.is_some(), brush.seed)
    }

    /// 散布を使うか（`on`）と種 seed から（散布の列は種に混ぜる。2 つ目の筆先は自分の種で作る）。
    pub(crate) fn seeded(on: bool, seed: i32) -> SprayRun {
        SprayRun {
            random: on.then(|| NetRandom::new(seed ^ SPRAY_STREAM)),
        }
    }

    /// 描点 1 つに置くダブの数（散布が無ければ [`Jitter::count`]、あれば粒子の数）。
    #[doc(hidden)]
    pub fn count(&mut self, brush: &Brush, c: &StampControls) -> u32 {
        let main = brush.spray.as_ref().map(|spray| SprayUse {
            spray,
            factor: c.spray[1],
            influence: &brush.influences.spray_density,
            whole: brush.tip.angle,
        });
        self.particles(main).unwrap_or(brush.jitter.count)
    }

    /// 散布 `on`（無ければ None）の、描点 1 つの粒子の数。密度の係数は `on.factor`（とランダムの影響元）。
    #[doc(hidden)]
    pub fn particles(&mut self, on: Option<SprayUse<'_>>) -> Option<u32> {
        let (Some(on), Some(r)) = (on, self.random.as_mut()) else {
            return None;
        };
        let inf = on.influence;
        let mut f = on.factor;
        if inf.random.on {
            f *= inf.random_factor(r.next_double());
        }
        let n = (on.spray.density * f * DENSITY_PER_STAMP).round();
        Some(if n > 0.0 { n as u32 } else { 0 })
    }

    /// 粒子 1 つの置き方: `plan`（今のダブの置き方）の位置・大きさ・角度を、粒子のものへ差し替える。散布が無ければ `plan` のまま。
    /// 大きさが 0 以下の粒子は None。
    #[doc(hidden)]
    pub fn place<'a>(
        &mut self,
        brush: &Brush,
        c: &StampControls,
        dab: &PendingDab,
        plan: DabPlan<'a>,
        frame: SprayFrame,
    ) -> Option<DabPlan<'a>> {
        let main = brush.spray.as_ref().map(|spray| SprayUse {
            spray,
            factor: c.spray[0],
            influence: &brush.influences.spray_size,
            whole: brush.tip.angle,
        });
        self.place_with(main, dab, plan, frame)
    }

    /// 粒子 1 つの置き方（[`SprayRun::place`] の中身）: 散布 `on`（無ければ `plan` のまま）の粒子サイズの係数は `on.factor`（とランダムの
    /// 影響元）、散布全体の向きは `on.whole`。
    pub(crate) fn place_with<'a>(
        &mut self,
        on: Option<SprayUse<'_>>,
        dab: &PendingDab,
        plan: DabPlan<'a>,
        frame: SprayFrame,
    ) -> Option<DabPlan<'a>> {
        let (Some(on), Some(r)) = (on, self.random.as_mut()) else {
            return Some(plan);
        };
        let s = on.spray;
        let inf = on.influence;
        let mut f = on.factor;
        if inf.random.on {
            f *= inf.random_factor(r.next_double());
        }
        let distance = plan.radius * frame.reach * spray_distance(r.next_double(), s.bias);
        let theta = r.next_double() * 2.0 * PI;
        let (cos, sin) = cos_sin(theta);
        let (x, y) = (dab.x + distance * cos, dab.y + distance * sin);
        let mut radius = s.size * 0.5 * f * frame.radius;
        if s.link_size {
            radius *= plan.radius * frame.ratio;
        }
        if frame.min_radius > 0.0 {
            radius = f64_max(radius, frame.min_radius);
        }
        let turn = match s.direction {
            SprayDirection::None => 0.0,
            SprayDirection::Line => dab.direction,
            SprayDirection::Whole => on.whole.to_radians(),
            SprayDirection::Center => (dab.y - y).atan2(dab.x - x),
        };
        let mut angle = s.angle.to_radians() + turn;
        if let Some(k) = s.random_angle {
            angle += (r.next_double() * 2.0 - 1.0) * PI * k;
        }
        if radius <= 0.0 {
            return None;
        }
        Some(DabPlan {
            x,
            y,
            radius,
            angle,
            ..plan
        })
    }
}
