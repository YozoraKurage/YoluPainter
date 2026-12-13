//! 公開の API だけで試す（もとはソースの中の試験）。

mod src {
    use pigmentra_core::{AdjustmentSettings, BlendMode, Rgba8};
    use pigmentra_gpu::*;
    #[allow(unused_imports)]
    use {
        bytemuck::{Pod, Zeroable},
        pigmentra_core::{BrushSettings, Channel, Document, PressureSwitches, Rect, TileCoord},
        plan::Plan,
        std::{fmt, sync::mpsc, time::Duration},
        wgpu::util::DeviceExt,
    };

    #[test]
    fn webgl2_limits_cannot_composite_but_the_default_limits_can() {
        assert!(device_can_composite(&wgpu::Limits::default()));
        assert!(!device_can_composite(
            &wgpu::Limits::downlevel_webgl2_defaults()
        ));
    }

    /// 面・命令・調整の表が多い文書（クリッピング・マスク・独立のグループ・表を引く調整）。
    fn busy_doc() -> Document {
        let mut d = Document::with_tile_size(37, 21, 16).unwrap();
        let mut seed = 0x2468_ace1u32;
        let mut paint = |d: &mut Document, name: &str| {
            let l = d.add_layer(name).unwrap();
            for y in 0..d.height() {
                for x in 0..d.width() {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let alpha = [255, 170, 60][(x as usize + y as usize) % 3];
                    d.set_pixel(
                        l,
                        x,
                        y,
                        Rgba8::new(seed as u8, (seed >> 8) as u8, (seed >> 16) as u8, alpha),
                    )
                    .unwrap();
                }
            }
            l
        };
        let _base = paint(&mut d, "下地");
        let a = paint(&mut d, "a");
        d.add_layer_mask(a).unwrap();
        for y in 0..d.height() {
            for x in 0..d.width() {
                d.set_mask_pixel(a, x, y, (x * 7 + y * 3) as u8).unwrap();
            }
        }
        let adj = d
            .add_adjustment_layer(
                "調整",
                AdjustmentSettings::levels(0.2, 0.8, 1.7, 0.1, 0.9).unwrap(),
                None,
                Some(a),
            )
            .unwrap();
        d.set_layer_clipping(adj, true).unwrap();
        let c = paint(&mut d, "c");
        d.set_layer_clipping(c, true).unwrap();
        d.set_layer_blend_mode(c, BlendMode::Multiply).unwrap();
        let l1 = paint(&mut d, "l1");
        let inner = d
            .add_adjustment_layer("中の調整", AdjustmentSettings::invert(), None, Some(l1))
            .unwrap();
        let grp = d.group_layers(&[l1, inner], "組").unwrap();
        d.set_layer_blend_mode(grp, BlendMode::Normal).unwrap();
        d
    }

    fn all_coords(d: &Document) -> Vec<TileCoord> {
        (0..d.height().div_ceil(d.tile_size()))
            .flat_map(|y| (0..d.width().div_ceil(d.tile_size())).map(move |x| TileCoord::new(x, y)))
            .collect()
    }

    /// 束の見積もり（`composite_bytes`）は、実際に `run` へ渡す量（全部のレイヤーが描かれたタイルの束）以上で、予算から束のタイル数を決めても
    /// `run` の予算の検査に引っかからない。タイルごとの面の数・命令の数・調整の表を含めて数える。
    #[test]
    fn composite_batch_estimate_covers_what_run_counts() {
        let d = busy_doc();
        let plan = Plan::build(&d, Channel::Color, true).unwrap();
        assert!(plan.slots.len() > 3 && plan.entries.len() > 6 && !plan.tables.is_empty());
        let tile_bytes = (d.tile_size() * d.tile_size() * 4) as u64;
        let metadata = plan.metadata();
        for tiles in 1..=64usize {
            let presence = vec![1u32; tiles * plan.slots.len()];
            let programs = tile_programs(&plan, &presence, tiles);
            let real = work_bytes(
                tiles as u64 * tile_bytes * plan.slots.len() as u64,
                (metadata.len() * std::mem::size_of::<LayerData>()) as u64,
                32,
                plan.tables.len() as u64 * 4,
                presence.len() as u64 * 4,
                programs.len() as u64 * 4,
                tiles as u64 * tile_bytes,
            );
            let estimate = composite_bytes(&plan, metadata.len(), tile_bytes, tiles as u64);
            assert!(
                real <= estimate,
                "{tiles} タイル: 実際 {real} > 見積もり {estimate}"
            );
            // 過大に見積もりすぎない: 命令の番号の列を全命令で数える差（束ごとに 2 つ分）だけ
            assert!(
                estimate - real <= (tiles * plan.entries.len() * 8) as u64,
                "{tiles} タイル: 実際 {real}、見積もり {estimate}"
            );
        }
    }

