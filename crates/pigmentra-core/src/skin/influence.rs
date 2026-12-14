//! ボーンの影響で面を選ぶ式と、ボーンの名前の道（根からの名前の並び）。
//!
//! - 面の重み: 面の 3 頂点が、選んだ骨の組に掛けているウェイトの平均（0〜1）。頂点のウェイトは作るときに和を 1 に揃えてあり、
//!   ウェイトの無い頂点は `Skin::fallback` の関節に固く付く（重み 1）。面の番号は `model_triangles` と同じ通し番号
//!   （メッシュの順 × サブメッシュの順）。しきい値で面を選ぶのは呼ぶ側（重みがしきい値以上で、0 より大きい面）。
//! - 名前の道: 根から骨までの名前の並び。別のファイルのモデルへ骨の組を持ち越すとき、名前だけでなく上の骨の並びも合う骨にだけ
//!   対応させる（同じ名前の骨が別の分岐にあっても取り違えない）。同じ親の下に同じ名前の骨が複数あるなど、決まらないときは断る。

use rayon::prelude::*;

use super::Rig;

/// 名前の道が骨に決まらない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BonePathError {
    /// 道が空。
    Empty,
    /// 道の `at` 番目（0 から）の名前の骨が、その上の骨の下に無い。
    NotFound { at: usize },
    /// 道の `at` 番目の名前の骨が、同じ親の下に複数ある。
    Ambiguous { at: usize },
}

impl Rig {
    /// 骨の名前の道（根から、その骨まで）。
    pub fn bone_path(&self, bone: usize) -> Vec<String> {
        let mut path = Vec::new();
        let mut at = Some(bone as u32);
        while let Some(i) = at {
            path.push(self.bones[i as usize].name.clone());
            at = self.bones[i as usize].parent;
        }
        path.reverse();
        path
    }

    /// 名前の道に合う骨（根から順に、名前が合う子を 1 つずつ下る。同じ名前が並ぶときは `Ambiguous`）。
    pub fn resolve_bone_path<S: AsRef<str>>(&self, path: &[S]) -> Result<usize, BonePathError> {
        if path.is_empty() {
            return Err(BonePathError::Empty);
        }
        let mut current: Option<usize> = None;
        for (at, name) in path.iter().enumerate() {
            let name = name.as_ref();
            let candidates: Vec<usize> = match current {
                None => self.roots().collect(),
                Some(b) => self.children(b).iter().map(|&c| c as usize).collect(),
            };
            let mut matching = candidates
                .into_iter()
                .filter(|&c| self.bones[c].name == name);
            let first = matching.next().ok_or(BonePathError::NotFound { at })?;
            if matching.next().is_some() {
                return Err(BonePathError::Ambiguous { at });
            }
            current = Some(first);
        }
        current.ok_or(BonePathError::Empty)
    }

    /// 骨とその子孫の印（骨の数の長さ）。範囲外の骨は全部 false。
    pub fn subtree(&self, bone: usize) -> Vec<bool> {
        let mut out = vec![false; self.bones.len()];
        if bone >= self.bones.len() {
            return out;
        }
        // 親は子より前に並ぶので、前から 1 回で決まる
        out[bone] = true;
        for i in bone + 1..self.bones.len() {
            if let Some(p) = self.bones[i].parent {
                if out[p as usize] {
                    out[i] = true;
                }
            }
        }
        out
    }

    /// 三角形ごとの、選んだ骨（`selected` は骨の数の長さの印）の影響の重み（面の 3 頂点のウェイトの平均）。
    /// 並びは `model_triangles` の三角形の通し番号と同じ。
    pub fn triangle_bone_weights(&self, selected: &[bool]) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.triangle_count());
        for m in &self.meshes {
            let on: Vec<bool> = m
                .skin
                .joints
                .iter()
                .map(|j| selected.get(j.bone as usize).copied().unwrap_or(false))
                .collect();
            let vertices = m.mesh.positions.len();
            let weights: Vec<f32> = (0..vertices)
                .into_par_iter()
                .map(|v| {
                    let list = m.skin.influences_of(v);
                    if list.is_empty() {
                        match m.skin.fallback {
                            Some(f) if on[f as usize] => 1.0,
                            _ => 0.0,
                        }
                    } else {
                        list.iter()
                            .filter(|i| on[i.joint as usize])
                            .map(|i| i.weight)
                            .sum::<f32>()
                            .min(1.0)
                    }
                })
                .collect();
            for s in &m.mesh.submeshes {
                for t in s.indices.chunks_exact(3) {
                    let sum =
                        weights[t[0] as usize] + weights[t[1] as usize] + weights[t[2] as usize];
                    out.push(sum / 3.0);
                }
            }
        }
        out
    }
}

