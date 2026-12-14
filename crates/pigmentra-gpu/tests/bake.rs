//! GPU ベイクを CPU（`pigmentra_core::mesh_maps::bake`）と照らす。全バイト一致は求めない（f32 と f64、UV の覆いの境の判定、レイの当たり外れ）。
//! アダプターが無いときは理由を標準エラーへ出して終わる（Rust の集計では passed なので `--nocapture` の出力を確かめる）。
//! 環境変数 `PIGMENTRA_REQUIRE_GPU` を設定すると、スキップせず失敗にする（アダプターのある環境で試験が実行されたことの確認用）。
#[path = "support/gpu_lease.rs"]
mod gpu_lease;
#[path = "support/meshes.rs"]
mod meshes;
use meshes::*;
use pigmentra_core::mesh_maps::{
    bake, BakedMeshMap, MeshBakeBudget, MeshBakeInput, MeshBakeSettings, MeshBakeStatus,
    MeshMapKind,
};
use pigmentra_gpu::{BakeGpu, GpuBakeError, GpuBakeOptions};

/// アダプターが無くて試験を飛ばす。`PIGMENTRA_REQUIRE_GPU` があれば、飛ばさず失敗にする。
fn skipped(why: &str) {
    eprintln!("GPU ベイクテストをスキップ: {why}");
    assert!(
        std::env::var_os("PIGMENTRA_REQUIRE_GPU").is_none(),
        "PIGMENTRA_REQUIRE_GPU があるのに GPU を使えない: {why}"
    );
}

fn gpu() -> Option<BakeGpu> {
    gpu_lease::lease();
    match BakeGpu::new(GpuBakeOptions {
        allow_software: true,
        ray_query: false,
        ..Default::default()
    }) {
        Ok(g) => {
            eprintln!("GPU ベイクテスト: {}", g.adapter());
            Some(g)
        }
        Err(GpuBakeError::Unavailable(e)) => {
            assert!(e.starts_with("GPU 利用不可:"), "{e}");
            skipped(&e);
            None
        }
        Err(e) => panic!("GPU の初期化に失敗: {e}"),
    }
}

/// ray query の道を試すアダプター。ray query の機能つきでデバイスを作れたときだけ返す（ソフトウェアの描画は対応しないので、
/// 使えなければ理由を出して飛ばす）。`PIGMENTRA_REQUIRE_RAY_QUERY` があれば、飛ばさず失敗にする（ray query のあるアダプターで
/// 試験が実行されたことの確認用）。
fn gpu_ray_query() -> Option<BakeGpu> {
    gpu_lease::lease();
    let why = match BakeGpu::new(GpuBakeOptions {
        allow_software: true,
        ray_query: true,
        ..Default::default()
    }) {
        Ok(g) if g.adapter().ray_query => {
            eprintln!("ray query のテスト: {}", g.adapter());
            return Some(g);
        }
        Ok(g) => format!("{} は ray query を使えない", g.adapter()),
        Err(e) => e.to_string(),
    };
    eprintln!("ray query のテストをスキップ: {why}");
    assert!(
        std::env::var_os("PIGMENTRA_REQUIRE_RAY_QUERY").is_none(),
        "PIGMENTRA_REQUIRE_RAY_QUERY があるのに ray query を使えない: {why}"
    );
    None
}

/// compute の道と、使えるなら ray query の道（同じ許容で CPU と照らす）。
struct Gpus {
    compute: BakeGpu,
    ray_query: Option<BakeGpu>,
}
fn gpus() -> Option<Gpus> {
    let compute = gpu()?;
    Some(Gpus {
        compute,
        ray_query: gpu_ray_query(),
    })
}
fn run_all(
    g: &mut Gpus,
    input: &MeshBakeInput,
    reference: Option<&MeshBakeInput>,
    settings: &MeshBakeSettings,
) -> Vec<(MeshMapKind, Diff)> {
    let out = run(&mut g.compute, input, reference, settings, false);
    if let Some(rq) = &mut g.ray_query {
        eprintln!("  -- ray query の道 --");
        let _ = run(rq, input, reference, settings, true);
    }
    out
}

