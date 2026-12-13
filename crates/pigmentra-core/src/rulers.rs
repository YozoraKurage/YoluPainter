//! 定規（レイヤーとグループに付く、描くときの寄せ先と対称）。
//!
//! 定規はレイヤー（グループもレイヤー）が持ち（[`Layer::rulers`](crate::Layer::rulers)）、文書と一緒に保存される（.pgt は正本の版 35）。
//! 2D の定規は文書の画素（左下が原点。パスの点・[`CanvasSymmetry`] の中心と同じ空間）、3D の定規はモデルの空間（投影の箱・デカール・
//! 3D の対称と同じ空間）に置く。ID は文書の中で重ならない（[`Document::new_ruler_id`](crate::Document::new_ruler_id)）。
//!
//! - 種類は直線定規・平行線・同心円・パース・対称。直線定規以外は「特殊定規」で、描く所（2D と 3D は別に数える）ごとに、効く特殊定規は
//!   `snap` の印のある 1 つだけ（[`Document::snapping_special_rulers`](crate::Document::snapping_special_rulers)）。
//! - どの描くレイヤーから見えるかは、表示の範囲（[`RulerScope`]）・表示の入り切り・持ち主（とその親）の目で決まる
//!   （[`Document::rulers_seen_from`](crate::Document::rulers_seen_from)）。
//! - 対称定規は、2D は [`CanvasSymmetry`]（[`Ruler::canvas_symmetry`]）、3D は [`SurfaceSymmetrySetup`]（[`Ruler::surface_symmetry`]。
//!   鏡 1 枚＋軸のまわりの回転）へ変える。写しの集合は、線対称 N 本が二面体群の N 個、回転対称 N 本が回転の N 個。
//! - 編集（作る・動かす・消す・移す・設定を変える）は、それぞれ 1 回の取り消し（[`Document::set_rulers`](crate::Document::set_rulers)・
//!   [`Document::move_rulers`](crate::Document::move_rulers)・[`Document::set_snap_ruler`](crate::Document::set_snap_ruler)）。ドラッグと
//!   スライダーは `coalesce` で 1 回にまとめる。画素も合成も変えない。

use crate::Reason;
use std::fmt;

use glam::{DVec2, DVec3, Vec3};

use crate::error::CoreError;
use crate::geometry::{MirrorPlane, RadialSymmetry, SurfaceSymmetrySetup};
use crate::layer::LayerId;
use crate::symmetry::{CanvasSymmetry, SymmetryMode};

/// 1 つのレイヤーに付けられる定規の数の上限。
pub const MAX_RULERS_PER_LAYER: usize = 64;
/// 対称定規の線の本数の範囲。
pub const LINES: std::ops::RangeInclusive<u8> = 2..=16;
/// 2D の点の座標の範囲（文書の画素。[`CanvasSymmetry`] の中心と同じ）。
pub const MAX_CANVAS_COORD: f64 = 1e7;
/// 3D の点の座標の範囲（モデルの空間。パスの鏡の面と同じ）。
pub const MAX_MODEL_COORD: f64 = 1e6;
/// 2D の `a` と `b` の最小の間隔（画素）。
pub const MIN_CANVAS_SEPARATION: f64 = 0.01;
/// 3D の `a` と `b` の最小の間隔（モデルの単位）。
pub const MIN_MODEL_SEPARATION: f64 = 1e-6;

/// 定規の ID（128 ビット。0 は使わない。文書の中で重ならない）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RulerId(pub u128);

impl fmt::Debug for RulerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RulerId({:032x})", self.0)
    }
}
impl fmt::Display for RulerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

/// 定規の種類（番号は .pgt の `kind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RulerKind {
    /// 直線定規（`a`〜`b` の線）。
    Line = 0,
    /// 平行線（`a` を通る、`a`→`b` の向きの線）。
    Parallel = 1,
    /// 同心円（中心 `a`、表示の半径 `a`〜`b`）。
    Concentric = 2,
    /// パース（消失点 `a`、2 点のとき消失点 `b` も）。
    Perspective = 3,
    /// 対称（中心 `a`、最初の線の向き `a`→`b`）。
    Symmetry = 4,
}

impl RulerKind {
    pub const ALL: [RulerKind; 5] = [
        RulerKind::Line,
        RulerKind::Parallel,
        RulerKind::Concentric,
        RulerKind::Perspective,
        RulerKind::Symmetry,
    ];

    /// .pgt の `kind` の値（0〜4）。
    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<RulerKind> {
        RulerKind::ALL.get(index as usize).copied()
    }

    /// 特殊定規（直線定規以外）か。描く所ごとに、`snap` の印のある 1 つだけが効く。
    pub fn is_special(self) -> bool {
        self != RulerKind::Line
    }
}

