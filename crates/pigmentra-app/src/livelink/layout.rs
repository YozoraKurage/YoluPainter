//! 頼みの道（Unity の根からの名前の道）を、まとめた `Rig` の骨とメッシュへ引く。ポーズ・BlendShape の重みを頼みから作り、今のポーズを
//! 頼みの形（骨の道と値・レンダラーごとの BlendShape の重み）へ戻す（.pgt に残す形）。
//!
//! - Unity の根: FBX の根のノード（pigmentra-model の根の骨）。ただし Unity は、取り込みの `preserveHierarchy` が切れていて根の子が 1 つだけの
//!   FBX では、その子をプレハブの根にする（その子の名前は道から消え、その子の変換はプレハブの根に移る）。そのときは、その子を Unity の根に
//!   する。道の空の文字列は Unity の根。
//! - 道は Unity の根から子の名前を 1 つずつ下る。同じ親の下に同じ名前の子が 2 つ以上あれば決まらない（`ambiguous_bone`）。Unity は取り込みで
//!   同じ名前の兄弟を `Twin`・`Twin 1` のように付け直すので、FBX に無い `<名前> <数>` の節で、FBX にその名前の兄弟が 2 つ以上あるときも
//!   決まらない（どれに付け直したかは FBX からは分からない）。
//! - 骨の値は、FBX の親の骨に対するローカル（Unity の左手系・メートル。pigmentra-model の休みのローカルと同じ決まり）をそのまま入れる。
//!   頼みに無い骨は休みのまま。

use std::ops::Range;

use pigmentra_core::glam::{Quat, Vec3};
use pigmentra_core::skin::{BoneTransform, Pose, Rig};
use pigmentra_protocol::files::{BoneValue, Local, Problem, Reason, Request};

/// FBX 1 つ（`models[]` の 1 つ）が、まとめた Rig のどこにあるか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartLayout {
    /// `models[].id`。
    pub model: u32,
    pub bones: Range<usize>,
    /// Unity の根に当たる骨（まとめた Rig の番号）。
    pub unity_root: usize,
}

/// まとめた Rig と頼みの対応。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub parts: Vec<PartLayout>,
    /// `renderers[]` ごとの、まとめた Rig のメッシュの番号（入れなかったレンダラーは None）。
    pub renderers: Vec<Option<usize>>,
}

/// 道が骨に決まらない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathMiss {
    NotFound,
    Ambiguous,
}

impl PathMiss {
    pub fn reason(self) -> Reason {
        match self {
            PathMiss::NotFound => Reason::BoneNotFound,
            PathMiss::Ambiguous => Reason::AmbiguousBone,
        }
    }
}

/// Unity の根に当たる骨（`root` は FBX の根の骨）。畳む設定で根の子が 1 つだけなら、その子。
pub fn unity_root(rig: &Rig, root: usize, preserve_hierarchy: bool) -> usize {
    match rig.children(root) {
        [only] if !preserve_hierarchy => *only as usize,
        _ => root,
    }
}

/// Unity の根 `from` からの名前の道（`/` 区切り。空は `from` そのもの）を骨にする。
pub fn resolve(rig: &Rig, from: usize, path: &str) -> Result<usize, PathMiss> {
    let mut at = from;
    if path.is_empty() {
        return Ok(at);
    }
    for name in path.split('/') {
        let named = |name: &str| {
            rig.children(at)
                .iter()
                .map(|&c| c as usize)
                .filter(|&c| rig.bones()[c].name == name)
                .collect::<Vec<_>>()
        };
        match named(name)[..] {
            [one] => at = one,
            [] => {
                // Unity が付け直した名前（`Twin 1`）: FBX にその元の名前の兄弟が 2 つ以上あれば、どれか決まらない
                let renamed = renamed_base(name).is_some_and(|base| named(base).len() > 1);
                return Err(if renamed {
                    PathMiss::Ambiguous
                } else {
                    PathMiss::NotFound
                });
            }
            _ => return Err(PathMiss::Ambiguous),
        }
    }
    Ok(at)
}

