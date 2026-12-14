//! 範囲の索引: クリックした三角形から辿る範囲（三角形・メッシュの塊・UV アイランド・マテリアル）を、ジオメトリごとに 1 回の連結成分の
//! 計算で作っておき、カーソルが動くたびに引き直さない（core の `region` は呼ぶたびに全三角形の辺の表を作るので、ホバーのたびには使えない）。
//! 範囲の定義は core の `region` と同じ（同じスロットの中だけ、UV は 1e-6・位置は 1e-5 に量子化した頂点で辺を共有するもの）で、試験が
//! 全三角形・全種類で core と一致することを確かめる。
//!
//! 2D キャンバスで UV の点の下の三角形を引くための格子（`UvGrid`）と、範囲の UV の輪郭（`outline`）もここ。

use std::collections::HashMap;
use std::sync::Arc;

use pigmentra_core::geometry::{MaterialSet, SurfaceGeometry, SurfaceRegionKind, SurfaceTriangle};
use pigmentra_core::glam::Vec2;

type Vertex = (i64, i64, i64);
type UvPoint = (i64, i64);
type EdgeKey = (i32, Vertex, Vertex);

fn quantize(v: f32, scale: f64) -> i64 {
    // C# の (long)Math.Round(x * scale)（float × double は倍精度、偶数への丸め）
    (v as f64 * scale).round_ties_even() as i64
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

fn union(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(parent, a), find(parent, b));
    if a != b {
        parent[a.max(b) as usize] = a.min(b);
    }
}

/// 連結成分の番号（最小の三角形の番号の順）と、成分ごとの三角形（昇順）。
fn components(parent: &mut [u32]) -> (Vec<u32>, Vec<Vec<u32>>) {
    let n = parent.len();
    let mut of = vec![0u32; n];
    let mut members: Vec<Vec<u32>> = Vec::new();
    let mut ids: HashMap<u32, u32> = HashMap::new();
    for i in 0..n as u32 {
        let root = find(parent, i);
        let id = *ids.entry(root).or_insert_with(|| {
            members.push(Vec::new());
            (members.len() - 1) as u32
        });
        of[i as usize] = id;
        members[id as usize].push(i);
    }
    (of, members)
}

/// 辺を共有する三角形をつなぐ。`key` は三角形の 3 頂点を量子化した頂点にする。
fn connect(
    triangles: &[SurfaceTriangle],
    key: impl Fn(&SurfaceTriangle) -> [Vertex; 3],
) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut parent: Vec<u32> = (0..triangles.len() as u32).collect();
    let mut edges: HashMap<EdgeKey, u32> = HashMap::with_capacity(triangles.len() * 2);
    for (i, t) in triangles.iter().enumerate() {
        let [a, b, c] = key(t);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let edge = if p <= q {
                (t.material_slot, p, q)
            } else {
                (t.material_slot, q, p)
            };
            match edges.entry(edge) {
                std::collections::hash_map::Entry::Occupied(o) => {
                    union(&mut parent, i as u32, *o.get())
                }
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(i as u32);
                }
            }
        }
    }
    components(&mut parent)
}

/// 範囲の索引（ジオメトリごと）。
pub struct RegionIndex {
    geometry: Arc<SurfaceGeometry>,
    island: Vec<u32>,
    island_members: Vec<Vec<u32>>,
    part: Vec<u32>,
    part_members: Vec<Vec<u32>>,
    materials: Vec<(i32, Vec<u32>)>,
    /// 0, 1, 2, …（三角形 1 つの範囲を借りて返すための並び）。
    identity: Vec<u32>,
}

impl RegionIndex {
    pub fn new(geometry: &Arc<SurfaceGeometry>) -> RegionIndex {
        let triangles = geometry.triangles();
        let (island, island_members) = connect(triangles, |t| {
            [t.uv_a, t.uv_b, t.uv_c].map(|uv| (quantize(uv.x, 1e6), quantize(uv.y, 1e6), 0))
        });
        let (part, part_members) = connect(triangles, |t| {
            [t.a, t.b, t.c].map(|p| (quantize(p.x, 1e5), quantize(p.y, 1e5), quantize(p.z, 1e5)))
        });
        let mut by_material: std::collections::BTreeMap<i32, Vec<u32>> = Default::default();
        for (i, t) in triangles.iter().enumerate() {
            by_material.entry(t.material).or_default().push(i as u32);
        }
        RegionIndex {
            geometry: geometry.clone(),
            island,
            island_members,
            part,
            part_members,
            materials: by_material.into_iter().collect(),
            identity: (0..triangles.len() as u32).collect(),
        }
    }

    /// この索引が `geometry` のものか。
    pub fn is_for(&self, geometry: &Arc<SurfaceGeometry>) -> bool {
        Arc::ptr_eq(&self.geometry, geometry)
    }