    /// 予算を 1 バイトずつ動かして、束のタイル数が 1・2 になる境の前後を通る。束のタイル数は予算に収まる最大で、`run` の予算の検査で
    /// 断られず（断られると表示の合成が以後ずっと CPU になる）、収まらない予算は「1 タイルを処理できない」と言う。
    #[test]
    fn composite_tiles_never_fails_the_run_budget_around_batch_boundaries() {
        let mut painter = match GpuPainter::new(Options::default()) {
            Ok(p) => p,
            Err(e) => {
                assert!(e.to_string().starts_with("GPU 利用不可:"), "{e}");
                eprintln!("GPU のテストをスキップ: {e}");
                // CI の画面の試験のジョブは PIGMENTRA_REQUIRE_GPU を付け、アダプターを取れないときに通った扱いにしない
                assert!(
                    std::env::var_os("PIGMENTRA_REQUIRE_GPU").is_none(),
                    "PIGMENTRA_REQUIRE_GPU があるのに GPU を使えない: {e}"
                );
                return;
            }
        };
        let d = busy_doc();
        let plan = Plan::build(&d, Channel::Color, true).unwrap();
        let tile_bytes = (d.tile_size() * d.tile_size() * 4) as u64;
        let coords = all_coords(&d);
        let slack = (8 * (plan.slots.len() + plan.entries.len() + 2) * 2) as u64 + 16;
        let mut worked = 0;
        for tiles in [1u64, 2] {
            let boundary = composite_bytes(&plan, plan.entries.len(), tile_bytes, tiles);
            for budget in boundary.saturating_sub(slack)..boundary + 8 {
                painter.options.budget_bytes = budget;
                match painter.composite_tiles(&d, Channel::Color, &coords[..tiles as usize]) {
                    Ok(out) => {
                        assert!(budget >= boundary || tiles > 1, "{budget} < {boundary}");
                        for t in &out.tiles {
                            let expected = d.composite(t.rect).unwrap();
                            let max = expected
                                .iter()
                                .zip(&t.pixels)
                                .map(|(a, b)| a.abs_diff(*b))
                                .max()
                                .unwrap();
                            assert!(max <= 2, "予算 {budget}: 最大差 {max}");
                        }
                        worked += 1;
                    }
                    Err(e) => assert!(
                        e.to_string().contains("1 タイルを処理できない"),
                        "予算 {budget}（束 {tiles} の境 {boundary}）: {e}"
                    ),
                }
            }
        }
        assert!(worked > 0, "境を越える予算で動いている");
    }
}

mod auto {
    use pigmentra_gpu::bake::auto::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::mesh_maps::{
            bake, MeshBakeBudget, MeshBakeInput, MeshBakeResult, MeshBakeSettings, MeshMapError,
        },
        pigmentra_gpu::bake::{BakeAdapter, BakeGpu, GpuBakeError, GpuBakeOptions, GpuBakeStats},
        std::{
            sync::{
                atomic::{AtomicBool, Ordering},
                Mutex,
            },
            time::{Duration, Instant},
        },
    };

    #[test]
    fn switching_ray_query_remakes_a_slot_that_could_not_be_made_and_clears_a_block() {
        let slot = GpuBakeSlot::new(GpuBakeOptions {
            ray_query: true,
            ..Default::default()
        });
        // ray query つきで作れなかった印の入ったスロット（ray query を切れば作れる GPU がある）
        let mut state = Slot::Unavailable {
            allow_software: false,
            ray_query: true,
            reason: "前の理由".into(),
        };
        let _ = slot.ensure(&mut state, false);
        assert!(
            matches!(&state, Slot::Unavailable { reason, .. } if reason == "前の理由"),
            "入が同じなのに作り直した"
        );
        let mut state = Slot::Unavailable {
            allow_software: false,
            ray_query: true,
            reason: "前の理由".into(),
        };
        slot.set_ray_query(false);
        let _ = slot.ensure(&mut state, false);
        assert!(
            !matches!(&state, Slot::Unavailable { reason, .. } if reason == "前の理由"),
            "切に変えたのに作り直さなかった"
        );
        // 途中の失敗で止めた ray query は、設定が変わると試し直す（同じ値の設定し直しでは止めたまま）
        slot.set_ray_query(true);
        slot.block_ray_query("途中で失敗".into());
        assert!(slot.ray_query() && !slot.effective_ray_query());
        slot.set_ray_query(true);
        assert!(slot.ray_query_block().is_some());
        slot.set_ray_query(false);
        slot.set_ray_query(true);
        assert!(slot.ray_query_block().is_none() && slot.effective_ray_query());
    }

    #[test]
    fn the_cpu_gets_what_is_left_of_the_time_limit() {
        let budget = |max_seconds| MeshBakeBudget {
            max_seconds,
            max_bytes: 123,
            max_degree_of_parallelism: 3,
        };
        let secs = Duration::from_secs_f64;
        // 制限なしはそのまま
        assert_eq!(remaining_budget(&budget(0.), secs(5.)).max_seconds, 0.);
        // GPU で使った分を引く（ほかの項目は変えない）
        let left = remaining_budget(&budget(10.), secs(3.5));
        assert!((left.max_seconds - 6.5).abs() < 1e-9);
        assert_eq!((left.max_bytes, left.max_degree_of_parallelism), (123, 3));
        // 使い切ったら 0（= 制限なし）にならず、CPU が最初の確認で時間切れにする小さい正の値
        for used in [10., 11., 1e6] {
            let left = remaining_budget(&budget(10.), secs(used)).max_seconds;
            assert!(left > 0. && left < 1e-6, "{used}: {left}");
        }
    }
}