/// マップ 1 枚の CPU との差。値は 16 bit（0〜65535）。
#[derive(Debug, Default)]
pub struct Diff {
    pub max: u32,
    pub mean: f64,
    /// 差が 0.5%（328）を超えるテクセルの割合（覆うテクセルのうち）。
    pub over_half_percent: f64,
    /// 差が 5%（3277）を超えるテクセルの割合。
    pub over_five_percent: f64,
    pub covered: usize,
}
fn diff(cpu: &BakedMeshMap, gpu: &BakedMeshMap) -> Diff {
    let ch = cpu.channels();
    let mut d = Diff::default();
    let mut sum = 0f64;
    let (mut a, mut b) = (0usize, 0usize);
    for i in 0..cpu.coverage().len() {
        if cpu.coverage()[i] == 0 || gpu.coverage()[i] == 0 {
            continue;
        }
        d.covered += 1;
        let mut worst = 0u32;
        for c in 0..ch {
            let x = cpu.data()[i * ch + c];
            let y = gpu.data()[i * ch + c];
            let e = u32::from(x.abs_diff(y));
            sum += f64::from(e);
            worst = worst.max(e);
        }
        d.max = d.max.max(worst);
        a += usize::from(worst > 328);
        b += usize::from(worst > 3277);
    }
    d.mean = sum / (d.covered * ch).max(1) as f64;
    d.over_half_percent = a as f64 / d.covered.max(1) as f64;
    d.over_five_percent = b as f64 / d.covered.max(1) as f64;
    d
}
/// 許し幅（16 bit の値で数える）。根拠は README の「CPU との差」。
/// - 高ポリへの投影なし: 光線を飛ばさないマップは f32 の丸めだけなので最大 8（計測は 1）、光線のマップは f32 と f64 でレイの当たり外れが
///   変わるサンプルがあるので、0.5% を超えるテクセルは 0.2% 以下、5% を超えるテクセルは 0.05% 以下、最大は 6%（計測は最大 2.8%・0.012%・0）。
///   ID・不透明度は値が合う。
/// - 高ポリへの投影あり: 投影の光線が当たるか外れるかが f32 と f64 で分かれるテクセルは別の面（または外れ）の値になり、差は 0 と 1 や別の
///   部品の色まで大きくなる（69312 面の高ポリ・2048² で 5 / 約 400 万テクセル）。差の大きさは抑えず、0.5% を超えるテクセルの割合を 0.2% 以下、
///   平均を 2 以下に抑える。
fn check_tolerance(kind: MeshMapKind, d: &Diff, projected: bool) {
    use MeshMapKind::*;
    if projected {
        assert!(
            d.over_half_percent <= 0.002,
            "{kind:?} の 0.5% 超 {}",
            d.over_half_percent
        );
        assert!(d.mean <= 2.0, "{kind:?} の平均差 {}", d.mean);
        return;
    }
    match kind {
        AmbientOcclusion | Thickness | BentNormal => {
            assert!(d.max <= 3932, "{kind:?} の最大差 {} が 6% を超える", d.max);
            assert!(
                d.over_half_percent <= 0.002,
                "{kind:?} の 0.5% 超 {}",
                d.over_half_percent
            );
            assert!(
                d.over_five_percent <= 0.0005,
                "{kind:?} の 5% 超 {}",
                d.over_five_percent
            );
        }
        Id | Opacity => assert_eq!(d.max, 0, "{kind:?} は値が合う"),
        _ => assert!(d.max <= 8, "{kind:?} の最大差 {} が 8 を超える", d.max),
    }
}
fn coverage_mismatch(cpu: &BakedMeshMap, gpu: &BakedMeshMap) -> (usize, usize) {
    let mut wrong = 0;
    let mut covered = 0;
    for (a, b) in cpu.coverage().iter().zip(gpu.coverage()) {
        covered += usize::from(*a != 0);
        wrong += usize::from(a != b);
    }
    (wrong, covered)
}

