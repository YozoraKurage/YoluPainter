//! 位置だけが変わったスナップショット（ポーズを付けた形）: 三角形の並び・UV・スロットは同じで、隣り合わせは元の形のものを使い、
//! BVH は木の形を保って箱だけ当て直す（refit）か、作り直す。
//!
//! - 隣り合わせを元の形のまま使うのは、つながりがポーズで変わらないため（ポーズで継ぎ目の頂点のウェイトがわずかに違って離れても、
//!   腕が体に触れても、面のつながりは元の形のもの）。溶接し直すと、ポーズによってダブが継ぎ目で止まったり触れた面へ漏れたりする。
//! - refit の箱は、同じ木の形で一から組んだときと同じ値になる（葉はその三角形の箱の min・max、内側は子の min・max の和。
//!   一から組むときも部分木の三角形の箱の min・max なので、集合が同じなら同じ値）。木の形が元の形に合っているほど速い。
//! - ブラシの大きさの基準（`brush_scale`）は元のスナップショットのものを引き継ぐ（ポーズで箱が変わってもブラシは同じ大きさ）。

use std::time::Instant;

use super::unity::{finite2, finite3, fmax, magnitude, vmax, vmin, Bounds};
use super::{BuildTimings, GeometryError, SurfaceGeometry, SurfaceTriangle};

/// 位置を変えたときの BVH の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BvhUpdate {
    /// 木の形はそのままで箱だけ当て直す（速い。大きく形が変わると箱が重なって当たりが遅くなる）。
    Refit,
    /// 新しい位置で作り直す（隣り合わせは元のまま）。
    Rebuild,
}

impl SurfaceGeometry {
    /// 同じ三角形（並び・レンダラー・スロット・マテリアル・UV）の位置だけを変えた、新しい世代のスナップショット。
    /// 三角形の数・スロット・UV が違えば `Mismatch`、位置が有限でなければ `NonFinite`。
    pub fn reposition(
        &self,
        triangles: Vec<SurfaceTriangle>,
        revision: u32,
        bvh: BvhUpdate,
    ) -> Result<SurfaceGeometry, GeometryError> {
        if triangles.len() != self.triangles.len()
            || triangles.iter().zip(&self.triangles).any(|(a, b)| {
                a.renderer != b.renderer
                    || a.material_slot != b.material_slot
                    || a.material != b.material
                    || a.uv_a != b.uv_a
                    || a.uv_b != b.uv_b
                    || a.uv_c != b.uv_c
            })
        {
            return Err(GeometryError::Mismatch);
        }
        if bvh == BvhUpdate::Rebuild {
            let mut g = super::build::build(
                triangles,
                revision,
                self.seam_tolerance,
                super::build::Cancel(None),
                Some((
                    self.adjacency_offsets.clone(),
                    self.adjacency.clone(),
                    self.non_manifold_edge_count,
                )),
            )?;
            g.brush_scale = self.brush_scale;
            return Ok(g);
        }
        let clock = Instant::now();
        let mut boxes = Vec::with_capacity(triangles.len());
        let mut bounds = match triangles.first() {
            Some(t) => t.bounds(),
            None => Bounds::new(glam::Vec3::ZERO, glam::Vec3::ZERO),
        };
        for t in &triangles {
            if !finite3(t.a)
                || !finite3(t.b)
                || !finite3(t.c)
                || !finite2(t.uv_a)
                || !finite2(t.uv_b)
                || !finite2(t.uv_c)
                || !finite3(super::unity::cross(t.b - t.a, t.c - t.a))
            {
                return Err(GeometryError::NonFinite);
            }
            let b = t.bounds();
            boxes.push((b.min(), b.max()));
            bounds.encapsulate(&b);
        }
        if !finite3(bounds.size()) {
            return Err(GeometryError::BoundsOverflow);
        }
        let snapshot_ms = clock.elapsed().as_secs_f64() * 1000.0;
        let clock = Instant::now();
        let mut nodes = self.nodes.clone();
        // 前順なので子は親より後ろ。後ろから回せば子が先に決まる
        let mut raw = vec![(glam::Vec3::ZERO, glam::Vec3::ZERO); nodes.len()];
        for id in (0..nodes.len()).rev() {
            let n = nodes[id];
            let (min, max) = if n.count == 0 {
                let (l, r) = (raw[n.left as usize], raw[n.right as usize]);
                (vmin(l.0, r.0), vmax(l.1, r.1))
            } else {
                let first = boxes[self.indices[n.start as usize] as usize];
                let (mut min, mut max) = first;
                for i in n.start + 1..n.start + n.count {
                    let b = boxes[self.indices[i as usize] as usize];
                    min = vmin(min, b.0);
                    max = vmax(max, b.1);
                }
                (min, max)
            };
            raw[id] = (min, max);
            let node = &mut nodes[id];
            node.bounds.set_min_max(min, max);
            node.lo = node.bounds.min();
            node.hi = node.bounds.max();
        }
        let bvh_ms = clock.elapsed().as_secs_f64() * 1000.0;
        Ok(SurfaceGeometry {
            triangles,
            adjacency_offsets: self.adjacency_offsets.clone(),
            adjacency: self.adjacency.clone(),
            indices: self.indices.clone(),
            nodes,
            visibility_epsilon: fmax(0.000_000_1, magnitude(bounds.size()) * 0.000_001),
            seam_tolerance: self.seam_tolerance,
            revision,
            bounds,
            non_manifold_edge_count: self.non_manifold_edge_count,
            brush_scale: self.brush_scale,
            timings: BuildTimings {
                snapshot_ms,
                adjacency_ms: 0.0,
                bvh_ms,
            },
            projection_cache: std::sync::Mutex::new(
                self.projection_cache
                    .lock()
                    .map(|c| c.clone())
                    .unwrap_or_default(),
            ),
        })
    }

    /// BVH の箱の表面積の和（葉と内側。refit で木の形が合わなくなった度合いを見る目安。計測用）。
    pub fn bvh_surface_area(&self) -> f64 {
        self.nodes
            .iter()
            .map(|n| {
                let s = n.bounds.size();
                2.0 * (s.x as f64 * s.y as f64 + s.y as f64 * s.z as f64 + s.z as f64 * s.x as f64)
            })
            .sum()
    }
}