/// 表示の範囲（どの描くレイヤーから見えるか。下の `visible` が偽なら、どの範囲でも見えない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RulerScope {
    /// すべてのレイヤー。
    All = 0,
    /// 同じグループの中（持ち主がグループならその中、そうでなければ持ち主の親の中。入れ子の下まで全部。一番上のレイヤーの定規は
    /// 文書の全部）。
    Group = 1,
    /// 選んでいるときだけ（描くレイヤーが持ち主、持ち主がグループならその中のレイヤー）。
    Selected = 2,
}

impl RulerScope {
    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<RulerScope> {
        match index {
            0 => Some(RulerScope::All),
            1 => Some(RulerScope::Group),
            2 => Some(RulerScope::Selected),
            _ => None,
        }
    }
}

/// 定規を置く空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RulerSpace {
    /// 2D: 文書の画素。
    Canvas,
    /// 3D: モデルの空間。
    Model,
}

/// 定規の置き場（点の意味は種類ごと。[`RulerKind`]）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RulerPlace {
    /// 2D: 文書の画素（左下が原点）。
    Canvas { a: DVec2, b: DVec2 },
    /// 3D: モデルの空間。`up` は向き（直線・平行線・パースは作った面の法線、同心円は円の面の法線、対称は回転の軸。最初の鏡の面は
    /// `up` と `b − a` を含む）。ストアには単位にして持つ（[`Ruler::normalized`]）。
    Model { a: DVec3, b: DVec3, up: DVec3 },
}

/// 定規。
#[derive(Clone, Debug, PartialEq)]
pub struct Ruler {
    pub id: RulerId,
    pub kind: RulerKind,
    pub place: RulerPlace,
    /// パースだけ: 消失点が 2 つ。
    pub two_points: bool,
    /// 対称だけ: 線の本数（2〜16）。ほかの種類は 0。
    pub lines: u8,
    /// 対称だけ: 線対称（`lines` が偶数のときだけ）。偽は回転対称。
    pub line_symmetry: bool,
    /// 3D の対称だけ: 写しは見えない面にも塗る。
    pub see_through: bool,
    /// 表示（偽なら、どの表示の範囲でも見えず、寄せも写しもしない）。
    pub visible: bool,
    pub scope: RulerScope,
    /// スナップする特殊定規の印（直線定規は偽）。
    pub snap: bool,
}

/// 定規とその持ち主（[`Document::rulers_seen_from`](crate::Document::rulers_seen_from) の要素）。
#[derive(Clone, Copy, Debug)]
pub struct RulerRef<'a> {
    pub owner: LayerId,
    pub ruler: &'a Ruler,
}

/// 描く所ごとに効く特殊定規（[`Document::snapping_special_rulers`](crate::Document::snapping_special_rulers)）。2D と 3D は別に数える。
#[derive(Clone, Copy, Debug, Default)]
pub struct SpecialRulers<'a> {
    /// 2D の特殊定規（文書の画素の空間のもの）。
    pub canvas: Option<RulerRef<'a>>,
    /// 3D の特殊定規（モデルの空間のもの）。
    pub model: Option<RulerRef<'a>>,
}

/// 単位の向き。すでに単位（誤差 1e-12 以内）ならそのまま返す（何度通しても同じ値）。長さが 0 か有限でなければ None。
#[doc(hidden)]
pub fn unit(v: DVec3) -> Option<DVec3> {
    let len = v.length();
    if !len.is_finite() || len < 1e-12 {
        return None;
    }
    if (len - 1.0).abs() <= 1e-12 {
        Some(v)
    } else {
        Some(v / len)
    }
}

impl Ruler {
    /// 2D の定規。表示、表示の範囲は選んでいるときだけ、スナップの印なし。対称は線対称 2 本（鏡 1 枚）。
    pub fn canvas(id: RulerId, kind: RulerKind, a: DVec2, b: DVec2) -> Ruler {
        Ruler::with_place(id, kind, RulerPlace::Canvas { a, b })
    }

    /// 3D の定規（`up` は [`RulerPlace::Model`]）。ほかは [`Ruler::canvas`] と同じ。
    pub fn model(id: RulerId, kind: RulerKind, a: DVec3, b: DVec3, up: DVec3) -> Ruler {
        Ruler::with_place(id, kind, RulerPlace::Model { a, b, up })
    }

    fn with_place(id: RulerId, kind: RulerKind, place: RulerPlace) -> Ruler {
        let symmetry = kind == RulerKind::Symmetry;
        Ruler {
            id,
            kind,
            place,
            two_points: false,
            lines: if symmetry { 2 } else { 0 },
            line_symmetry: symmetry,
            see_through: false,
            visible: true,
            scope: RulerScope::Selected,
            snap: false,
        }
    }