mod bake {
    //! WGSL の `Params` と Rust の `Params` の並び（オフセットと大きさ）が一致することを、naga の構造体の配置から確かめる。
    use pigmentra_gpu::bake::{pack::Params, COMMON, TRACE_COMPUTE};
    use std::mem::{offset_of, size_of};

    macro_rules! offsets {
        ($($field:ident),* $(,)?) => {
            vec![$((stringify!($field), offset_of!(Params, $field))),*]
        };
    }

    #[test]
    fn wgsl_params_layout_matches_rust() {
        let source = format!("{COMMON}\n{TRACE_COMPUTE}");
        let module = naga::front::wgsl::parse_str(&source).expect("WGSL を読めない");
        let (_, params) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Params"))
            .expect("Params が無い");
        let naga::TypeInner::Struct { members, span } = &params.inner else {
            panic!("Params が構造体でない");
        };
        let rust = offsets![
            map_offsets,
            cvf,
            cvu,
            width,
            height,
            aa,
            band_first,
            band_texels,
            local_start,
            count,
            out_stride,
            flags,
            tiles_x,
            tile_off_off,
            tile_tri_off,
            bvh_table_off,
            low_bvh,
            high_bvh,
            ao_count,
            th_count,
            ao_dirs_off,
            th_dirs_off,
            lo_f_stride,
            lo_cage_off,
            lo_frame_off,
            pad0,
            pad1,
            ao_cos2,
            th_cos2,
            ray_offset,
            ao_max,
            th_max,
            frontal,
            rear,
            range,
            min_x,
            min_y,
            min_z,
            pad2,
            scale_x,
            scale_y,
            scale_z,
            pad3,
        ];
        assert_eq!(members.len(), rust.len(), "メンバーの数");
        for (m, (name, offset)) in members.iter().zip(&rust) {
            assert_eq!(m.name.as_deref(), Some(*name), "メンバーの並び");
            assert_eq!(m.offset as usize, *offset, "{name} のオフセット");
        }
        assert_eq!(*span as usize, size_of::<Params>(), "構造体の大きさ");
    }

    #[test]
    fn wgsl_validates_with_the_compute_trace() {
        let source = format!("{COMMON}\n{TRACE_COMPUTE}");
        let module = naga::front::wgsl::parse_str(&source).expect("WGSL を読めない");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("WGSL の検証に失敗");
    }

    #[test]
    fn wgsl_validates_with_the_ray_query_trace() {
        // ray query のシェーダーは、この環境のアダプターでは動かせない（llvmpipe に無い）ので、naga で読めて検証に通ることだけを確かめる。
        let source = pigmentra_gpu::bake::rayquery::source(COMMON);
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("WGSL を読めない: {}", e.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("WGSL の検証に失敗: {}", e.emit_to_string(&source)));
    }

