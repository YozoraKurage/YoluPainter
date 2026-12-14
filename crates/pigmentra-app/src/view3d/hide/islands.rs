//! ハイドのモードで隠す単位（UV アイランド）の索引: UV と 3D の位置の両方で辺を共有してつながる面の組（同じスロットの中だけ。UV は
//! 1e-6・位置は 1e-5 に丸めた頂点で比べる。バケツの「UV アイランド」と同じ丸めで、位置でもつながることを足したもの）。UV だけで
//! つなぐと、左右の UV を重ねたモデルで反対側の面まで 1 つになって隠れるので、位置でも分ける（左右を重ねていないモデルでは、
//! バケツの UV アイランドと同じ組になる）。三角形の番号は受けたままの形のもの。形（休みの形）ごとに 1 回だけ作る。

use std::collections::HashMap;
use std::sync::Arc;

use pigmentra_core::geometry::{SurfaceGeometry, SurfaceTriangle};

/// 頂点の鍵（UV の x・y と位置の x・y・z を丸めた整数）。
type Vertex = [i64; 5];

fn quantize(v: f32, scale: f64) -> i64 {
    // バケツの UV アイランド（core の `region`）と同じ丸め（倍精度、偶数への丸め）
    (v as f64 * scale).round_ties_even() as i64
}

fn corners(t: &SurfaceTriangle) -> [Vertex; 3] {
    let key = |uv: pigmentra_core::glam::Vec2, p: pigmentra_core::glam::Vec3| {
        [
            quantize(uv.x, 1e6),
            quantize(uv.y, 1e6),
            quantize(p.x, 1e5),
            quantize(p.y, 1e5),
            quantize(p.z, 1e5),
        ]
    };
    [key(t.uv_a, t.a), key(t.uv_b, t.b), key(t.uv_c, t.c)]
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

/// アイランドの索引（三角形 → アイランドの番号、アイランド → 三角形。番号は、いちばん小さい三角形の番号の順）。
#[derive(Debug)]
pub struct IslandIndex {
    /// 作った形（アドレスと世代）。
    key: (usize, u32),
    of: Vec<u32>,
    members: Vec<Arc<[u32]>>,
}

impl IslandIndex {
    pub fn new(g: &Arc<SurfaceGeometry>) -> IslandIndex {
        let triangles = g.triangles();
        let n = triangles.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        let mut edges: HashMap<(i32, Vertex, Vertex), u32> = HashMap::with_capacity(n * 2);
        for (i, t) in triangles.iter().enumerate() {
            let [a, b, c] = corners(t);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let edge = if p <= q {
                    (t.material_slot, p, q)
                } else {
                    (t.material_slot, q, p)
                };
                match edges.entry(edge) {
                    std::collections::hash_map::Entry::Occupied(o) => {
                        let (x, y) = (find(&mut parent, i as u32), find(&mut parent, *o.get()));
                        if x != y {
                            parent[x.max(y) as usize] = x.min(y);
                        }
                    }
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(i as u32);
                    }
                }
            }
        }
        let mut of = vec![0u32; n];
        let mut members: Vec<Vec<u32>> = Vec::new();
        let mut ids: HashMap<u32, u32> = HashMap::new();
        for i in 0..n as u32 {
            let root = find(&mut parent, i);
            let id = *ids.entry(root).or_insert_with(|| {
                members.push(Vec::new());
                (members.len() - 1) as u32
            });
            of[i as usize] = id;
            members[id as usize].push(i);
        }
        IslandIndex {
            key: (Arc::as_ptr(g) as usize, g.revision()),
            of,
            members: members.into_iter().map(Arc::from).collect(),
        }
    }

    /// この形から作った索引か。
    pub fn is_for(&self, g: &Arc<SurfaceGeometry>) -> bool {
        self.key == (Arc::as_ptr(g) as usize, g.revision())
    }

    /// アイランドの数。
    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// 三角形の数。
    pub fn triangle_count(&self) -> usize {
        self.of.len()
    }

    /// この三角形（受けたままの形の番号）のアイランド。
    pub fn island_of(&self, triangle: u32) -> Option<u32> {
        self.of.get(triangle as usize).copied()
    }

    /// アイランドの三角形（昇順）。
    pub fn triangles(&self, island: u32) -> &[u32] {
        self.members
            .get(island as usize)
            .map(|m| &m[..])
            .unwrap_or_default()
    }
}