fn run(
    g: &mut BakeGpu,
    input: &MeshBakeInput,
    reference: Option<&MeshBakeInput>,
    settings: &MeshBakeSettings,
    expect_ray_query: bool,
) -> Vec<(MeshMapKind, Diff)> {
    let budget = MeshBakeBudget::default();
    let cpu = bake(input, settings, &budget, None, reference, |_, _| true).unwrap();
    let baked = g
        .bake(input, settings, &budget, None, reference, |_, _| true)
        .unwrap_or_else(|e| panic!("GPU ベイクに失敗: {e}"));
    if expect_ray_query {
        // 自己照合に通らず compute に戻ったのでは、ray query の道を試したことにならない
        assert_eq!(
            baked.stats.method,
            pigmentra_gpu::GpuBakeMethod::RayQuery,
            "ray query の道を使えなかった: {:?}",
            baked.stats.ray_query_note
        );
        eprintln!("  {}", baked.stats.ray_query_note.as_deref().unwrap_or(""));
    }
    let gpu = baked.result;
    assert_eq!(gpu.status, MeshBakeStatus::Completed);
    assert_eq!(gpu.maps.len(), cpu.maps.len());
    let (wrong, covered) = coverage_mismatch(&cpu.maps[0], &gpu.maps[0]);
    eprintln!(
        "  覆い: 食い違い {wrong} / {covered}（{:.4}%）、dispatch {} 回、最長 {:.1} ms、帯 {}、入力 {} KiB",
        wrong as f64 / covered.max(1) as f64 * 100.0,
        baked.stats.dispatches,
        baked.stats.max_dispatch_ms,
        baked.stats.bands,
        baked.stats.input_bytes >> 10,
    );
    assert!(
        wrong as f64 <= covered as f64 * 0.001,
        "覆いの食い違いが多い: {wrong} / {covered}"
    );
    cpu.maps
        .iter()
        .zip(&gpu.maps)
        .map(|(c, g)| {
            assert_eq!(c.provenance(), g.provenance());
            let d = diff(c, g);
            check_tolerance(c.kind(), &d, reference.is_some());
            eprintln!(
                "  {:>16}: 最大差 {:>5}（{:.3}%）、平均 {:.2}、0.5% 超 {:.4}%、5% 超 {:.4}%",
                c.kind().name(),
                d.max,
                d.max as f64 / 655.35,
                d.mean,
                d.over_half_percent * 100.0,
                d.over_five_percent * 100.0
            );
            (c.kind(), d)
        })
        .collect()
}

fn all_maps(width: i32, height: i32) -> MeshBakeSettings {
    MeshBakeSettings {
        width,
        height,
        target_slot: -1,
        padding: 4,
        antialiasing: 2,
        maps: MeshMapKind::ALL.to_vec(),
        ao_samples: 32,
        thickness_samples: 32,
        curvature_radius: 0.05,
        ..Default::default()
    }
}

#[test]
fn projection_from_a_displaced_high_poly() {
    let Some(mut g) = gpus() else { return };
    let low = input_with_normals(&skewed(cube(4, 0.8, 0.0, 3)));
    let high = input_with_normals(&skewed(cube(16, 0.8, 0.06, 5)));
    let mut s = all_maps(128, 128);
    s.antialiasing = 1;
    s.reference_frontal = 0.1;
    s.reference_rear = 0.1;
    eprintln!(
        "低ポリ {} 面 ← 高ポリ {} 面",
        low.triangle_count(),
        high.triangle_count()
    );
    let _ = run_all(&mut g, &low, Some(&high), &s);
}