    pub fn space(&self) -> RulerSpace {
        match self.place {
            RulerPlace::Canvas { .. } => RulerSpace::Canvas,
            RulerPlace::Model { .. } => RulerSpace::Model,
        }
    }

    pub fn is_special(&self) -> bool {
        self.kind.is_special()
    }

    /// `up` を単位にした定規（2D は変わらない）。単位のものは値を変えない（保存→読み込みで同じ値）。`up` の長さが 0 か有限でなければ
    /// そのまま返す（[`Ruler::validate`] が断る）。
    pub fn normalized(mut self) -> Ruler {
        if let RulerPlace::Model { up, .. } = &mut self.place {
            if let Some(u) = unit(*up) {
                *up = u;
            }
        }
        self
    }

    /// 値の確かめ（core と .pgt の読み手で同じ）: ID は 0 でない、座標は有限で 2D は ±1e7・3D は ±1e6、`a` と `b` は離れている（2D は
    /// 0.01 画素、3D は 1e-6）、`up` は長さが 0 でない、`lines` は対称が 2〜16（ほかは 0）、線対称は偶数だけ、種類に無い印
    /// （`two_points` はパース、`line_symmetry` は対称、`see_through` は 3D の対称だけ、直線定規の `snap`）は既定の値、
    /// 3D の対称は `b − a` が `up` と平行でない。
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.id.0 == 0 {
            return Err(CoreError::InvalidArgument(Reason::RulerIdZero));
        }
        match self.place {
            RulerPlace::Canvas { a, b } => {
                if !(a.is_finite() && b.is_finite())
                    || a.abs().max_element() > MAX_CANVAS_COORD
                    || b.abs().max_element() > MAX_CANVAS_COORD
                {
                    return Err(CoreError::InvalidArgument(Reason::CanvasRulerPointsRange));
                }
                if a.distance(b) < MIN_CANVAS_SEPARATION {
                    return Err(CoreError::InvalidArgument(
                        Reason::CanvasRulerPointsTooClose,
                    ));
                }
                if self.see_through {
                    return Err(CoreError::InvalidArgument(
                        Reason::HiddenFacesOnlyFor3DSymmetry,
                    ));
                }
            }
            RulerPlace::Model { a, b, up } => {
                if !(a.is_finite() && b.is_finite() && up.is_finite())
                    || a.abs().max_element() > MAX_MODEL_COORD
                    || b.abs().max_element() > MAX_MODEL_COORD
                    || up.abs().max_element() > MAX_MODEL_COORD
                {
                    return Err(CoreError::InvalidArgument(Reason::ModelRulerPointsRange));
                }
                if a.distance(b) < MIN_MODEL_SEPARATION {
                    return Err(CoreError::InvalidArgument(Reason::ModelRulerPointsTooClose));
                }
                let Some(u) = unit(up) else {
                    return Err(CoreError::InvalidArgument(Reason::RulerDirectionZero));
                };
                if self.kind == RulerKind::Symmetry {
                    let d = b - a;
                    if (d - u * d.dot(u)).length() < MIN_MODEL_SEPARATION {
                        return Err(CoreError::InvalidArgument(
                            Reason::SymmetryRulerLineParallelToAxis,
                        ));
                    }
                } else if self.see_through {
                    return Err(CoreError::InvalidArgument(
                        Reason::HiddenFacesOnlyFor3DSymmetry,
                    ));
                }
            }
        }
        if self.two_points && self.kind != RulerKind::Perspective {
            return Err(CoreError::InvalidArgument(
                Reason::TwoPointsOnlyForPerspective,
            ));
        }
        if self.kind == RulerKind::Symmetry {
            if !LINES.contains(&self.lines) {
                return Err(CoreError::InvalidArgument(
                    Reason::SymmetryRulerLineCountRange,
                ));
            }
            if self.line_symmetry && !self.lines.is_multiple_of(2) {
                return Err(CoreError::InvalidArgument(
                    Reason::LineSymmetryNeedsEvenLines,
                ));
            }
        } else if self.lines != 0 || self.line_symmetry {
            return Err(CoreError::InvalidArgument(
                Reason::LineCountOnlyForSymmetryRulers,
            ));
        }
        if self.kind == RulerKind::Line && self.snap {
            return Err(CoreError::InvalidArgument(Reason::StraightRulerCannotSnap));
        }
        Ok(())
    }

    /// 対称定規の 2D の写し（2D の対称定規だけ）。回転対称は [`SymmetryMode::Radial`]（角度は写しによらないので 0）。線対称は向き
    /// （`b − a`。度、+X から反時計回り。軸と 45 度の向きは正確な値）が、今の縦・横・両方と同じ写しになる場合だけそのモード
    /// （2 本で縦の向きなら [`SymmetryMode::Vertical`]、2 本で横なら [`SymmetryMode::Horizontal`]、4 本で軸の向きなら [`SymmetryMode::Both`]）を返し、
    /// ほかは [`SymmetryMode::Lines`]。写しの集合だけでなく並びまで今と同じになるので、ブラシ・3D のストロークの 2D の写し・パスの描く順の
    /// どれでも、今のモードとバイトまで同じ。確かめに通らない定規は None。
    pub fn canvas_symmetry(&self) -> Option<CanvasSymmetry> {
        if self.kind != RulerKind::Symmetry || self.validate().is_err() {
            return None;
        }
        let RulerPlace::Canvas { a, b } = self.place else {
            return None;
        };
        let count = u32::from(self.lines);
        if !self.line_symmetry {
            return CanvasSymmetry::new(SymmetryMode::Radial, a, count).ok();
        }
        let angle = direction_degrees(b - a);
        let along_x = angle == 0.0 || angle == 180.0;
        let along_y = angle == 90.0 || angle == -90.0;
        let mode = match self.lines {
            2 if along_y => Some(SymmetryMode::Vertical),
            2 if along_x => Some(SymmetryMode::Horizontal),
            4 if along_x || along_y => Some(SymmetryMode::Both),
            _ => None,
        };
        match mode {
            Some(mode) => CanvasSymmetry::new(mode, a, 2).ok(),
            None => CanvasSymmetry::lines(a, count, angle).ok(),
        }
    }

    /// 対称定規の 3D の写し（3D の対称定規だけ）。鏡の面は `a` を通り `up` と `b − a` を含む面（線対称のとき）、回転は `a` を通る `up` の
    /// まわり（線対称 N 本は N/2 個で、2 本なら回転なし。回転対称 N 本は N 個）。鏡映を先に、回転を後に当てる。確かめに通らない
    /// 定規は None。
    pub fn surface_symmetry(&self) -> Option<SurfaceSymmetrySetup> {
        if self.kind != RulerKind::Symmetry || self.validate().is_err() {
            return None;
        }
        let RulerPlace::Model { a, b, up } = self.place else {
            return None;
        };
        let up = unit(up)?;
        let origin = a.as_vec3();
        let axis = up.as_vec3();
        let count = u32::from(self.lines);
        let (mirror, radial) = if self.line_symmetry {
            // d は b − a から up の成分を除いた単位の向き。鏡の法線は up × d（up と d の両方に直交）
            let d = unit((b - a) - up * (b - a).dot(up))?;
            let mirror =
                MirrorPlane::new(origin, axis.cross(d.as_vec3()), axis, d.as_vec3()).ok()?;
            let turns = count / 2;
            let radial = if turns >= 2 {
                Some(RadialSymmetry::new(origin, axis, turns).ok()?)
            } else {
                None
            };
            (Some(mirror), radial)
        } else {
            (None, Some(RadialSymmetry::new(origin, axis, count).ok()?))
        };
        Some(SurfaceSymmetrySetup {
            mirror,
            radial,
            ignore_visibility: self.see_through,
        })
    }

    /// 定規の中心のモデルの空間の点（3D の定規）。
    pub fn model_origin(&self) -> Option<Vec3> {
        match self.place {
            RulerPlace::Model { a, .. } => Some(a.as_vec3()),
            RulerPlace::Canvas { .. } => None,
        }
    }
}

/// 向き（2D）の角度。度、+X から反時計回り（−180 より大きく 180 以下）。軸と 45 度の向きは正確な値。
#[doc(hidden)]
pub fn direction_degrees(d: DVec2) -> f64 {
    if d.y == 0.0 {
        return if d.x >= 0.0 { 0.0 } else { 180.0 };
    }
    if d.x == 0.0 {
        // y は 0 でない（上で返している）ので、符号の判定は `> 0.0` と同じ
        return if d.y.is_sign_positive() { 90.0 } else { -90.0 };
    }
    if d.x.abs() == d.y.abs() {
        // ここへ来る時点で x・y とも 0 でも NaN でもないので、符号の判定は `> 0.0` と同じ
        return match (d.x.is_sign_positive(), d.y.is_sign_positive()) {
            (true, true) => 45.0,
            (false, true) => 135.0,
            (false, false) => -135.0,
            (true, false) => -45.0,
        };
    }
    d.y.atan2(d.x).to_degrees()
}