    #[test]
    fn ray_query_shader_translates_to_spirv() {
        // Vulkan へ渡す SPIR-V に変換できること（変換の失敗は実機でパイプラインを作れない原因になる）。ray query の機能つきで。
        let source = pigmentra_gpu::bake::rayquery::source(COMMON);
        let module = naga::front::wgsl::parse_str(&source).expect("WGSL を読めない");
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        )
        .validate(&module)
        .expect("WGSL の検証に失敗");
        let options = naga::back::spv::Options {
            capabilities: Some(
                [
                    naga::back::spv::Capability::Shader,
                    naga::back::spv::Capability::RayQueryKHR,
                ]
                .into_iter()
                .collect(),
            ),
            ..Default::default()
        };
        for entry in ["bake", "selfcheck"] {
            let pipeline = naga::back::spv::PipelineOptions {
                shader_stage: naga::ShaderStage::Compute,
                entry_point: entry.into(),
            };
            let words = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline))
                .unwrap_or_else(|e| panic!("{entry} を SPIR-V にできない: {e}"));
            assert!(words.len() > 1000, "{entry}: SPIR-V が小さすぎる");
        }
    }

    #[test]
    fn a_dispatch_never_holds_more_workgroups_than_the_device_allows() {
        use pigmentra_gpu::bake::{dispatch_limit, max_chunk, GROUP, MAX_DISPATCH_TEXELS};
        // WebGPU が保証する上限（65535）: 65536 グループ（= 1 << 22 テクセル）には届かない
        assert_eq!(dispatch_limit(65535), 65535 * GROUP);
        assert!(MAX_DISPATCH_TEXELS.div_ceil(GROUP) <= 65535);
        // 上限が大きいデバイスでも、保証されている 65535 を超えない
        assert_eq!(dispatch_limit(u32::MAX), MAX_DISPATCH_TEXELS);
        // 小さい上限・0 でも 1 グループは焼ける
        assert_eq!(dispatch_limit(256), 256 * GROUP);
        assert_eq!(dispatch_limit(0), GROUP);
        for limit in [1u32, 256, 65535, 1 << 20] {
            let cap = dispatch_limit(limit);
            // 光線の要らないマップ（1 テクセル 1 回）が一番大きく育つ
            for rays in [1u64, 2, 64, 1 << 20, u64::MAX / 4] {
                let chunk = max_chunk(rays, cap);
                assert!(chunk >= GROUP, "{limit} {rays}");
                assert!(
                    chunk.div_ceil(GROUP) <= limit.max(1),
                    "{limit} {rays}: {chunk}"
                );
            }
        }
    }

    #[test]
    fn ray_query_is_on_unless_the_environment_turns_it_off() {
        use pigmentra_gpu::bake::flag_enabled;
        for on in [
            None,
            Some(""),
            Some(" "),
            Some("1"),
            Some("true"),
            Some("on"),
            Some("yes"),
            Some("ray"),
        ] {
            assert!(flag_enabled(on), "{on:?}");
        }
        for off in ["0", "false", "FALSE", "off", "Off", " no ", " 0 "] {
            assert!(!flag_enabled(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn the_reason_ray_query_is_not_used_is_kept_with_its_kind() {
        use pigmentra_gpu::bake::{ray_query_unavailable, RayQueryWhy};
        assert_eq!(ray_query_unavailable(true, true, None), None);
        let (why, note) = ray_query_unavailable(false, false, None).unwrap();
        assert_eq!(why, RayQueryWhy::NotSupported);
        assert!(note.contains("対応していない"), "{note}");
        let (why, note) = ray_query_unavailable(
            true,
            false,
            Some("Feature EXPERIMENTAL_RAY_QUERY is not supported"),
        )
        .unwrap();
        assert_eq!(why, RayQueryWhy::Device);
        assert!(
            note.contains("デバイスを作れなかった") && note.contains("EXPERIMENTAL_RAY_QUERY"),
            "{note}"
        );
        let (_, note) = ray_query_unavailable(true, false, None).unwrap();
        assert!(note.contains("理由は不明"));
    }

    #[test]
    fn a_ray_query_device_that_fails_after_it_was_made_falls_back_to_the_plain_device_with_the_reason(
    ) {
        use pigmentra_gpu::bake::{with_ray_query_fallback, GpuBakeError};
        type R = Result<(&'static str, Option<String>), GpuBakeError>;
        let plain = |e: Option<String>| async move { R::Ok(("plain", e)) };
        // 試さない（対応していない・切）: 理由なしで plain
        let none = pollster::block_on(with_ray_query_fallback(
            None::<std::future::Ready<Result<(&'static str, Option<String>), String>>>,
            plain,
        ))
        .unwrap();
        assert_eq!(none, ("plain", None));
        // 作れたあと、準備（compute のシェーダー・最初の確認）で失敗した: 理由を持って plain で作り直す（Err にして CPU へ落とさない）
        let failed = pollster::block_on(with_ray_query_fallback(
            Some(std::future::ready(
                Err::<(&'static str, Option<String>), _>(
                    "GPU 利用不可: ベイクのシェーダーを作れません: x".to_string(),
                ),
            )),
            plain,
        ))
        .unwrap();
        assert_eq!(failed.0, "plain");
        assert!(failed.1.unwrap().contains("ベイクのシェーダーを作れません"));
        // 成功したらそのまま（plain は呼ばない）
        let ok = pollster::block_on(with_ray_query_fallback(
            Some(std::future::ready(Ok(("rq", None)))),
            |_| async { R::Err(GpuBakeError::Failed("呼ばれない".into())) },
        ))
        .unwrap();
        assert_eq!(ok.0, "rq");
    }

    /// 自己照合の結果の並び（`CHECK_STRIDE` ワード）で、もっともらしい答えを n 本ぶん作る。
    fn selfcheck_answers(n: usize) -> Vec<u32> {
        use pigmentra_gpu::bake::rayquery::CHECK_STRIDE;
        let mut out = vec![0u32; n * CHECK_STRIDE];
        for i in 0..n {
            if i % 3 == 0 {
                continue; // 外れ
            }
            let w = &mut out[i * CHECK_STRIDE..(i + 1) * CHECK_STRIDE];
            w[0] = 1;
            w[1] = (0.5 + i as f32 * 1e-3).to_bits();
            w[2] = (i % 7) as u32;
            w[3] = (0.05 + (i % 17) as f32 / 40.0).to_bits();
            w[4] = (0.02 + (i % 13) as f32 / 50.0).to_bits();
        }
        out
    }

    #[test]
    fn the_self_check_compares_barycentrics_not_only_the_triangle_and_distance() {
        use pigmentra_gpu::bake::rayquery::{compare, Verdict, CHECK_RAYS, CHECK_STRIDE};
        let n = CHECK_RAYS as usize;
        let compute = selfcheck_answers(n);
        assert!(matches!(
            compare(&compute, &compute, 1.0, true),
            Verdict::Pass(_)
        ));
        // u と v が入れ替わる規約の食い違い: 当たったか・距離・三角形は全部合うので、重心座標を見なければ通ってしまう
        let mut swapped = compute.clone();
        for w in swapped.as_chunks_mut::<CHECK_STRIDE>().0.iter_mut() {
            w.swap(3, 4);
        }
        match compare(&compute, &swapped, 1.0, false) {
            Verdict::Fail(why) => assert!(why.contains("重心座標"), "{why}"),
            other => panic!("通らないはず: {other:?}"),
        }
        // 重心座標が少しだけ（許容幅の内で）揺れるのは通る
        let mut close = compute.clone();
        for w in close.as_chunks_mut::<CHECK_STRIDE>().0.iter_mut() {
            w[3] = (f32::from_bits(w[3]) + 1e-5).to_bits();
        }
        assert!(matches!(
            compare(&compute, &close, 1.0, false),
            Verdict::Pass(_)
        ));
        // 最初の当たりで止めるレイ（8 ビット目）は、どの当たりかが違ってよいので当たったかだけを見る
        let mut any_hit_differs = compute.clone();
        for (i, w) in any_hit_differs
            .as_chunks_mut::<CHECK_STRIDE>()
            .0
            .iter_mut()
            .enumerate()
        {
            if i & 8 != 0 && w[0] == 1 {
                w[1] = 9.0f32.to_bits();
                w[2] = 99;
                w[3] = 0.9f32.to_bits();
            }
        }
        assert!(matches!(
            compare(&compute, &any_hit_differs, 1.0, true),
            Verdict::Pass(_)
        ));
        // 距離の食い違いは通らない
        let mut far = compute.clone();
        for (i, w) in far.as_chunks_mut::<CHECK_STRIDE>().0.iter_mut().enumerate() {
            if i & 8 == 0 && w[0] == 1 {
                w[1] = (f32::from_bits(w[1]) + 0.1).to_bits();
            }
        }
        assert!(matches!(
            compare(&compute, &far, 1.0, false),
            Verdict::Fail(_)
        ));
    }

    #[test]
    fn back_face_rays_are_only_required_when_the_bake_culls_back_faces() {
        use pigmentra_gpu::bake::rayquery::{compare, Verdict, CHECK_RAYS, CHECK_STRIDE};
        let n = CHECK_RAYS as usize;
        let compute = selfcheck_answers(n);
        // 表裏の規約が逆なら、裏面を飛ばすレイ（3 ビット目）の当たりだけが食い違う（飛ばすはずの当たりが消える・残る）
        let mut reversed = compute.clone();
        for (i, w) in reversed
            .as_chunks_mut::<CHECK_STRIDE>()
            .0
            .iter_mut()
            .enumerate()
        {
            if i & 4 != 0 {
                w[0] ^= 1;
            }
        }
        // 裏面を飛ばさない焼きでは、ray query の道は裏面の旗を使わないので課さない
        match compare(&compute, &reversed, 1.0, false) {
            Verdict::Pass(note) => assert!(!note.contains("裏面を飛ばすレイ"), "{note}"),
            other => panic!("通るはず: {other:?}"),
        }
        // 裏面を飛ばす焼きでは、ほかのレイは合うので「規約が逆」と分かる（頂点の並びを入れ替えてやり直す手がかり）
        match compare(&compute, &reversed, 1.0, true) {
            Verdict::CullReversed(why) => assert!(why.contains("裏面を飛ばすレイ"), "{why}"),
            other => panic!("規約の逆と判る形で通らないはず: {other:?}"),
        }
        // 裏面を飛ばさないレイが合わないのは、規約ではなく道そのものの食い違い
        let mut broken = compute.clone();
        for (i, w) in broken
            .as_chunks_mut::<CHECK_STRIDE>()
            .0
            .iter_mut()
            .enumerate()
        {
            if i & 4 == 0 {
                w[0] ^= 1;
            }
        }
        assert!(matches!(
            compare(&compute, &broken, 1.0, true),
            Verdict::Fail(_)
        ));
        assert!(matches!(
            compare(&compute, &broken, 1.0, false),
            Verdict::Fail(_)
        ));
    }
}

mod dx12 {
    use pigmentra_gpu::dx12::*;
    use std::cell::Cell;
    #[allow(unused_imports)]
    use std::sync::OnceLock;

    fn probed(result: Result<(), String>) -> (wgpu::Dx12Compiler, bool) {
        let called = Cell::new(false);
        let compiler = decide(None, false, || {
            called.set(true);
            result
        });
        (compiler, called.get())
    }

    #[test]
    fn a_passing_probe_selects_the_static_dxc() {
        let (compiler, called) = probed(Ok(()));
        assert!(called);
        assert!(matches!(compiler, wgpu::Dx12Compiler::StaticDxc));
    }

    #[test]
    fn a_failing_probe_falls_back_to_fxc() {
        let (compiler, called) = probed(Err("理由".to_string()));
        assert!(called);
        assert!(matches!(compiler, wgpu::Dx12Compiler::Fxc));
    }

    #[test]
    fn the_environment_choice_wins_without_probing() {
        for env in [
            wgpu::Dx12Compiler::Fxc,
            wgpu::Dx12Compiler::StaticDxc,
            wgpu::Dx12Compiler::DynamicDxc {
                dxc_path: "dxcompiler.dll".to_string(),
            },
        ] {
            let expected = format!("{env:?}");
            let compiler = decide(Some(env), false, || panic!("環境変数があれば確かめない"));
            assert_eq!(format!("{compiler:?}"), expected);
        }
    }

    #[test]
    fn excluded_d3d12_keeps_the_default_without_probing() {
        let compiler = decide(None, true, || panic!("D3D12 が外れていれば確かめない"));
        assert_eq!(
            format!("{compiler:?}"),
            format!("{:?}", wgpu::Dx12Compiler::default())
        );
    }
}

mod plan {
    use pigmentra_core::TileCoord;
    use pigmentra_gpu::plan::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::{
            filter::Settings as FilterSettings, AdjustmentSettings, AdjustmentType, BalanceRange,
            BlendMode, Channel, ChannelKind, Document, EffectSettings, FilterEffect, Layer,
            LayerId, LayerKind, Rgba8,
        },
        pigmentra_gpu::LayerData,
        std::{collections::HashMap, fmt},
    };

    /// タイルの命令の番号を、命令の種類の並びにする（読みやすい確かめのため）。
    fn kinds(plan: &Plan, doc: &Document, coord: TileCoord) -> Vec<u32> {
        let mut out = Vec::new();
        plan.tile_program(
            &|slot| {
                let s = plan.slots[slot as usize];
                let layer = &doc.layers()[s.layer];
                let surface = if s.mask {
                    layer.mask().map(|m| m.surface())
                } else {
                    layer.surface(Channel::Color)
                };
                surface.is_some_and(|f| f.has_tile(coord))
            },
            &mut out,
        );
        out.iter().map(|&k| plan.entries[k as usize].kind).collect()
    }

    fn paint_tile(d: &mut Document, layer: LayerId, coord: TileCoord) {
        let ts = d.tile_size();
        d.set_pixel(
            layer,
            coord.x * ts + 1,
            coord.y * ts + 1,
            Rgba8::new(9, 8, 7, 255),
        )
        .unwrap();
    }

    fn doc() -> Document {
        Document::with_tile_size(64, 64, 32).unwrap()
    }

    /// 積み・調整の式・法線の式の組み合わせのどのシェーダーも、WGSL として読めて検証に通る（GPU の無い環境でも確かめられる）。
    /// 構造体の並びは Rust の `LayerData` と合う。
    #[test]
    fn every_shader_variant_validates_and_matches_the_rust_layout() {
        for stack in STACK_CLASSES {
            for adjust in [false, true] {
                for normal in [false, true] {
                    let variant = Variant {
                        stack,
                        adjust,
                        normal,
                    };
                    let source = shader_source(variant);
                    let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| {
                        panic!(
                            "{variant:?}: WGSL を読めない: {}",
                            e.emit_to_string(&source)
                        )
                    });
                    naga::valid::Validator::new(
                        naga::valid::ValidationFlags::all(),
                        naga::valid::Capabilities::empty(),
                    )
                    .validate(&module)
                    .unwrap_or_else(|e| {
                        panic!(
                            "{variant:?}: WGSL の検証に失敗: {}",
                            e.emit_to_string(&source)
                        )
                    });
                    // 命令の構造体は Rust の LayerData と同じ並び（8 語・32 バイト）
                    let layer = module
                        .types
                        .iter()
                        .find(|(_, t)| t.name.as_deref() == Some("Layer"))
                        .map(|(_, t)| t)
                        .expect("Layer がある");
                    let naga::TypeInner::Struct { members, span } = &layer.inner else {
                        panic!("Layer は構造体");
                    };
                    assert_eq!(*span as usize, std::mem::size_of::<LayerData>());
                    let names: Vec<_> =
                        members.iter().map(|m| m.name.as_deref().unwrap()).collect();
                    assert_eq!(
                        names,
                        [
                            "kind",
                            "opacity",
                            "mode",
                            "slot",
                            "mask",
                            "fill",
                            "mask_invert",
                            "mask_density"
                        ]
                    );
                    for (i, m) in members.iter().enumerate() {
                        assert_eq!(m.offset as usize, i * 4, "{:?}", m.name);
                    }
                }
            }
        }
    }

    #[test]
    fn layers_without_pixels_in_a_tile_are_left_out_of_its_program() {
        let mut d = doc();
        let a = d.add_layer("a").unwrap();
        let b = d.add_layer("b").unwrap();
        let c = d.add_layer("c").unwrap();
        paint_tile(&mut d, a, TileCoord::new(0, 0));
        paint_tile(&mut d, b, TileCoord::new(1, 0));
        paint_tile(&mut d, c, TileCoord::new(0, 0));
        paint_tile(&mut d, c, TileCoord::new(1, 0));
        let plan = Plan::build(&d, Channel::Color, false).unwrap();
        assert_eq!(plan.entries.len(), 3);
        assert_eq!(
            kinds(&plan, &d, TileCoord::new(0, 0)),
            [op::LAYER, op::LAYER]
        );
        assert_eq!(
            kinds(&plan, &d, TileCoord::new(1, 0)),
            [op::LAYER, op::LAYER]
        );
        assert_eq!(kinds(&plan, &d, TileCoord::new(1, 1)), Vec::<u32>::new());
        // 無いタイルのレイヤーだけを落とす: 順序は保つ
        let mut out = Vec::new();
        plan.tile_program(&|slot| plan.slots[slot as usize].layer != 1, &mut out);
        assert_eq!(out, [0, 2]);
    }

    #[test]
    fn a_missing_base_drops_the_whole_clipping_group_and_an_empty_isolated_group_is_dropped() {
        let mut d = doc();
        let base = d.add_layer("下地").unwrap();
        let clip = d.add_layer("クリップ").unwrap();
        d.set_layer_clipping(clip, true).unwrap();
        paint_tile(&mut d, clip, TileCoord::new(0, 0));
        paint_tile(&mut d, base, TileCoord::new(1, 0));
        paint_tile(&mut d, clip, TileCoord::new(1, 0));
        let inner = d.add_layer("中").unwrap();
        paint_tile(&mut d, inner, TileCoord::new(1, 0));
        let group = d.group_layers(&[inner], "組").unwrap();
        d.set_layer_blend_mode(group, BlendMode::Multiply).unwrap();
        let plan = Plan::build(&d, Channel::Color, false).unwrap();
        // (0,0): 下地が無いので組ごと落ち、中身の無い独立のグループも落ちる
        assert_eq!(kinds(&plan, &d, TileCoord::new(0, 0)), Vec::<u32>::new());
        // (1,0): 下地とクリッピングのレイヤーの組と、独立のグループ
        assert_eq!(
            kinds(&plan, &d, TileCoord::new(1, 0)),
            [
                op::LOAD,
                op::CLIP,
                op::BLEND,
                op::PUSH_ISO,
                op::LAYER,
                op::POP_BASE,
                op::BLEND
            ]
        );
    }

    /// 通過のグループにクリッピングされたレイヤーが 1 枚でもあれば、描かれないレイヤー（非表示・不透明度 0・チャンネルを切った）でも
    /// グループは分離する（`PUSH_ISO`）。クリッピングが無ければ、中身を平らにして下へ重ねる。
    #[test]
    fn a_pass_group_with_any_clipped_layer_is_isolated_even_when_that_layer_draws_nothing() {
        type Hide = fn(&mut Document, LayerId);
        let hides: [(&str, Option<Hide>); 4] = [
            ("クリッピング無し", None),
            (
                "非表示",
                Some(|d, c| d.set_layer_visible(c, false).unwrap()),
            ),
            (
                "不透明度 0",
                Some(|d, c| d.set_layer_opacity(c, 0.0, false).unwrap()),
            ),
            (
                "チャンネルを切った",
                Some(|d, c| d.set_channel_enabled(c, Channel::Color, false).unwrap()),
            ),
        ];
        for (name, hide) in hides {
            let mut d = doc();
            let base = d.add_layer("下地").unwrap();
            paint_tile(&mut d, base, TileCoord::new(0, 0));
            let inner = d.add_layer("中").unwrap();
            paint_tile(&mut d, inner, TileCoord::new(0, 0));
            let group = d.group_layers(&[inner], "通過").unwrap();
            d.set_layer_blend_mode(group, BlendMode::PassThrough)
                .unwrap();
            if let Some(hide) = hide {
                let clip = d.add_layer("クリッピング").unwrap();
                paint_tile(&mut d, clip, TileCoord::new(0, 0));
                hide(&mut d, clip);
                d.set_layer_clipping(clip, true).unwrap();
            }
            let plan = Plan::build(&d, Channel::Color, false).unwrap();
            let expected: Vec<u32> = if hide.is_some() {
                vec![op::LAYER, op::PUSH_ISO, op::LAYER, op::POP_BASE, op::BLEND]
            } else {
                vec![op::LAYER, op::LAYER]
            };
            assert_eq!(kinds(&plan, &d, TileCoord::new(0, 0)), expected, "{name}");
        }
    }

    #[test]
    fn adjustments_on_nothing_are_dropped_and_pass_groups_follow_their_backdrop() {
        let mut d = doc();
        let a = d.add_layer("a").unwrap();
        paint_tile(&mut d, a, TileCoord::new(0, 0));
        let adj = d
            .add_adjustment_layer("反転", AdjustmentSettings::invert(), None, None)
            .unwrap();
        let b = d.add_layer("b").unwrap();
        paint_tile(&mut d, b, TileCoord::new(1, 1));
        let inner_adj = d
            .add_adjustment_layer("中の反転", AdjustmentSettings::invert(), None, None)
            .unwrap();
        let pass = d.group_layers(&[inner_adj], "通過").unwrap();
        d.set_layer_blend_mode(pass, BlendMode::PassThrough)
            .unwrap();
        d.set_layer_opacity(pass, 0.5, false).unwrap();
        let _ = adj;
        let plan = Plan::build(&d, Channel::Color, false).unwrap();
        // (0,0): a の上の調整と、a を下に持つ通過のグループの中の調整
        assert_eq!(
            kinds(&plan, &d, TileCoord::new(0, 0)),
            [
                op::LAYER,
                op::ADJUST,
                op::PUSH_PASS,
                op::ADJUST,
                op::POP_PASS
            ]
        );
        // (1,1): b より下には何も無いので、a の上の調整は落ち、b の上の通過のグループの調整だけが残る
        assert_eq!(
            kinds(&plan, &d, TileCoord::new(1, 1)),
            [op::LAYER, op::PUSH_PASS, op::ADJUST, op::POP_PASS]
        );
        // (1,0): 何も描いていないので全部落ちる（透明な画素への調整は何も変えない）
        assert_eq!(kinds(&plan, &d, TileCoord::new(1, 0)), Vec::<u32>::new());
    }
}

mod resident {
    use pigmentra_gpu::resident::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::{Channel, Document, LayerId, Rect, TileCoord},
        pigmentra_gpu::{
            error,
            plan::{self, Plan},
            source::Fetcher,
            tile_programs, GpuError, GpuPainter, LayerData, Options,
        },
        std::{
            collections::{BTreeSet, HashMap, HashSet},
            sync::{
                atomic::{AtomicU64, Ordering},
                mpsc, Arc,
            },
            time::Duration,
        },
    };

    /// 予算がどこにあっても、`layout` が返す入れ物は「固定の量＋1 束の全入力の常駐（GPU と CPU のコピー）」を予算の中に収める
    /// （束の途中で今の束のタイルを追い出さない前提）。面・命令・調整の表・タイルの大きさ・束のタイル数を振って、予算を細かく走査する。
    #[test]
    fn layout_always_holds_one_whole_batch_inside_the_budget() {
        let limits = wgpu::Limits::default();
        let mut some = 0usize;
        for ts in [16u32, 32] {
            let doc = Document::with_tile_size(53, 37, ts).unwrap();
            for slots in [0usize, 1, 2, 5, 9] {
                for entries in [0usize, 1, 3, 12, 40] {
                    for table_words in [0usize, 7, 300] {
                        for batch_tiles in [1u32, 3, 16] {
                            for budget in (0u64..60_000).step_by(3) {
                                let options = ResidentOptions {
                                    resident_budget_bytes: budget,
                                    batch_tiles,
                                    ..Default::default()
                                };
                                let Some(l) =
                                    layout(&options, &limits, &doc, slots, entries, table_words)
                                        .unwrap()
                                else {
                                    continue;
                                };
                                some += 1;
                                assert!(l.capacity >= 1);
                                assert!(l.capacity <= batch_tiles as usize);
                                let whole_batch = l.per_batch * l.capacity as u64 * 2;
                                assert!(
                                    l.fixed + whole_batch <= budget,
                                    "ts {ts} 面 {slots} 命令 {entries} 表 {table_words} 束 {batch_tiles} 予算 {budget}: \
                                     固定 {} + 1 束 {whole_batch} が予算を超える",
                                    l.fixed
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(some > 1000, "入れ物が作れる予算を走査できている: {some}");
    }

    /// 束の入れ物が作れる一番小さい予算の 1 バイト下では作れない（余りを捨てて小さくしすぎない）。
    #[test]
    fn layout_is_tight_at_the_smallest_budget() {
        let limits = wgpu::Limits::default();
        let doc = Document::with_tile_size(53, 37, 16).unwrap();
        for (slots, entries) in [(1usize, 1usize), (3, 12), (9, 40)] {
            let at = |budget: u64| {
                let options = ResidentOptions {
                    resident_budget_bytes: budget,
                    batch_tiles: 1,
                    ..Default::default()
                };
                layout(&options, &limits, &doc, slots, entries, 0).unwrap()
            };
            let first = (0u64..200_000)
                .find(|&b| at(b).is_some())
                .expect("作れる予算がある");
            let l = at(first).unwrap();
            assert_eq!(l.capacity, 1);
            assert_eq!(
                l.fixed + l.per_batch * 2,
                first,
                "面 {slots} 命令 {entries}: 作れる最小の予算は、固定の量と 1 束の常駐にちょうど一致する"
            );
            assert!(at(first - 1).is_none());
        }
    }
}