/// Unity が同じ名前の兄弟に付け直す形（`<名前> <数>`）なら、元の名前。
#[doc(hidden)]
pub fn renamed_base(name: &str) -> Option<&str> {
    let (base, n) = name.rsplit_once(' ')?;
    (!base.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(base)
}

/// 骨 `bone` の、Unity の根 `from` からの名前の道（`from` の下でなければ None）。
pub fn path_of(rig: &Rig, from: usize, bone: usize) -> Option<String> {
    let mut names = Vec::new();
    let mut at = bone;
    while at != from {
        names.push(rig.bones()[at].name.as_str());
        at = rig.bones()[at].parent? as usize;
    }
    names.reverse();
    Some(names.join("/"))
}

/// 骨の値の回転を長さ 1 に直す（0 の回転は回さない）。
fn rotation_of(r: [f32; 4]) -> Quat {
    let r = Quat::from_array(r);
    if r.length_squared() > 1e-12 {
        r.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// 骨の値を変換にする（回転は長さ 1 に直す。0 の回転は回さない）。
pub fn transform_of(local: &Local) -> BoneTransform {
    BoneTransform {
        translation: Vec3::from_array(local.t),
        rotation: rotation_of(local.r),
        scale: Vec3::from_array(local.s),
    }
}

fn local_of(t: &BoneTransform) -> Local {
    Local {
        t: t.translation.to_array(),
        r: t.rotation.to_array(),
        s: t.scale.to_array(),
    }
}

/// `stored_rotation` が探す、各成分のずれの上限（ULP）。
const MAX_SHIFT: i32 = 4;

/// .pgt に残す回転: 開き直して長さ 1 に直したとき、`want` とビットまで同じになる値。
///
/// 長さ 1 に直した回転をもう一度直すと、1 ULP（最後の桁）変わることがある（`Quat::normalize` の長さを求める足す順が SSE2 と NEON で違い、
/// aarch64 では x86-64 より変わる回転が多く、元に戻る 2 つの間を行き来するものもある）。変わったポーズで焼いたマップは、開き直した
/// ポーズのモデルと形が 1 ULP 違うので、照合が古いと言う。順に試す: `want` そのもの（もう一度直しても変わらないとき。保存の中身はこれまでと
/// 同じ）、前に当てた受けたままの値（Unity の値は同じ関数で同じ回転になる）、`want` の各成分を近い順にずらした値（[`MAX_SHIFT`] ULP まで）。どれも合わなければ `want`（開き直しで 1 ULP ずれる）。
fn stored_rotation(held: Option<[f32; 4]>, want: Quat) -> [f32; 4] {
    let back = |r: [f32; 4]| rotation_of(r) == want;
    let own = want.to_array();
    if back(own) {
        return own;
    }
    if let Some(r) = held.filter(|r| back(*r)) {
        return r;
    }
    // 近い順（各成分のずれの最大が 1 ULP、2 ULP、…）
    let shifted = |v: f32, n: i32| {
        (0..n.unsigned_abs()).fold(v, |v, _| if n < 0 { v.next_down() } else { v.next_up() })
    };
    let range = -MAX_SHIFT..=MAX_SHIFT;
    for radius in 1..=MAX_SHIFT {
        for dx in range.clone() {
            for dy in range.clone() {
                for dz in range.clone() {
                    for dw in range.clone() {
                        if [dx, dy, dz, dw].map(i32::abs).into_iter().max() != Some(radius) {
                            continue;
                        }
                        let r = [
                            shifted(own[0], dx),
                            shifted(own[1], dy),
                            shifted(own[2], dz),
                            shifted(own[3], dw),
                        ];
                        if back(r) {
                            return r;
                        }
                    }
                }
            }
        }
    }
    own
}

impl Layout {
    fn part(&self, model: u32) -> Option<&PartLayout> {
        self.parts.iter().find(|p| p.model == model)
    }

    /// 骨の値の道を骨にする。
    pub fn bone(&self, rig: &Rig, value: &BoneValue) -> Result<usize, PathMiss> {
        let part = self.part(value.model).ok_or(PathMiss::NotFound)?;
        resolve(rig, part.unity_root, &value.node)
    }

    /// 頼みの骨の値と BlendShape の重みを当てたポーズ（休みのポーズから）。合わなかった骨は理由を返す（同じ道は 1 つにまとめる）。
    /// 知らない BlendShape の名前は飛ばす（Unity の取り込みと FBX のチャンネルの名前は同じ。合わないのは別の FBX）。
    pub fn pose(&self, rig: &Rig, request: &Request) -> (Pose, Vec<Problem>) {
        let mut pose = rig.rest_pose();
        let mut problems: Vec<Problem> = Vec::new();
        for value in &request.bones {
            match self.bone(rig, value) {
                Ok(bone) => pose.locals[bone] = transform_of(&value.local),
                Err(miss) => {
                    let p = Problem::new(value.node.clone(), miss.reason());
                    if !problems.contains(&p) {
                        problems.push(p);
                    }
                }
            }
        }
        for (renderer, mesh) in request.renderers.iter().zip(&self.renderers) {
            let Some(mesh) = *mesh else { continue };
            let shapes = &rig.meshes()[mesh].blend_shapes;
            for (name, weight) in &renderer.blend_shapes {
                if let Some(k) = shapes.iter().position(|s| &s.name == name) {
                    pose.blend_weights[mesh][k] = *weight;
                }
            }
        }
        (pose, problems)
    }

    /// 今のポーズを頼みの形へ戻す（休みと違う骨の値、レンダラーごとの全部の BlendShape の重み）。書けなかった骨の名前を返す: Unity の根の外の
    /// 骨（畳んだ FBX の根の骨）と、道で引き直せない骨（同じ名前の兄弟）は、道で指せないので書かない。
    pub fn write_pose(&self, rig: &Rig, pose: &Pose, request: &mut Request) -> Vec<String> {
        let rest = rig.rest_pose();
        let mut unsaved = Vec::new();
        // 前に当てた骨の値（回転は受けたままの値）。長さ 1 に直した回転は、もう一度直すと変わることがある（`stored_rotation`）
        let held = std::mem::take(&mut request.bones);
        for part in &self.parts {
            for bone in part.bones.clone() {
                if pose.locals[bone] == rest.locals[bone] {
                    continue;
                }
                let path = path_of(rig, part.unity_root, bone)
                    .filter(|path| resolve(rig, part.unity_root, path) == Ok(bone));
                let Some(path) = path else {
                    unsaved.push(rig.bones()[bone].name.clone());
                    continue;
                };
                let mut local = local_of(&pose.locals[bone]);
                let before = held
                    .iter()
                    .find(|v| v.model == part.model && v.node == path);
                local.r = stored_rotation(before.map(|v| v.local.r), pose.locals[bone].rotation);
                request.bones.push(BoneValue {
                    model: part.model,
                    node: path,
                    local,
                });
            }
        }
        for (renderer, mesh) in request.renderers.iter_mut().zip(&self.renderers) {
            let Some(mesh) = *mesh else { continue };
            renderer.blend_shapes = rig.meshes()[mesh]
                .blend_shapes
                .iter()
                .zip(&pose.blend_weights[mesh])
                .map(|(s, w)| (s.name.clone(), *w))
                .collect();
        }
        unsaved
    }
}
