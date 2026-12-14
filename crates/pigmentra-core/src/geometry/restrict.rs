//! 三角形の一部だけを残したスナップショット（3D ビューで一部の面を見せない・当てない）。
//!
//! - 隣り合わせは元のスナップショットのものを写す（残した三角形どうしの隣だけ。溶接し直さない）。ポーズで継ぎ目がずれた形から
//!   組み直すと、離れた継ぎ目でダブが止まるので、つながりは元の形のものを使う（`reposition` と同じ考え方）。
//! - BVH は残した三角形で作り直す。ブラシの大きさの基準（`brush_scale`）は元の値を引き継ぐ（面を隠してもブラシの大きさは変わらない）。

use super::build::{self, Cancel};
use super::{GeometryError, SurfaceGeometry, SurfaceTriangle};

impl SurfaceGeometry {
    /// `keep`（元の三角形ごと）が true の三角形だけを残した、新しい世代のスナップショット。
    /// `triangles` は残した三角形（元の並びのまま。数は `keep` の true の数）で、位置はポーズで元と違ってよく、スロット・マテリアルの
    /// 番号は残した側で組み直した番号でよい。レンダラーと UV は元と同じでなければ `Mismatch`。
    pub fn restrict(
        &self,
        keep: &[bool],
        triangles: Vec<SurfaceTriangle>,
        revision: u32,
    ) -> Result<SurfaceGeometry, GeometryError> {
        let n = self.triangles.len();
        if keep.len() != n {
            return Err(GeometryError::Mismatch);
        }
        let mut new_index = vec![u32::MAX; n];
        let mut kept = 0usize;
        for (i, &k) in keep.iter().enumerate() {
            if k {
                new_index[i] = kept as u32;
                kept += 1;
            }
        }
        if kept != triangles.len() {
            return Err(GeometryError::Mismatch);
        }
        for (i, old) in self.triangles.iter().enumerate() {
            if !keep[i] {
                continue;
            }
            let new = &triangles[new_index[i] as usize];
            if new.renderer != old.renderer
                || new.uv_a != old.uv_a
                || new.uv_b != old.uv_b
                || new.uv_c != old.uv_c
            {
                return Err(GeometryError::Mismatch);
            }
        }
        let mut offsets = Vec::with_capacity(kept + 1);
        let mut neighbors = Vec::new();
        offsets.push(0u32);
        for i in 0..n {
            if !keep[i] {
                continue;
            }
            neighbors.extend(
                self.neighbors(i)
                    .iter()
                    .filter(|&&j| keep[j as usize])
                    .map(|&j| new_index[j as usize]),
            );
            offsets.push(neighbors.len() as u32);
        }
        let mut g = build::build(
            triangles,
            revision,
            self.seam_tolerance,
            Cancel(None),
            Some((offsets, neighbors, self.non_manifold_edge_count)),
        )?;
        g.brush_scale = self.brush_scale;
        Ok(g)
    }
}