    pub fn geometry(&self) -> &Arc<SurfaceGeometry> {
        &self.geometry
    }

    /// 三角形 `triangle` を含む範囲の三角形の番号（昇順）。
    pub fn region(&self, triangle: u32, kind: SurfaceRegionKind) -> &[u32] {
        let i = triangle as usize;
        match kind {
            SurfaceRegionKind::Triangle => &self.identity[i..=i],
            SurfaceRegionKind::UvIsland => &self.island_members[self.island[i] as usize],
            SurfaceRegionKind::MeshPart => &self.part_members[self.part[i] as usize],
            SurfaceRegionKind::Material => {
                let m = self.geometry.triangles()[i].material;
                self.materials
                    .iter()
                    .find(|(k, _)| *k == m)
                    .map(|(_, v)| v.as_slice())
                    .unwrap_or_default()
            }
        }
    }

    /// 範囲の同一性の鍵（同じ範囲なら同じ値。ホバーの強調を引き直すかの判定）。
    pub fn key(&self, triangle: u32, kind: SurfaceRegionKind) -> u64 {
        let i = triangle as usize;
        match kind {
            SurfaceRegionKind::Triangle => (1 << 60) | triangle as u64,
            SurfaceRegionKind::UvIsland => (2 << 60) | self.island[i] as u64,
            SurfaceRegionKind::MeshPart => (3 << 60) | self.part[i] as u64,
            SurfaceRegionKind::Material => {
                (4 << 60) | self.geometry.triangles()[i].material as u32 as u64
            }
        }
    }

    /// [`region`](Self::region) の、テクスチャセットのマテリアルの組 `set` を見る形: マテリアルの範囲は、`triangle` のマテリアルが組に
    /// 入っていれば組の全部のマテリアルの三角形（昇順。同じテクスチャに描く面の全部）。ほかの種類は `region` と同じ。
    pub fn region_in(
        &self,
        triangle: u32,
        kind: SurfaceRegionKind,
        set: &MaterialSet,
    ) -> std::borrow::Cow<'_, [u32]> {
        let m = self.geometry.triangles()[triangle as usize].material;
        if kind != SurfaceRegionKind::Material || set.len() < 2 || !set.contains(m) {
            return std::borrow::Cow::Borrowed(self.region(triangle, kind));
        }
        let mut out: Vec<u32> = self
            .materials
            .iter()
            .filter(|(k, _)| set.contains(*k))
            .flat_map(|(_, v)| v.iter().copied())
            .collect();
        out.sort_unstable();
        std::borrow::Cow::Owned(out)
    }

    /// [`key`](Self::key) の、`region_in` と同じ範囲で同じになる形。
    pub fn key_in(&self, triangle: u32, kind: SurfaceRegionKind, set: &MaterialSet) -> u64 {
        let m = self.geometry.triangles()[triangle as usize].material;
        match (kind, set.first()) {
            (SurfaceRegionKind::Material, Some(first)) if set.len() > 1 && set.contains(m) => {
                (4 << 60) | first as u32 as u64
            }
            _ => self.key(triangle, kind),
        }
    }

    /// 範囲の UV の輪郭（範囲の中で 1 つの三角形にしか属さない辺。UV の座標。三角形・UV アイランドは UV 上の外周、
    /// メッシュの塊・マテリアルは複数のアイランドの外周）。
    pub fn outline(&self, region: &[u32]) -> Vec<[Vec2; 2]> {
        let triangles = self.geometry.triangles();
        let mut count: HashMap<(UvPoint, UvPoint), (u32, [Vec2; 2])> = HashMap::new();
        for &i in region {
            let t = &triangles[i as usize];
            let q = |v: Vec2| (quantize(v.x, 1e6), quantize(v.y, 1e6));
            for (a, b) in [(t.uv_a, t.uv_b), (t.uv_b, t.uv_c), (t.uv_c, t.uv_a)] {
                let key = if q(a) <= q(b) {
                    (q(a), q(b))
                } else {
                    (q(b), q(a))
                };
                count.entry(key).or_insert((0, [a, b])).0 += 1;
            }
        }
        let mut out: Vec<_> = count
            .into_values()
            .filter(|(n, _)| *n == 1)
            .map(|(_, e)| e)
            .collect();
        // 並びを決める（同じ範囲は同じ線の列）
        out.sort_by(|a, b| {
            let key = |e: &[Vec2; 2]| {
                (
                    e[0].x.to_bits(),
                    e[0].y.to_bits(),
                    e[1].x.to_bits(),
                    e[1].y.to_bits(),
                )
            };
            key(a).cmp(&key(b))
        });
        out
    }
}

/// UV の点の下の三角形を引く格子（core のもの。2D のストロークの 3D の対称も同じ格子を使う）。
pub use pigmentra_core::geometry::UvGrid;

