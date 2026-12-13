//! 公開の API だけで試す（もとはソースの中の試験）。

mod adjust {
    use pigmentra_core::adjust::*;
    use pigmentra_core::generator::Ramp;
    #[allow(unused_imports)]
    use {
        pigmentra_core::blend::mix_rgb,
        pigmentra_core::error::CoreError,
        pigmentra_core::math::{require_finite, to_byte, UNIT},
        pigmentra_core::ranges,
        pigmentra_core::types::{BlendMode, ChannelKind, Rgba8},
        pigmentra_core::Reason,
        std::sync::Arc,
    };

    #[test]
    fn formulas_produce_the_documented_values() {
        // C# AdjustmentTests.FormulasProduceTheDocumentedValues
        assert_eq!(
            AdjustmentSettings::invert().apply(Rgba8::new(10, 20, 30, 128)),
            Rgba8::new(245, 235, 225, 128)
        );
        let levels = AdjustmentSettings::levels(0.2, 0.8, 2.0, 0.0, 1.0).unwrap();
        assert_eq!(
            levels.apply(Rgba8::new(127, 0, 255, 77)),
            Rgba8::new(180, 0, 255, 77)
        );
        assert_eq!(
            AdjustmentSettings::levels(0.0, 1.0, 1.0, 0.2, 0.6)
                .unwrap()
                .apply(Rgba8::new(255, 0, 128, 255)),
            Rgba8::new(153, 51, 102, 255)
        );
        let hs = |h, s, l| AdjustmentSettings::hue_saturation(h, s, l).unwrap();
        assert_eq!(
            hs(120.0, 0.0, 0.0).apply(Rgba8::new(255, 0, 0, 9)),
            Rgba8::new(0, 255, 0, 9)
        );
        assert_eq!(
            hs(0.0, -1.0, 0.0).apply(Rgba8::new(255, 0, 0, 255)),
            Rgba8::new(128, 128, 128, 255)
        );
        assert_eq!(
            hs(0.0, 0.0, 1.0).apply(Rgba8::new(40, 90, 200, 255)),
            Rgba8::new(255, 255, 255, 255)
        );
        assert_eq!(
            hs(0.0, 0.0, -1.0).apply(Rgba8::new(40, 90, 200, 255)),
            Rgba8::new(0, 0, 0, 255)
        );
        assert!(AdjustmentSettings::levels(0.5, 0.5, 1.0, 0.0, 1.0).is_err());
        assert!(AdjustmentSettings::hue_saturation(181.0, 0.0, 0.0).is_err());
        assert!(AdjustmentSettings::levels(0.0, 1.0, f64::NAN, 0.0, 1.0).is_err());
    }

    #[test]
    fn the_levels_table_is_the_formula() {
        let s = AdjustmentSettings::levels(0.1, 0.9, 1.7, 0.05, 0.95).unwrap();
        let k = s.kernel(ChannelKind::Color);
        for v in 0..=255u8 {
            let c = Rgba8::new(v, 255 - v, v / 2, 200);
            for mode in [BlendMode::Normal, BlendMode::Screen, BlendMode::Hue] {
                assert_eq!(k.composite(c, 0.7, mode), s.composite(c, 0.7, mode));
            }
        }
    }

    fn every_new_kind() -> Vec<AdjustmentSettings> {
        vec![
            AdjustmentSettings::gradient_map(GradientMap::new(Ramp::default(), true)),
            AdjustmentSettings::tone_curve(
                ToneCurves::identity().with_curve(
                    ToneChannel::Composite,
                    pigmentra_core::curve::Curve::new(vec![
                        pigmentra_core::curve::CurvePoint { x: 0., y: 0.2 },
                        pigmentra_core::curve::CurvePoint { x: 1., y: 0.8 },
                    ])
                    .unwrap(),
                ),
            ),
            AdjustmentSettings::color_balance(
                ColorBalance::new([10.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, -30.0], true)
                    .unwrap(),
            ),
            AdjustmentSettings::brightness_contrast(BrightnessContrast::new(40.0, 20.0).unwrap()),
            AdjustmentSettings::threshold(Threshold::new(100).unwrap()),
            AdjustmentSettings::posterize(Posterize::new(5).unwrap()),
        ]
    }

    #[test]
    fn the_new_kinds_take_numbers_from_64_and_the_old_ones_keep_theirs() {
        let kinds: Vec<AdjustmentType> = every_new_kind().iter().map(|s| s.kind()).collect();
        assert_eq!(
            kinds.iter().map(|k| *k as u8).collect::<Vec<_>>(),
            vec![64, 65, 66, 67, 68, 69]
        );
        for (i, k) in [
            (0, AdjustmentType::Invert),
            (1, AdjustmentType::Levels),
            (2, AdjustmentType::HueSaturation),
        ] {
            assert_eq!(AdjustmentType::from_index(i), Some(k));
            assert_eq!(k as u8, i as u8);
            assert!(!k.is_rust_only());
        }
        for k in kinds {
            assert_eq!(AdjustmentType::from_index(k as i64), Some(k));
            assert!(k.is_rust_only());
        }
        for unknown in [3, 63, 70, 255, -1] {
            assert_eq!(AdjustmentType::from_index(unknown), None, "{unknown}");
        }
        // 8 つの値からは、新しい種類は組み立てられない
        assert!(AdjustmentSettings::from_parts(
            AdjustmentType::Threshold,
            0.0,
            1.0,
            1.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0
        )
        .is_err());
    }

    #[test]
    fn the_new_kinds_validate_and_keep_what_they_were_made_with() {
        for s in every_new_kind() {
            s.validate().unwrap();
            assert_eq!(s, s.clone());
        }
        let all = every_new_kind();
        assert!(all[0].gradient_map_value().unwrap().reverse());
        assert!(all[1].tone_curve_value().is_some() && all[0].tone_curve_value().is_none());
        assert_eq!(
            all[2]
                .color_balance_value()
                .unwrap()
                .values(BalanceRange::Midtones),
            [0.0, 20.0, 0.0]
        );
        assert_eq!(all[3].brightness_contrast_value().unwrap().contrast(), 20.0);
        assert_eq!(all[4].threshold_value().unwrap().level(), 100);
        assert_eq!(all[5].posterize_value().unwrap().levels(), 5);
        // 種類が違えば等しくない（同じ値でも）
        assert_ne!(all[4], all[5]);
        assert_ne!(
            all[4],
            AdjustmentSettings::threshold(Threshold::new(101).unwrap())
        );
    }

    #[test]
    fn the_new_kinds_never_touch_normal_and_colour_only_ones_skip_scalars() {
        let all = every_new_kind();
        let applies = |s: &AdjustmentSettings| {
            (
                s.applies_to(ChannelKind::Color),
                s.applies_to(ChannelKind::Scalar),
                s.applies_to(ChannelKind::Normal),
            )
        };
        assert_eq!(
            applies(&all[0]),
            (true, false, false),
            "グラデーションマップ"
        );
        assert_eq!(applies(&all[1]), (true, true, false), "トーンカーブ");
        assert_eq!(applies(&all[2]), (true, false, false), "カラーバランス");
        assert_eq!(
            applies(&all[3]),
            (true, true, false),
            "明るさ・コントラスト"
        );
        assert_eq!(applies(&all[4]), (true, true, false), "2 値化");
        assert_eq!(applies(&all[5]), (true, true, false), "ポスタリゼーション");
        // 今の 3 種は今のまま（反転・レベル補正は全部、色相/彩度は色だけ）
        assert_eq!(applies(&AdjustmentSettings::invert()), (true, true, true));
        assert_eq!(
            applies(&AdjustmentSettings::levels(0.0, 1.0, 1.0, 0.0, 1.0).unwrap()),
            (true, true, true)
        );
        assert_eq!(
            applies(&AdjustmentSettings::hue_saturation(0.0, 0.0, 0.0).unwrap()),
            (true, false, false)
        );
    }

    #[test]
    fn the_kernel_gives_the_same_pixels_as_the_settings_for_every_kind_and_channel() {
        let mut all = every_new_kind();
        all.push(AdjustmentSettings::invert());
        for s in &all {
            for kind in [ChannelKind::Color, ChannelKind::Scalar] {
                if !s.applies_to(kind) {
                    continue;
                }
                let k = s.kernel(kind);
                for v in (0..=255u8).step_by(5) {
                    let c = Rgba8::new(v, 255 - v, v / 3, 180);
                    for mode in [BlendMode::Normal, BlendMode::Multiply] {
                        assert_eq!(
                            k.composite(c, 0.6, mode),
                            s.composite_in(kind, c, 0.6, mode),
                            "{:?} {kind:?} {v}",
                            s.kind()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_tone_curve_uses_only_the_composite_curve_on_scalars() {
        let invert = pigmentra_core::curve::Curve::new(vec![
            pigmentra_core::curve::CurvePoint { x: 0., y: 1. },
            pigmentra_core::curve::CurvePoint { x: 1., y: 0. },
        ])
        .unwrap();
        let s = AdjustmentSettings::tone_curve(
            ToneCurves::identity().with_curve(ToneChannel::Red, invert),
        );
        let grey = Rgba8::new(40, 40, 40, 255);
        assert_eq!(s.apply_in(ChannelKind::Scalar, grey), grey);
        assert_eq!(
            s.apply_in(ChannelKind::Color, grey),
            Rgba8::new(215, 40, 40, 255)
        );
        assert_eq!(s.apply(grey), s.apply_in(ChannelKind::Color, grey));
    }

    #[test]
    fn history_size_grows_with_what_a_kind_carries() {
        let base = AdjustmentSettings::invert().byte_size();
        assert_eq!(
            base, 64,
            "旧 3 種は固定の欄だけ。前の値と後の値の和は旧来の 128（文書のテストで固定）"
        );
        for s in every_new_kind() {
            assert!(s.byte_size() >= 96, "{:?}", s.kind());
        }
        let gm = AdjustmentSettings::gradient_map(GradientMap::new(Ramp::default(), false));
        assert!(gm.byte_size() > base);
    }

    #[test]
    fn only_colour_channels_take_hue_saturation() {
        let hs = AdjustmentSettings::hue_saturation(30.0, 0.0, 0.0).unwrap();
        assert!(hs.applies_to(ChannelKind::Color));
        assert!(!hs.applies_to(ChannelKind::Scalar));
        assert!(!hs.applies_to(ChannelKind::Normal));
        assert!(AdjustmentSettings::invert().applies_to(ChannelKind::Scalar));
    }
}

mod adjust_ops {
    use pigmentra_core::adjust::ops::*;
    use pigmentra_core::generator::{ColorStop, OpacityStop};
    #[allow(unused_imports)]
    use {
        pigmentra_core::curve::Curve,
        pigmentra_core::error::CoreError,
        pigmentra_core::generator::Ramp,
        pigmentra_core::math::{clamp01, require_finite, to_byte, UNIT},
        pigmentra_core::ranges,
        pigmentra_core::types::Rgba8,
        pigmentra_core::Reason,
        std::sync::Arc,
    };

    fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba8 {
        Rgba8::new(r, g, b, a)
    }

    fn two_stop(first: Rgba8, last: Rgba8, alpha_end: f64) -> Ramp {
        Ramp::new(
            vec![
                ColorStop {
                    position: 0.,
                    color: first,
                    midpoint: 0.5,
                },
                ColorStop {
                    position: 1.,
                    color: last,
                    midpoint: 0.5,
                },
            ],
            vec![
                OpacityStop {
                    position: 0.,
                    opacity: 1.,
                    midpoint: 0.5,
                },
                OpacityStop {
                    position: 1.,
                    opacity: alpha_end,
                    midpoint: 0.5,
                },
            ],
            None,
        )
        .unwrap()
    }

    #[test]
    fn luminance_uses_rec709_and_keeps_greys() {
        assert_eq!(luminance(rgba(0, 0, 0, 255)), 0);
        assert_eq!(luminance(rgba(255, 255, 255, 255)), 255);
        // 純色: 0.2126・0.7152・0.0722（× 255 を四捨五入）
        assert_eq!(luminance(rgba(255, 0, 0, 255)), 54);
        assert_eq!(luminance(rgba(0, 255, 0, 255)), 182);
        assert_eq!(luminance(rgba(0, 0, 255, 255)), 18);
        for v in 0..=255u8 {
            assert_eq!(luminance(rgba(v, v, v, 7)), v, "灰色は値のまま");
        }
    }

    #[test]
    fn gradient_map_maps_luminance_through_the_ramp_and_reverses() {
        let black_white = GradientMap::new(Ramp::default(), false);
        for v in 0..=255u8 {
            assert_eq!(black_white.apply(rgba(v, v, v, 200)), rgba(v, v, v, 200));
        }
        let reversed = GradientMap::new(Ramp::default(), true);
        for v in 0..=255u8 {
            assert_eq!(
                reversed.apply(rgba(v, v, v, 9)),
                rgba(255 - v, 255 - v, 255 - v, 9)
            );
        }
        // 赤→青: 輝度 0 は赤、255 は青、アルファは変えない
        let rb = GradientMap::new(
            two_stop(rgba(255, 0, 0, 255), rgba(0, 0, 255, 255), 1.0),
            false,
        );
        assert_eq!(rb.apply(rgba(0, 0, 0, 77)), rgba(255, 0, 0, 77));
        assert_eq!(rb.apply(rgba(255, 255, 255, 77)), rgba(0, 0, 255, 77));
        // 中間の輝度 128 は赤と青の間（t = 128/255）
        let mid = rb.apply(rgba(128, 128, 128, 255));
        assert_eq!((mid.r, mid.g, mid.b), (127, 0, 128));
    }

    #[test]
    fn gradient_map_opacity_blends_back_towards_the_original() {
        // 黒→白で、終わりの不透明度が 0: 白い画素は元の色のまま、黒い画素はランプの色（黒）
        let fade = GradientMap::new(
            two_stop(rgba(255, 0, 0, 255), rgba(0, 255, 0, 255), 0.0),
            false,
        );
        let original = rgba(250, 250, 250, 255);
        let out = fade.apply(original);
        // 輝度 250 → 不透明度 = 1 − 250/255 ≈ 5/255。ランプの色はほぼ緑。元の色が大半
        assert!(out.r > 240 && out.g > 240 && out.b > 240, "{out:?}");
        let dark = fade.apply(rgba(0, 0, 0, 255));
        assert_eq!(dark, rgba(255, 0, 0, 255));
        // 不透明度 0 の端: 元の色がそのまま
        assert_eq!(
            fade.apply(rgba(255, 255, 255, 255)),
            rgba(255, 255, 255, 255)
        );
    }

    #[test]
    fn gradient_map_equality_ignores_the_table_but_not_the_ramp_or_direction() {
        let a = GradientMap::new(Ramp::default(), false);
        assert_eq!(a, GradientMap::new(Ramp::default(), false));
        assert_ne!(a, GradientMap::new(Ramp::default(), true));
        assert_ne!(
            a,
            GradientMap::new(two_stop(rgba(1, 2, 3, 255), rgba(9, 9, 9, 255), 1.0), false)
        );
    }

    #[test]
    fn tone_curves_apply_channels_first_then_the_composite() {
        let identity = ToneCurves::identity();
        assert!(identity.is_identity());
        for v in [0u8, 1, 37, 128, 254, 255] {
            assert_eq!(
                identity.apply(rgba(v, 255 - v, v / 2, 3)),
                rgba(v, 255 - v, v / 2, 3)
            );
        }
        let invert = Curve::new(vec![
            pigmentra_core::curve::CurvePoint { x: 0., y: 1. },
            pigmentra_core::curve::CurvePoint { x: 1., y: 0. },
        ])
        .unwrap();
        // RGB 全体の曲線だけ反転: 3 チャンネルとも反転
        let comp = ToneCurves::identity().with_curve(ToneChannel::Composite, invert.clone());
        assert_eq!(comp.apply(rgba(10, 20, 30, 5)), rgba(245, 235, 225, 5));
        assert_eq!(
            comp.apply_scalar(rgba(10, 10, 10, 5)),
            rgba(245, 245, 245, 5)
        );
        // R の曲線だけ反転: R だけ反転。スカラーでは R・G・B の曲線は効かない
        let red = ToneCurves::identity().with_curve(ToneChannel::Red, invert.clone());
        assert_eq!(red.apply(rgba(10, 20, 30, 255)), rgba(245, 20, 30, 255));
        assert_eq!(
            red.apply_scalar(rgba(10, 10, 10, 255)),
            rgba(10, 10, 10, 255)
        );
        // チャンネルが先、全体が後: R を反転してから全体も反転すると R は元に戻る
        let both = red.with_curve(ToneChannel::Composite, invert);
        assert_eq!(both.apply(rgba(10, 20, 30, 255)), rgba(10, 235, 225, 255));
        assert!(!both.is_identity());
        assert_eq!(both.curve(ToneChannel::Red).points().len(), 2);
    }

    #[test]
    fn tone_curves_follow_the_curve_value_at_every_byte() {
        let c = Curve::new(vec![
            pigmentra_core::curve::CurvePoint { x: 0., y: 0.1 },
            pigmentra_core::curve::CurvePoint { x: 0.4, y: 0.6 },
            pigmentra_core::curve::CurvePoint { x: 1., y: 0.9 },
        ])
        .unwrap();
        let t = ToneCurves::identity().with_curve(ToneChannel::Composite, c.clone());
        for v in 0..=255u8 {
            let want = to_byte(c.value(f64::from(v) / 255.0).unwrap());
            assert_eq!(t.apply(rgba(v, v, v, 255)), rgba(want, want, want, 255));
        }
    }

    #[test]
    fn color_balance_is_neutral_at_zero_and_moves_the_chosen_range() {
        let neutral = ColorBalance::neutral();
        assert!(neutral.is_neutral() && neutral.preserve_luminosity());
        for v in [0u8, 50, 128, 255] {
            assert_eq!(
                neutral.apply(rgba(v, 255 - v, v / 3, 9)),
                rgba(v, 255 - v, v / 3, 9)
            );
        }
        // シャドウのレッド +100（輝度を保たない）: 黒は R が 0.3 上がる（= 77）。白には効かない（重み 0）
        let s = ColorBalance::new([100.0, 0.0, 0.0], [0.0; 3], [0.0; 3], false).unwrap();
        assert_eq!(s.apply(rgba(0, 0, 0, 255)), rgba(77, 0, 0, 255));
        assert_eq!(s.apply(rgba(255, 255, 255, 255)), rgba(255, 255, 255, 255));
        // ハイライトのブルー +100: 白は B が上限で変わらず、黒には効かない。中間の灰色（重み 0.25）は B が 0.075 上がる
        let h = ColorBalance::new([0.0; 3], [0.0; 3], [0.0, 0.0, 100.0], false).unwrap();
        assert_eq!(h.apply(rgba(0, 0, 0, 255)), rgba(0, 0, 0, 255));
        let gray = h.apply(rgba(128, 128, 128, 255));
        assert_eq!((gray.r, gray.g), (128, 128));
        assert!(gray.b > 128 && gray.b <= 128 + 20, "{gray:?}");
        // 中間のマゼンタ(−)/グリーン(+) −100: 中間の灰色は G が下がる
        let m = ColorBalance::new([0.0; 3], [0.0, -100.0, 0.0], [0.0; 3], false).unwrap();
        let g = m.apply(rgba(128, 128, 128, 255));
        assert_eq!((g.r, g.b), (128, 128));
        assert!(g.g < 128 - 50, "{g:?}");
    }

    #[test]
    fn color_balance_preserve_luminosity_restores_it_before_clamping() {
        let moved = ColorBalance::new([0.0; 3], [60.0, 0.0, -60.0], [0.0; 3], false).unwrap();
        let kept = moved.with_preserve_luminosity(true);
        let c = rgba(120, 130, 140, 255);
        let y = i32::from(luminance(c));
        let lum_moved = i32::from(luminance(moved.apply(c)));
        let lum_kept = i32::from(luminance(kept.apply(c)));
        assert!(
            (lum_kept - y).abs() <= 1,
            "保つと輝度は元のまま: {y} {lum_kept}"
        );
        assert!((lum_moved - y).abs() > 3, "保たないと動く: {y} {lum_moved}");
        // 色は動いている（灰色にはならない）
        let out = kept.apply(c);
        assert!(out.r > out.b + 10, "{out:?}");
    }

    #[test]
    fn color_balance_refuses_out_of_range_and_non_finite() {
        assert!(ColorBalance::new([100.5, 0.0, 0.0], [0.0; 3], [0.0; 3], true).is_err());
        assert!(ColorBalance::new([0.0; 3], [0.0, -101.0, 0.0], [0.0; 3], true).is_err());
        assert!(ColorBalance::new([0.0; 3], [0.0; 3], [0.0, 0.0, f64::NAN], true).is_err());
        assert!(ColorBalance::new([100.0; 3], [-100.0; 3], [100.0; 3], false).is_ok());
        let ok = ColorBalance::neutral();
        assert!(ok
            .with_range(BalanceRange::Midtones, [0.0, 200.0, 0.0])
            .is_err());
        let set = ok
            .with_range(BalanceRange::Highlights, [1.0, 2.0, 3.0])
            .unwrap();
        assert_eq!(set.values(BalanceRange::Highlights), [1.0, 2.0, 3.0]);
        assert_eq!(set.values(BalanceRange::Shadows), [0.0; 3]);
    }

    #[test]
    fn brightness_contrast_is_identity_at_zero_and_fixes_black_and_white() {
        let zero = BrightnessContrast::new(0.0, 0.0).unwrap();
        for v in 0..=255u8 {
            assert_eq!(zero.apply(rgba(v, v, v, 4)), rgba(v, v, v, 4));
        }
        // 明るさだけ: 黒と白は動かず、中間は明るさの向きに動く
        let up = BrightnessContrast::new(100.0, 0.0).unwrap();
        let down = BrightnessContrast::new(-100.0, 0.0).unwrap();
        assert_eq!(up.apply(rgba(0, 0, 0, 255)), rgba(0, 0, 0, 255));
        assert_eq!(up.apply(rgba(255, 255, 255, 255)), rgba(255, 255, 255, 255));
        assert!(up.apply(rgba(128, 128, 128, 255)).r > 128);
        assert!(down.apply(rgba(128, 128, 128, 255)).r < 128);
        // 広がるほどコントラストが強い: 暗い値はより暗く、明るい値はより明るく。コントラスト 0 の中心（127.5 付近）は動かない
        let hard = BrightnessContrast::new(0.0, 50.0).unwrap();
        assert!(hard.apply(rgba(64, 64, 64, 255)).r < 64);
        assert!(hard.apply(rgba(192, 192, 192, 255)).r > 192);
        assert!((i32::from(hard.apply(rgba(128, 128, 128, 255)).r) - 128).abs() <= 1);
        // 最大のコントラスト（傾き 4）は、0.375 未満を 0 に、0.625 超を 1 に潰す
        let max = BrightnessContrast::new(0.0, 100.0).unwrap();
        assert_eq!(max.apply(rgba(90, 90, 90, 255)).r, 0);
        assert_eq!(max.apply(rgba(170, 170, 170, 255)).r, 255);
        // 弱める（傾き 0.5）と黒は 0.25 に持ち上がる
        let soft = BrightnessContrast::new(0.0, -50.0).unwrap();
        assert_eq!(soft.apply(rgba(0, 0, 0, 255)).r, 64);
        assert_eq!(soft.apply(rgba(255, 255, 255, 255)).r, 191);
    }

    #[test]
    fn brightness_contrast_is_monotone_and_refuses_the_wrong_range() {
        for (b, c) in [
            (150.0, 100.0),
            (-150.0, -50.0),
            (150.0, -50.0),
            (-150.0, 100.0),
            (33.0, 17.0),
        ] {
            let op = BrightnessContrast::new(b, c).unwrap();
            let mut prev = 0u8;
            for v in 0..=255u8 {
                let out = op.apply(rgba(v, v, v, 255)).r;
                assert!(out >= prev, "{b} {c} {v}");
                prev = out;
            }
        }
        assert!(BrightnessContrast::new(150.1, 0.0).is_err());
        assert!(BrightnessContrast::new(-150.1, 0.0).is_err());
        assert!(BrightnessContrast::new(0.0, 100.1).is_err());
        assert!(BrightnessContrast::new(0.0, -50.1).is_err());
        assert!(BrightnessContrast::new(f64::NAN, 0.0).is_err());
        assert!(BrightnessContrast::new(0.0, f64::INFINITY).is_err());
    }

    #[test]
    fn threshold_splits_on_luminance_and_keeps_alpha() {
        let t = Threshold::new(128).unwrap();
        assert_eq!(t.apply(rgba(127, 127, 127, 40)), rgba(0, 0, 0, 40));
        assert_eq!(t.apply(rgba(128, 128, 128, 40)), rgba(255, 255, 255, 40));
        // 純色は輝度で決まる: 緑（182）は白、赤（54）・青（18）は黒
        assert_eq!(t.apply(rgba(0, 255, 0, 255)), rgba(255, 255, 255, 255));
        assert_eq!(t.apply(rgba(255, 0, 0, 255)), rgba(0, 0, 0, 255));
        assert_eq!(t.apply(rgba(0, 0, 255, 255)), rgba(0, 0, 0, 255));
        // 端: 1 は黒だけが黒、255 は白だけが白
        let low = Threshold::new(1).unwrap();
        assert_eq!(low.apply(rgba(0, 0, 0, 255)).r, 0);
        assert_eq!(low.apply(rgba(1, 1, 1, 255)).r, 255);
        let high = Threshold::new(255).unwrap();
        assert_eq!(high.apply(rgba(254, 254, 254, 255)).r, 0);
        assert_eq!(high.apply(rgba(255, 255, 255, 255)).r, 255);
        assert!(Threshold::new(0).is_err());
        assert!(Threshold::new(256).is_err());
    }

    #[test]
    fn posterize_levels_are_even_and_cover_the_ends() {
        let two = Posterize::new(2).unwrap();
        assert_eq!(two.apply(rgba(127, 128, 0, 9)), rgba(0, 255, 0, 9));
        let four = Posterize::new(4).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for v in 0..=255u8 {
            seen.insert(four.apply(rgba(v, v, v, 255)).r);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![0, 85, 170, 255]);
        // 255 段は全ての値をそのまま通す
        let all = Posterize::new(255).unwrap();
        for v in 0..=255u8 {
            let out = all.apply(rgba(v, v, v, 255)).r;
            assert!((i32::from(out) - i32::from(v)).abs() <= 1, "{v} {out}");
        }
        // 単調
        for n in [2u32, 3, 5, 16, 255] {
            let p = Posterize::new(n).unwrap();
            let mut prev = 0;
            for v in 0..=255u8 {
                let out = p.apply(rgba(v, 0, 0, 255)).r;
                assert!(out >= prev, "{n} {v}");
                prev = out;
            }
            assert_eq!(p.apply(rgba(255, 0, 0, 255)).r, 255);
            assert_eq!(p.apply(rgba(0, 0, 0, 255)).r, 0);
        }
        assert!(Posterize::new(1).is_err());
        assert!(Posterize::new(256).is_err());
    }
}

mod adjust_rows {
    //! 調整レイヤーの行の核が、画素ごとの式（`AdjustKernel::composite`・`AdjustmentSettings::composite_in`）と同じバイトを出すことの試験。
    #![allow(clippy::needless_range_loop)]

    use crate::math_simd::Rng;
    use pigmentra_core::adjust::rows::*;
    use pigmentra_core::adjust::{
        AdjustmentSettings, BrightnessContrast, GradientMap, Posterize, Threshold, ToneChannel,
        ToneCurves,
    };
    use pigmentra_core::curve::{Curve, CurvePoint};
    use pigmentra_core::generator::Ramp;
    use pigmentra_core::math::simd::forced;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neonx4;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2x8, Sse41x4};
    use pigmentra_core::math::UNIT;
    #[allow(unused_imports)]
    use {
        pigmentra_core::adjust::{AdjustKernel, AdjustmentType, ColorBalance, More},
        pigmentra_core::blend::{mix_row_at, RowAmount},
        pigmentra_core::math::simd::{self, clamp01_32, to_byte32, Lanes32, Level, Scalar1},
        pigmentra_core::types::{BlendMode, ChannelKind, Rgba8},
    };

    fn every_kind() -> Vec<(&'static str, AdjustmentSettings)> {
        let curve = Curve::new(vec![
            CurvePoint { x: 0.0, y: 0.1 },
            CurvePoint { x: 0.4, y: 0.6 },
            CurvePoint { x: 1.0, y: 0.9 },
        ])
        .unwrap();
        vec![
            ("invert", AdjustmentSettings::invert()),
            (
                "levels",
                AdjustmentSettings::levels(0.1, 0.9, 1.4, 0.05, 0.95).unwrap(),
            ),
            (
                "levels-identity",
                AdjustmentSettings::levels(0.0, 1.0, 1.0, 0.0, 1.0).unwrap(),
            ),
            (
                "hue-saturation",
                AdjustmentSettings::hue_saturation(40.0, 0.3, 0.1).unwrap(),
            ),
            (
                "hue-saturation-negative",
                AdjustmentSettings::hue_saturation(-120.0, -0.6, -0.4).unwrap(),
            ),
            (
                "hue-saturation-extreme",
                AdjustmentSettings::hue_saturation(180.0, 1.0, 1.0).unwrap(),
            ),
            (
                "hue-saturation-zero",
                AdjustmentSettings::hue_saturation(0.0, 0.0, 0.0).unwrap(),
            ),
            (
                "gradient-map",
                AdjustmentSettings::gradient_map(GradientMap::new(Ramp::default(), false)),
            ),
            (
                "tone-curve",
                AdjustmentSettings::tone_curve(
                    ToneCurves::identity().with_curve(ToneChannel::Composite, curve.clone()),
                ),
            ),
            (
                "tone-curve-red",
                AdjustmentSettings::tone_curve(
                    ToneCurves::identity().with_curve(ToneChannel::Red, curve),
                ),
            ),
            (
                "color-balance",
                AdjustmentSettings::color_balance(
                    ColorBalance::new(
                        [10.0, -20.0, 30.0],
                        [40.0, 0.0, -30.0],
                        [0.0, 20.0, 50.0],
                        true,
                    )
                    .unwrap(),
                ),
            ),
            (
                "color-balance-free",
                AdjustmentSettings::color_balance(
                    ColorBalance::new(
                        [100.0, 100.0, -100.0],
                        [-100.0, 60.0, 100.0],
                        [100.0, -100.0, 100.0],
                        false,
                    )
                    .unwrap(),
                ),
            ),
            (
                "color-balance-neutral",
                AdjustmentSettings::color_balance(ColorBalance::neutral()),
            ),
            (
                "brightness-contrast",
                AdjustmentSettings::brightness_contrast(
                    BrightnessContrast::new(30.0, 20.0).unwrap(),
                ),
            ),
            (
                "threshold",
                AdjustmentSettings::threshold(Threshold::new(128).unwrap()),
            ),
            (
                "posterize",
                AdjustmentSettings::posterize(Posterize::new(5).unwrap()),
            ),
            (
                "posterize-255",
                AdjustmentSettings::posterize(Posterize::new(255).unwrap()),
            ),
        ]
    }

    fn pixels(rng: &mut Rng, count: usize) -> Vec<u8> {
        let mut v: Vec<u8> = (0..count * 4).map(|_| rng.byte()).collect();
        for p in v.chunks_exact_mut(4) {
            p[3] = match rng.next() & 7 {
                0 | 1 => 0,
                2 | 3 => 255,
                4 => 1,
                _ => p[3],
            };
            // 灰色・同点の成分を混ぜる（彩度 0 の分岐）
            match rng.next() % 11 {
                0 => {
                    p[1] = p[0];
                    p[2] = p[0];
                }
                1 => p[2] = p[1],
                _ => {}
            }
        }
        v
    }

    fn factor_table() -> [f64; 256] {
        let mut factor = [0.0; 256];
        for (h, f) in factor.iter_mut().enumerate() {
            *f = 1.0 - 0.8 * UNIT[h];
        }
        factor
    }

    #[test]
    fn adjustment_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(31);
        let factor = factor_table();
        let amounts = [1.0, 0.7, 0.25, 1e-305, 0.0, 1.5];
        // 長さ: N で割り切れない・256 画素ずつの段を跨ぐ
        let lengths = [0usize, 1, 3, 4, 5, 9, 63, 256, 257, 515];
        let modes = [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Overlay,
            BlendMode::SoftLight,
            BlendMode::ColorDodge,
            BlendMode::Divide,
            BlendMode::HardMix,
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
            BlendMode::DarkerColor,
            BlendMode::PassThrough,
        ];
        for (name, settings) in every_kind() {
            for channel in [ChannelKind::Color, ChannelKind::Scalar] {
                let kernel = settings.kernel(channel);
                for &mode in &modes {
                    for &n in &lengths {
                        for &amount in &amounts {
                            let below = pixels(&mut rng, n);
                            let mask = pixels(&mut rng, n);
                            for masked in [false, true] {
                                let a = RowAmount {
                                    opacity: amount,
                                    mask: masked.then_some((&mask[..], 4, &factor)),
                                };
                                let mut want = below.clone();
                                for i in 0..n {
                                    let d = Rgba8::from_slice(&below[i * 4..]);
                                    let v = kernel.composite(d, a.at(i), mode);
                                    want[i * 4..i * 4 + 4].copy_from_slice(&v.to_array());
                                    // 公開の画素の式とも同じ
                                    assert_eq!(
                                        v,
                                        settings.composite_in(channel, d, a.at(i), mode),
                                        "{name} kernel"
                                    );
                                }
                                for level in forced::supported() {
                                    let mut res = below.clone();
                                    kernel.composite_row_at(level, &mut res, a, mode);
                                    assert_eq!(
                                        res, want,
                                        "{name} {channel:?} {level:?} {mode:?} n={n} amount={amount} masked={masked}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// 端と同点（成分が等しい・最大最小が重なる）を含む、色の格子（16³）。
    fn lattice() -> Vec<[u8; 4]> {
        const V: [u8; 16] = [
            0, 1, 2, 17, 34, 51, 85, 127, 128, 153, 170, 204, 238, 253, 254, 255,
        ];
        let mut out = Vec::new();
        for &r in &V {
            for &g in &V {
                for &b in &V {
                    out.push([r, g, b, 255]);
                }
            }
        }
        out
    }

    unsafe fn hue_saturation_for_random_colors<V: Lanes32>() {
        let mut rng = Rng(41);
        let params = [
            (40.0, 0.3, 0.1),
            (-120.0, -0.6, -0.4),
            (180.0, 1.0, 1.0),
            (-180.0, 1.0, -1.0),
            (0.0, 0.0, 0.0),
            (91.5, -1.0, 0.0),
            (12.0, 0.55, 0.999),
        ];
        for (hue, saturation, lightness) in params {
            let settings = AdjustmentSettings::hue_saturation(hue, saturation, lightness).unwrap();
            let h = HueSat32::new(hue, saturation, lightness);
            let grid = lattice();
            let random =
                (0..40_000).map(|_| (0..V::N * 4).map(|_| rng.byte()).collect::<Vec<u8>>());
            let structured = grid
                .chunks(V::N)
                .filter(|c| c.len() == V::N)
                .map(|c| c.concat());
            for bytes in structured.chain(random.collect::<Vec<_>>()) {
                let px = V::load(&bytes);
                let got = hue_saturation32::<V>(&h, [px[0], px[1], px[2]]);
                for k in 0..V::N {
                    let c = Rgba8::from_slice(&bytes[k * 4..]);
                    let want = settings.apply(c);
                    let have = [
                        V::lane(got[0], k) as u8,
                        V::lane(got[1], k) as u8,
                        V::lane(got[2], k) as u8,
                    ];
                    assert_eq!(
                        have,
                        [want.r, want.g, want.b],
                        "{c:?} {hue} {saturation} {lightness}"
                    );
                }
            }
        }
    }

    #[test]
    fn hue_saturation_lanes_match_the_scalar_for_random_colors() {
        pigmentra_core::math::simd::on_each_level32!(hue_saturation_for_random_colors);
    }

    unsafe fn color_balance_for_random_colors<V: Lanes32>() {
        let mut rng = Rng(42);
        for (_, settings) in every_kind() {
            let Some(balance) = settings.color_balance_value().copied() else {
                continue;
            };
            if balance.is_neutral() {
                continue;
            }
            let (values, preserve) = balance.parts();
            let b = Balance32::new(values, preserve);
            let grid = lattice();
            let random =
                (0..40_000).map(|_| (0..V::N * 4).map(|_| rng.byte()).collect::<Vec<u8>>());
            let structured = grid
                .chunks(V::N)
                .filter(|c| c.len() == V::N)
                .map(|c| c.concat());
            for bytes in structured.chain(random.collect::<Vec<_>>()) {
                let px = V::load(&bytes);
                let got = color_balance32::<V>(&b, [px[0], px[1], px[2]]);
                for k in 0..V::N {
                    let c = Rgba8::from_slice(&bytes[k * 4..]);
                    let want = balance.apply(c);
                    let have = [
                        V::lane(got[0], k) as u8,
                        V::lane(got[1], k) as u8,
                        V::lane(got[2], k) as u8,
                    ];
                    assert_eq!(have, [want.r, want.g, want.b], "{c:?}");
                }
            }
        }
    }

    #[test]
    fn color_balance_lanes_match_the_scalar_for_random_colors() {
        pigmentra_core::math::simd::on_each_level32!(color_balance_for_random_colors);
    }

    /// f32 にする前の f64 のカラーバランスの式（比べるためだけに残す）。
    fn color_balance_f64(values: &[[f64; 3]; 3], preserve: bool, c: Rgba8) -> Rgba8 {
        use pigmentra_core::math::{clamp01, to_byte};
        let lum = |r: f64, g: f64, b: f64| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let (r, g, b) = (UNIT[c.r as usize], UNIT[c.g as usize], UNIT[c.b as usize]);
        let y = lum(r, g, b);
        let w = [(1.0 - y) * (1.0 - y), 4.0 * y * (1.0 - y), y * y];
        let mut d = [0.0; 3];
        for (k, delta) in d.iter_mut().enumerate() {
            let sum: f64 = (0..3).map(|range| values[range][k] * w[range]).sum();
            *delta = sum / 100.0 * 0.3;
        }
        let (mut r2, mut g2, mut b2) = (r + d[0], g + d[1], b + d[2]);
        if preserve {
            let back = y - lum(clamp01(r2), clamp01(g2), clamp01(b2));
            r2 += back;
            g2 += back;
            b2 += back;
        }
        Rgba8::new(
            to_byte(clamp01(r2)),
            to_byte(clamp01(g2)),
            to_byte(clamp01(b2)),
            c.a,
        )
    }

    /// f32 の式と f64 の式の差: RGB の立方体の 3 刻み（86³）と灰色の近く（成分の差 ±3 以内）で、どれも 1 段以内。違うバイトの割合は
    /// `--nocapture` で出す。
    #[test]
    fn color_balance_stays_within_one_step_of_the_f64_formula() {
        let mut colors = Vec::new();
        for r in (0..=255u32).step_by(3) {
            for g in (0..=255u32).step_by(3) {
                for b in (0..=255u32).step_by(3) {
                    colors.push(Rgba8::new(r as u8, g as u8, b as u8, 255));
                }
            }
        }
        for v in 0..=255i32 {
            for dg in -3..=3i32 {
                for db in -3..=3i32 {
                    let (g, b) = (v + dg, v + db);
                    if (0..=255).contains(&g) && (0..=255).contains(&b) {
                        colors.push(Rgba8::new(v as u8, g as u8, b as u8, 255));
                    }
                }
            }
        }
        for (name, settings) in every_kind() {
            let Some(balance) = settings.color_balance_value().copied() else {
                continue;
            };
            let (values, preserve) = balance.parts();
            let (mut worst, mut differ) = (0u8, 0usize);
            for &c in &colors {
                let got = balance.apply(c);
                let want = if balance.is_neutral() {
                    c
                } else {
                    color_balance_f64(values, preserve, c)
                };
                for (a, b) in got.to_array().into_iter().zip(want.to_array()) {
                    worst = worst.max(a.abs_diff(b));
                    differ += usize::from(a != b);
                }
            }
            let total = colors.len() * 3;
            println!(
                "{name}: 最大 {worst} 段・違うバイト {differ} / {total}（{:.4}%）",
                differ as f64 * 100.0 / total as f64
            );
            assert!(worst <= 1, "{name}: 最大 {worst} 段");
        }
    }

    /// f32 にする前の f64 の色相/彩度の式（比べるためだけに残す）。
    fn hue_saturation_f64(hue: f64, saturation: f64, lightness: f64, c: [u8; 3]) -> [u8; 3] {
        use pigmentra_core::math::to_byte;
        fn hue_to_rgb(p: f64, q: f64, mut t: f64) -> f64 {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        }
        let (r, g, b) = (
            UNIT[c[0] as usize],
            UNIT[c[1] as usize],
            UNIT[c[2] as usize],
        );
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let mut l = (mx + mn) / 2.0;
        let (mut h, mut s) = (0.0, 0.0);
        let d = mx - mn;
        if d > 1e-12 {
            s = if l > 0.5 {
                d / (2.0 - mx - mn)
            } else {
                d / (mx + mn)
            };
            h = if mx == r {
                (g - b) / d + if g < b { 6.0 } else { 0.0 }
            } else if mx == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
            h /= 6.0;
        }
        h += hue / 360.0;
        h -= h.floor();
        s = (s * (1.0 + saturation)).clamp(0.0, 1.0);
        l = if lightness >= 0.0 {
            l + (1.0 - l) * lightness
        } else {
            l * (1.0 + lightness)
        };
        if s <= 0.0 {
            return [to_byte(l); 3];
        }
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        [h + 1.0 / 3.0, h, h - 1.0 / 3.0].map(|t| to_byte(hue_to_rgb(p, q, t)))
    }

    /// f32 の式と f64 の式の差: RGB の立方体の 3 刻み（86³）と灰色の近く（成分の差 ±3 以内）× 色相 7・彩度 5・明度 4 の 140 設定で、
    /// どれも 1 段以内。違うバイト・画素の割合は `--nocapture` で出す。
    #[test]
    fn hue_saturation_stays_within_one_step_of_the_f64_formula() {
        let mut colors = Vec::new();
        for r in (0..=255u32).step_by(3) {
            for g in (0..=255u32).step_by(3) {
                for b in (0..=255u32).step_by(3) {
                    colors.push([r as u8, g as u8, b as u8]);
                }
            }
        }
        for v in 0..=255i32 {
            for dg in -3..=3i32 {
                for db in -3..=3i32 {
                    let (g, b) = (v + dg, v + db);
                    if (0..=255).contains(&g) && (0..=255).contains(&b) {
                        colors.push([v as u8, g as u8, b as u8]);
                    }
                }
            }
        }
        let (mut worst, mut differ, mut total, mut pixels_differ, mut pixels) =
            (0u8, 0u64, 0u64, 0u64, 0u64);
        for hue in [-180.0, -120.0, -45.0, 0.0, 30.0, 90.0, 180.0] {
            for saturation in [-1.0, -0.5, 0.0, 0.4, 1.0] {
                for lightness in [-0.6, 0.0, 0.25, 0.8] {
                    let settings =
                        AdjustmentSettings::hue_saturation(hue, saturation, lightness).unwrap();
                    for c in &colors {
                        let want = hue_saturation_f64(hue, saturation, lightness, *c);
                        let got = settings.apply(Rgba8::new(c[0], c[1], c[2], 255));
                        let mut any = false;
                        for (a, b) in [got.r, got.g, got.b].into_iter().zip(want) {
                            let d = a.abs_diff(b);
                            worst = worst.max(d);
                            differ += u64::from(d != 0);
                            any |= d != 0;
                            total += 1;
                        }
                        pixels_differ += u64::from(any);
                        pixels += 1;
                    }
                }
            }
        }
        println!(
            "色相/彩度: 最大 {worst} 段・違うバイト {differ} / {total}（{:.3}%）・違う画素 {pixels_differ} / {pixels}（{:.3}%）",
            differ as f64 * 100.0 / total as f64,
            pixels_differ as f64 * 100.0 / pixels as f64
        );
        assert!(worst <= 1, "最大 {worst} 段");
    }
}

mod blend_rows {
    //! 合成の式が、道（1 本のレーン・SSE4.1・AVX2・NEON、この CPU が持つもの）によらず同じ bit・同じバイトを出すことの試験。
    //! 式そのもの（モードの値）は `blend.rs` の試験と、正解の絵（`tests/golden.rs` など）が見る。
    //! 入力は乱数（アルファ 0・255・境目の値を多めに）。
    #![allow(clippy::needless_range_loop)]

    use crate::math_simd::Rng;
    use pigmentra_core::blend::lanes::{self, dispatch_mode};
    use pigmentra_core::blend::rows::*;
    use pigmentra_core::math::simd::forced;
    use pigmentra_core::math::simd::on_each_level32;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neonx4;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2x8, Sse41x4};
    #[allow(unused_imports)]
    use {
        pigmentra_core::blend::lanes::{blend_rgb, is_simple},
        pigmentra_core::blend::MIN_SHORTCUT_ALPHA,
        pigmentra_core::math::simd::{self, to_byte32 as to_byte, Lanes32, Level, Scalar1},
        pigmentra_core::types::{BlendMode, Rgba8},
    };

    fn unit(b: usize) -> f32 {
        b as f32 / 255.0
    }

    // ───────── 分離できるモードの式: 下・上の 256 × 256 の全部の組 ─────────

    unsafe fn separable_for_every_byte_pair<V: Lanes32, const MODE: u8>() {
        for d in 0..256usize {
            let mut s = 0usize;
            while s < 256 {
                let dv = V::splat(unit(d));
                let sv = V::from_fn(|k| unit((s + k).min(255)));
                let got = lanes::separable::<V, MODE>(dv, sv);
                for k in 0..V::N {
                    let want = lanes::separable::<Scalar1, MODE>(unit(d), unit((s + k).min(255)));
                    assert_eq!(
                        V::lane(got, k).to_bits(),
                        want.to_bits(),
                        "{MODE} d={d} s={}",
                        (s + k).min(255)
                    );
                }
                s += V::N;
            }
        }
    }

    unsafe fn all_separable_modes<V: Lanes32>() {
        for mode in BlendMode::LAYER_MODES {
            if mode.is_separable() {
                dispatch_mode!(mode, separable_for_every_byte_pair::<V>());
            }
        }
    }

    #[test]
    fn separable_lanes_match_the_single_lane_for_every_byte_pair() {
        on_each_level32!(all_separable_modes);
    }

    // ───────── 3 成分のモード: 乱数の組 ─────────

    unsafe fn rgb_for_random_triples<V: Lanes32, const MODE: u8>() {
        let mut rng = Rng(u64::from(MODE) + 100);
        let mut next = || rng.unit() as f32;
        for round in 0..40_000 {
            // 成分の一部を等しくする・端の値にする（最大最小の同点・彩度 0・クリップの境）
            let mut d = [next(), next(), next()];
            let mut s = [next(), next(), next()];
            match round % 6 {
                0 => d[1] = d[0],
                1 => s[2] = s[1],
                2 => d = [d[0]; 3],
                3 => s = [s[0]; 3],
                4 => {
                    // 8 bit の値だけ（実際に来る入力）
                    for v in d.iter_mut().chain(s.iter_mut()) {
                        *v = unit((next() * 255.0) as usize);
                    }
                }
                _ => {}
            }
            let dv = [V::splat(d[0]), V::splat(d[1]), V::splat(d[2])];
            // レーンごとに別の上の色を入れる
            let ss: Vec<[f32; 3]> = (0..V::N)
                .map(|k| if k == 0 { s } else { [next(), next(), next()] })
                .collect();
            let sv = [
                V::from_fn(|k| ss[k][0]),
                V::from_fn(|k| ss[k][1]),
                V::from_fn(|k| ss[k][2]),
            ];
            let got = lanes::blend_rgb::<V, MODE>(dv, sv);
            for k in 0..V::N {
                let want = lanes::blend_rgb::<Scalar1, MODE>(d, ss[k]);
                let have = [V::lane(got[0], k), V::lane(got[1], k), V::lane(got[2], k)];
                assert_eq!(
                    have.map(f32::to_bits),
                    want.map(f32::to_bits),
                    "{MODE} d={d:?} s={:?}",
                    ss[k]
                );
            }
        }
    }

    unsafe fn all_rgb_modes<V: Lanes32>() {
        for mode in BlendMode::LAYER_MODES {
            if !mode.is_separable() {
                dispatch_mode!(mode, rgb_for_random_triples::<V>());
            }
        }
    }

    #[test]
    fn rgb_lanes_match_the_single_lane_for_random_triples() {
        on_each_level32!(all_rgb_modes);
    }

    // ───────── 行の核 ─────────

    fn factor_table() -> [f64; 256] {
        let mut factor = [0.0; 256];
        for (h, f) in factor.iter_mut().enumerate() {
            *f = 1.0 - 0.8 * (h as f64 / 255.0);
        }
        factor
    }

    /// 量: f32 へ丸めると 1 になる値・近道の境（1e-30）の前後・f32 の非正規化数・f32 では 0 になる値も入れる。
    const AMOUNTS: [f64; 12] = [
        1.0,
        0.7,
        0.5,
        1.0 / 255.0,
        1e-30,
        1e-31,
        1e-40,
        1e-305,
        0.999999999,
        0.99999,
        0.0,
        1.5,
    ];

    const LENGTHS: [usize; 15] = [0, 1, 2, 3, 4, 5, 7, 8, 9, 16, 17, 31, 33, 100, 515];

    fn bytes(rng: &mut Rng, n: usize) -> Vec<u8> {
        (0..n).map(|_| rng.byte()).collect()
    }

    /// アルファを 0・255・小さい値・乱数にしたバイト列。
    fn pixels(rng: &mut Rng, count: usize) -> Vec<u8> {
        let mut v = bytes(rng, count * 4);
        for p in v.chunks_exact_mut(4) {
            p[3] = match rng.next() & 7 {
                0 | 1 => 0,
                2 | 3 => 255,
                4 => 1,
                _ => p[3],
            };
        }
        v
    }

    fn levels() -> Vec<Level> {
        forced::supported()
    }

    #[test]
    fn blend_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(21);
        let factor = factor_table();
        for mode in BlendMode::LAYER_MODES
            .into_iter()
            .chain([BlendMode::PassThrough])
        {
            for &n in &LENGTHS {
                for &amount in &AMOUNTS {
                    for step in [4usize, 0] {
                        let below = pixels(&mut rng, n);
                        let over = pixels(&mut rng, if step == 0 { 1 } else { n });
                        let mask = pixels(&mut rng, n);
                        for masked in [false, true] {
                            let a = RowAmount {
                                opacity: amount,
                                mask: masked.then_some((&mask[..], 4, &factor)),
                            };
                            let mut want = below.clone();
                            for i in 0..n {
                                let d = Rgba8::from_slice(&below[i * 4..]);
                                let s = Rgba8::from_slice(&over[i * step..]);
                                want[i * 4..i * 4 + 4].copy_from_slice(
                                    &pigmentra_core::blend::blend(d, s, a.at(i), mode).to_array(),
                                );
                            }
                            for level in levels() {
                                let mut res = below.clone();
                                blend_row_at(level, &mut res, &over, step, a, mode);
                                assert_eq!(
                                    res, want,
                                    "{level:?} {mode:?} n={n} amount={amount} step={step} masked={masked}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn clip_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(22);
        let factor = factor_table();
        for mode in BlendMode::LAYER_MODES
            .into_iter()
            .chain([BlendMode::PassThrough])
        {
            for &n in &LENGTHS {
                for &amount in &AMOUNTS {
                    for step in [4usize, 0] {
                        let below = pixels(&mut rng, n);
                        let over = pixels(&mut rng, if step == 0 { 1 } else { n });
                        let mask = pixels(&mut rng, n);
                        for masked in [false, true] {
                            let a = RowAmount {
                                opacity: amount,
                                mask: masked.then_some((&mask[..], 4, &factor)),
                            };
                            let mut want = below.clone();
                            for i in 0..n {
                                let d = Rgba8::from_slice(&below[i * 4..]);
                                let s = Rgba8::from_slice(&over[i * step..]);
                                want[i * 4..i * 4 + 4].copy_from_slice(
                                    &pigmentra_core::blend::clip_onto(d, s, a.at(i), mode)
                                        .to_array(),
                                );
                            }
                            for level in levels() {
                                let mut g = below.clone();
                                clip_row_at(level, &mut g, &over, step, a, mode);
                                assert_eq!(
                                    g, want,
                                    "{level:?} {mode:?} n={n} amount={amount} step={step} masked={masked}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fade_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(23);
        let factor = factor_table();
        for &n in &LENGTHS {
            for &amount in &AMOUNTS {
                let below = pixels(&mut rng, n);
                let inner = pixels(&mut rng, n);
                let mask = pixels(&mut rng, n);
                for masked in [false, true] {
                    let a = RowAmount {
                        opacity: amount,
                        mask: masked.then_some((&mask[..], 4, &factor)),
                    };
                    let mut want = below.clone();
                    for i in 0..n {
                        let d = Rgba8::from_slice(&below[i * 4..]);
                        let s = Rgba8::from_slice(&inner[i * 4..]);
                        want[i * 4..i * 4 + 4].copy_from_slice(
                            &pigmentra_core::blend::fade(d, s, a.at(i)).to_array(),
                        );
                    }
                    for level in levels() {
                        let mut res = below.clone();
                        fade_row_at(level, &mut res, &inner, a);
                        assert_eq!(res, want, "{level:?} n={n} amount={amount} masked={masked}");
                    }
                }
            }
        }
    }

    /// 端の画素（N で割り切れない余り）と、行の外の領域を壊さないこと。
    #[test]
    fn rows_leave_the_bytes_outside_the_row_alone() {
        let mut rng = Rng(24);
        let a = RowAmount {
            opacity: 0.6,
            mask: None,
        };
        for level in levels() {
            for n in [1usize, 3, 5, 6, 9] {
                let mut res = pixels(&mut rng, n);
                res.extend_from_slice(&[0xAB; 7]);
                let over = pixels(&mut rng, n + 2);
                let mut r1 = res.clone();
                blend_row_at(level, &mut r1[..n * 4], &over, 4, a, BlendMode::Overlay);
                assert_eq!(&r1[n * 4..], &[0xAB; 7], "{level:?} n={n}");
            }
        }
    }

    /// 全体の道（`blend_row` が `level()` を見て選ぶ）も、固定した道ごとに同じバイトになる。
    #[test]
    fn the_dispatching_entry_points_follow_the_forced_level() {
        let mut rng = Rng(25);
        let factor = factor_table();
        let n = 70;
        let below = pixels(&mut rng, n);
        let over = pixels(&mut rng, n);
        let mask = pixels(&mut rng, n);
        let a = RowAmount {
            opacity: 0.8,
            mask: Some((&mask, 4, &factor)),
        };
        let mut results = Vec::new();
        for level in levels() {
            let r = forced::with_level(level, || {
                let mut res = below.clone();
                blend_row(&mut res, &over, 4, a, BlendMode::SoftLight);
                let mut g = below.clone();
                clip_row(&mut g, &over, 4, a, BlendMode::Hue);
                let mut f = below.clone();
                fade_row(&mut f, &over, a);
                (res, g, f)
            });
            results.push(r);
        }
        assert!(results.windows(2).all(|w| w[0] == w[1]));
    }
}

mod blend {
    use pigmentra_core::blend::lanes::dispatch_mode;
    use pigmentra_core::blend::*;
    use pigmentra_core::math::simd::{Lanes32, Scalar1};
    #[allow(unused_imports)]
    use pigmentra_core::types::{BlendMode, Rgba8};
    use BlendMode::*;

    /// モードの合成色 B(下, 上) を 1 本のレーンで。
    fn blend_rgb(
        mode: BlendMode,
        dr: f32,
        dg: f32,
        db: f32,
        sr: f32,
        sg: f32,
        sb: f32,
    ) -> (f32, f32, f32) {
        unsafe fn rgb<V: Lanes32, const MODE: u8>(d: [V::F; 3], s: [V::F; 3]) -> [V::F; 3] {
            lanes::blend_rgb::<V, MODE>(d, s)
        }
        // SAFETY: 1 本のレーンは CPU の前提を持たない
        let c = unsafe { dispatch_mode!(mode, rgb::<Scalar1>([dr, dg, db], [sr, sg, sb])) };
        (c[0], c[1], c[2])
    }

    fn gray(mode: BlendMode, d: f32, s: f32) -> f32 {
        blend_rgb(mode, d, d, d, s, s, s).0
    }

    #[test]
    fn separable_formulas() {
        // 分離できるモードの式の値の表（下 d, 上 s → 値）
        let cases: &[(BlendMode, f32, f32, f32)] = &[
            (Normal, 0.3, 0.8, 0.8),
            (Multiply, 0.5, 0.5, 0.25),
            (Screen, 0.5, 0.5, 0.75),
            (Overlay, 0.2, 0.8, 0.32),
            (Overlay, 0.8, 0.2, 0.68),
            (Darken, 0.3, 0.6, 0.3),
            (Lighten, 0.3, 0.6, 0.6),
            (ColorDodge, 0.25, 0.5, 0.5),
            (ColorDodge, 0.5, 0.5, 1.0),
            (ColorDodge, 0.0, 1.0, 0.0),
            (ColorBurn, 0.75, 0.5, 0.5),
            (ColorBurn, 0.5, 0.5, 0.0),
            (ColorBurn, 1.0, 0.0, 1.0),
            (LinearDodge, 0.3, 0.4, 0.7),
            (LinearDodge, 0.6, 0.6, 1.0),
            (LinearBurn, 0.6, 0.6, 0.2),
            (LinearBurn, 0.2, 0.3, 0.0),
            (HardLight, 0.2, 0.8, 0.68),
            (HardLight, 0.8, 0.2, 0.32),
            (SoftLight, 0.25, 0.75, 0.375),
            (SoftLight, 0.25, 0.25, 0.15625),
            (SoftLight, 0.25, 0.5, 0.25),
            (VividLight, 0.5, 0.25, 0.0),
            (VividLight, 0.25, 0.75, 0.5),
            (LinearLight, 0.5, 0.75, 1.0),
            (LinearLight, 0.5, 0.6, 0.7),
            (PinLight, 0.5, 0.1, 0.2),
            (PinLight, 0.5, 0.9, 0.8),
            (PinLight, 0.5, 0.5, 0.5),
            (Difference, 0.2, 0.7, 0.5),
            (Exclusion, 0.5, 0.5, 0.5),
            (Exclusion, 0.2, 0.5, 0.5),
            (Subtract, 0.7, 0.2, 0.5),
            (Subtract, 0.2, 0.7, 0.0),
            (Divide, 0.25, 0.5, 0.5),
            (Divide, 0.5, 0.0, 1.0),
            (Divide, 0.0, 0.0, 0.0),
            (Divide, 0.5, 0.25, 1.0),
        ];
        for &(mode, d, s, want) in cases {
            let got = gray(mode, d, s);
            assert!(
                (got - want).abs() <= 1e-6,
                "{mode:?} {d},{s}: {got} != {want}"
            );
        }
        assert_eq!(gray(HardMix, 128.0 / 255.0, 127.0 / 255.0), 1.0);
        assert_eq!(gray(HardMix, 128.0 / 255.0, 126.0 / 255.0), 0.0);
        assert_eq!(gray(HardMix, 0.0, 1.0), 1.0);
    }

    #[test]
    fn non_separable_modes() {
        let l = |c: (f32, f32, f32)| 0.3 * c.0 + 0.59 * c.1 + 0.11 * c.2;
        let c = blend_rgb(Color, 0.5, 0.5, 0.5, 0.9, 0.2, 0.1);
        assert!((l(c) - 0.5).abs() < 1e-6 && c.0 > c.1 && c.1 > c.2);
        let c = blend_rgb(Luminosity, 0.8, 0.3, 0.2, 0.25, 0.25, 0.25);
        assert!((l(c) - 0.25).abs() < 1e-6 && c.0 > c.1);
        let c = blend_rgb(Hue, 0.8, 0.3, 0.2, 0.5, 0.5, 0.5);
        let want = l((0.8, 0.3, 0.2));
        assert!(
            (c.0 - want).abs() < 1e-6 && (c.1 - want).abs() < 1e-6 && (c.2 - want).abs() < 1e-6
        );
        let c = blend_rgb(Saturation, 0.8, 0.3, 0.2, 0.9, 0.9, 0.9);
        assert!((c.0 - c.1).abs() < 1e-6 && (c.1 - c.2).abs() < 1e-6);
        let c = blend_rgb(Hue, 0.8, 0.2, 0.2, 0.1, 0.1, 0.9);
        assert!(c.2 > c.0 && (l(c) - l((0.8, 0.2, 0.2))).abs() < 1e-6);
        // 色の和の比較: 同点は下を保つ
        assert_eq!(
            blend_rgb(DarkerColor, 0.9, 0.1, 0.1, 0.3, 0.3, 0.3),
            (0.3, 0.3, 0.3)
        );
        assert_eq!(
            blend_rgb(LighterColor, 0.9, 0.1, 0.1, 0.3, 0.3, 0.3),
            (0.9, 0.1, 0.1)
        );
        let d = (51.0 / 255.0, 1.0, 153.0 / 255.0);
        let s = (1.0, 204.0 / 255.0, 0.0);
        assert_eq!(blend_rgb(DarkerColor, d.0, d.1, d.2, s.0, s.1, s.2), d);
        assert_eq!(blend_rgb(LighterColor, d.0, d.1, d.2, s.0, s.1, s.2), d);
    }

    #[test]
    fn blend_reference_values() {
        // 合成の式の値（不透明・半透明・下が透明・モード）
        let src = Rgba8::new(128, 64, 32, 128);
        assert_eq!(blend(Rgba8::TRANSPARENT, src, 1.0, Multiply), src);
        assert_eq!(
            blend(
                Rgba8::new(255, 0, 0, 255),
                Rgba8::new(0, 0, 255, 128),
                1.0,
                Normal
            ),
            Rgba8::new(127, 0, 128, 255)
        );
        assert_eq!(
            blend(
                Rgba8::new(128, 128, 128, 255),
                Rgba8::new(128, 128, 128, 255),
                1.0,
                Multiply
            )
            .r,
            64
        );
        assert_eq!(
            blend(
                Rgba8::new(128, 128, 128, 255),
                Rgba8::new(128, 128, 128, 255),
                1.0,
                Screen
            )
            .r,
            192
        );
        let over = Rgba8::new(200, 100, 50, 255);
        assert_eq!(blend(Rgba8::TRANSPARENT, over, 1.0, Multiply), over);
        let r = blend(Rgba8::new(100, 200, 255, 255), over, 0.5, Difference);
        assert_eq!((r.a, r.r), (255, 100));
    }

    /// 保存形式（.pgt の正本・PSD の取り込みの番号）に入る合成モードの数値は並べ替えず、個数も変えない（既存のファイルの意味が変わらない）。
    /// 末尾に足すときは、この表と個数を意図して書き換える。C# の BlendModeTests.TheStoredValuesOfTheFirstModesNeverChange は
    /// 0・1・2・25・26 と個数だけを見ているが、ここは 27 個の全部を C# の列挙の名前と並べて固定する。
    #[test]
    fn the_stored_values_of_every_mode_never_change() {
        let stored: [(BlendMode, u8, &str); 27] = [
            (Normal, 0, "Normal"),
            (Multiply, 1, "Multiply"),
            (Screen, 2, "Screen"),
            (Overlay, 3, "Overlay"),
            (Darken, 4, "Darken"),
            (Lighten, 5, "Lighten"),
            (ColorDodge, 6, "ColorDodge"),
            (ColorBurn, 7, "ColorBurn"),
            (LinearDodge, 8, "LinearDodge"),
            (LinearBurn, 9, "LinearBurn"),
            (HardLight, 10, "HardLight"),
            (SoftLight, 11, "SoftLight"),
            (VividLight, 12, "VividLight"),
            (LinearLight, 13, "LinearLight"),
            (PinLight, 14, "PinLight"),
            (HardMix, 15, "HardMix"),
            (Difference, 16, "Difference"),
            (Exclusion, 17, "Exclusion"),
            (Subtract, 18, "Subtract"),
            (Divide, 19, "Divide"),
            (Hue, 20, "Hue"),
            (Saturation, 21, "Saturation"),
            (Color, 22, "Color"),
            (Luminosity, 23, "Luminosity"),
            (DarkerColor, 24, "DarkerColor"),
            (LighterColor, 25, "LighterColor"),
            (PassThrough, 26, "PassThrough"),
        ];
        for (mode, value, name) in stored {
            assert_eq!(mode as u8, value, "{name} の保存値");
            assert_eq!(mode.name(), name);
            assert_eq!(BlendMode::from_index(value), Some(mode), "{name}");
            assert_eq!(BlendMode::from_name(name), Some(mode), "{name}");
        }
        // 個数: レイヤーに付けられる 26 と、グループだけの PassThrough。その先の番号は無い
        assert_eq!(stored.len(), 27);
        assert_eq!(BlendMode::LAYER_MODES.len(), 26);
        assert_eq!(
            BlendMode::LAYER_MODES.to_vec(),
            stored[..26].iter().map(|s| s.0).collect::<Vec<_>>(),
            "レイヤーのモードは番号の順"
        );
        assert!(BlendMode::LAYER_MODES.iter().all(|m| *m != PassThrough));
        for value in 27..=255u8 {
            assert_eq!(BlendMode::from_index(value), None, "{value}");
        }
        assert_eq!(BlendMode::from_name("Normal "), None);
        assert_eq!(BlendMode::from_name("normal"), None);
        assert_eq!(BlendMode::default(), Normal);
        // 成分ごとのモードは Multiply から Divide の 19 個（PassThrough・Hue 以降・Normal は成分ごとではない）
        assert_eq!(stored.iter().filter(|s| s.0.is_separable()).count(), 19);
    }
}

mod brush_continuous {
    use pigmentra_core::brush::continuous::*;
    #[allow(unused_imports)]
    use pigmentra_core::brush::*;

    #[test]
    fn the_clock_counts_whole_intervals_and_waits_for_time_to_move() {
        let mut c = ContinuousClock::default();
        assert_eq!(c.due(1.0, true), 0, "最初の入力は時計を合わせるだけ");
        assert_eq!(c.due(1.0, false), 0, "時刻が進まなければ置かない");
        assert_eq!(c.due(1.0 + CONTINUOUS_INTERVAL * 0.5, false), 0);
        assert_eq!(c.due(1.0 + CONTINUOUS_INTERVAL * 2.5, false), 2);
        assert_eq!(c.due(1.0 + CONTINUOUS_INTERVAL * 3.5, false), 1);
        // 距離のダブを並べた入力は、時計を今へ合わせる
        assert_eq!(c.due(2.0, true), 0);
        assert_eq!(c.due(2.0 + CONTINUOUS_INTERVAL * 1.5, false), 1);
        // 長く途切れた入力は上限まで
        assert_eq!(c.due(100.0, false), MAX_CONTINUOUS_PER_INPUT);
        assert_eq!(c.due(100.0, false), 0);
    }
}

mod brush_correction {
    use pigmentra_core::brush::correction::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2, pigmentra_core::brush::dynamics::f64_max,
        pigmentra_core::brush::settings::StrokeAssist, pigmentra_core::math::clamp01,
    };

    fn p(x: f64, y: f64, t: f64) -> PostPoint {
        PostPoint {
            x,
            y,
            pressure: 1.0,
            time: t,
            tilt: DVec2::ZERO,
            rotation: 0.0,
        }
    }

    #[test]
    fn small_wobbles_are_dropped_and_the_ends_stay() {
        let points: Vec<PostPoint> = (0..=50)
            .map(|i| {
                p(
                    i as f64 * 2.0,
                    if i % 2 == 0 { 0.3 } else { -0.3 },
                    i as f64,
                )
            })
            .collect();
        let out = smooth(&points, 1.0, None).expect("揺れを捨てる");
        assert_eq!((out[0].x, out[0].y), (points[0].x, points[0].y));
        let last = out.last().unwrap();
        assert_eq!((last.x, last.y), (100.0, 0.3));
        // 端と端を結ぶ線の上にそろう
        for q in &out {
            let line = 0.3 * q.x / 100.0;
            assert!((q.y - line).abs() < 0.32, "{q:?}");
        }
        // 揺れより小さな許しなら全部の点が残り、描き直さない
        assert!(smooth(&points, 0.1, None).is_none());
    }

    #[test]
    fn corners_beyond_the_tolerance_are_kept() {
        let points = [p(0.0, 0.0, 0.0), p(50.0, 50.0, 1.0), p(100.0, 0.0, 2.0)];
        assert!(smooth(&points, 1.0, None).is_none(), "角は残る");
        let points = [
            p(0.0, 0.0, 0.0),
            p(25.0, 25.2, 0.5),
            p(50.0, 50.0, 1.0),
            p(75.0, 25.0, 1.5),
            p(100.0, 0.0, 2.0),
        ];
        let out = smooth(&points, 1.0, None).unwrap();
        // 角は許しほどの丸みだけ（角の点から許しの内）
        let top = out.iter().map(|q| q.y).fold(f64::MIN, f64::max);
        assert!(top > 49.0 && top <= 50.0, "{top}");
    }

    #[test]
    fn a_zigzag_keeps_straight_sides_and_its_corners() {
        let vertices = [(0.0, 0.0), (50.0, 40.0), (100.0, 0.0), (150.0, 40.0)];
        let mut points = Vec::new();
        for w in vertices.windows(2) {
            for k in 0..10 {
                let t = k as f64 / 10.0;
                let wobble = if k % 2 == 0 { 0.2 } else { -0.2 };
                points.push(p(
                    w[0].0 + (w[1].0 - w[0].0) * t,
                    w[0].1 + (w[1].1 - w[0].1) * t + wobble,
                    points.len() as f64,
                ));
            }
        }
        points.push(p(150.0, 40.0, points.len() as f64));
        let out = smooth(&points, 1.0, None).unwrap();
        for q in &out {
            // どの点も、いちばん近い辺から許しより離れない（辺が曲がって膨らまない）
            let d = vertices
                .windows(2)
                .map(|w| {
                    let (a, b) = (p(w[0].0, w[0].1, 0.0), p(w[1].0, w[1].1, 0.0));
                    off_segment(q, &a, &b)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(d < 1.0, "{q:?} {d}");
        }
    }

    #[test]
    fn the_smoothing_weight_uses_only_basic_arithmetic() {
        // 中心は 1、許しの 3 倍で 0、その外も 0。値は四則だけで決まる（(1 − (d/3σ)²)³）ので、OS によらず同じバイト
        assert_eq!(smooth_weight(0.0, 2.0), 1.0);
        assert_eq!(smooth_weight(6.0, 2.0), 0.0);
        assert_eq!(smooth_weight(-9.0, 2.0), 0.0);
        assert_eq!(smooth_weight(3.0, 2.0), 0.75 * 0.75 * 0.75);
        assert_eq!(smooth_weight(3.0, 2.0), smooth_weight(-3.0, 2.0));
        // 外へ向かって単調に減る
        let mut last = 1.0;
        for k in 1..=12 {
            let w = smooth_weight(k as f64 * 0.5, 2.0);
            assert!(w < last);
            last = w;
        }
    }

    #[test]
    fn speed_shrinks_the_tolerance() {
        let slow: Vec<PostPoint> = (0..=20)
            .map(|i| p(i as f64, if i % 2 == 0 { 0.4 } else { -0.4 }, i as f64))
            .collect();
        // 止まった速さでは許し 1 のまま捨てる
        assert!(smooth(&slow, 1.0, Some(3000.0)).is_some());
        // 速さの上限では半分の許し（0.5 < 0.8 の揺れ）で、捨てない
        let fast: Vec<PostPoint> = slow
            .iter()
            .map(|q| PostPoint {
                time: q.time / 10000.0,
                ..*q
            })
            .collect();
        assert!(smooth(&fast, 1.0, Some(3000.0)).is_none());
        assert!(smooth(&fast, 1.0, None).is_some());
    }

    #[test]
    fn the_view_scale_converts_the_tolerance() {
        let post = PostCorrection {
            on: true,
            strength: 10.0,
            view_scale: 2.0,
            ..PostCorrection::default()
        };
        assert_eq!(post.tolerance(false), 0.5);
        assert_eq!(post.tolerance(true), 1.0);
        let fixed = PostCorrection {
            by_view_scale: false,
            ..post
        };
        assert_eq!(fixed.tolerance(false), 1.0);
        assert_eq!(fixed.tolerance(true), 2.0);
        assert!(post.active() && !PostCorrection::default().active());
        assert!(PostCorrection {
            view_scale: 3.0,
            ..PostCorrection::default()
        }
        .is_default_setting());
    }

    #[test]
    fn the_stabilizer_length_follows_the_speed_type() {
        let mut a = StrokeAssist {
            stabilizer: 20.0,
            ..StrokeAssist::default()
        };
        assert_eq!(a.stabilizer_length(1000.0, 3000.0), 20.0);
        a.stabilizer_speed = Some(StabilizerSpeed::WeakenWhenFast);
        assert_eq!(a.stabilizer_length(0.0, 3000.0), 20.0);
        assert_eq!(a.stabilizer_length(3000.0, 3000.0), 10.0);
        assert_eq!(a.stabilizer_length(1500.0, 3000.0), 15.0);
        a.stabilizer_speed = Some(StabilizerSpeed::SlowOnly);
        assert_eq!(a.stabilizer_length(0.0, 3000.0), 20.0);
        assert_eq!(a.stabilizer_length(300.0, 3000.0), 10.0);
        assert_eq!(a.stabilizer_length(600.0, 3000.0), 0.0);
        assert_eq!(a.stabilizer_length(6000.0, 3000.0), 0.0);
    }

    #[test]
    fn the_sweep_limits_how_fast_pressure_falls() {
        let a = StrokeAssist {
            sweep: 1.0,
            ..StrokeAssist::default()
        };
        let mut s = Sweep::default();
        assert_eq!(s.pressure(&a, 1.0, 0.0), 1.0);
        let p = s.pressure(&a, 0.0, 100.0);
        assert!((p - (1.0 - SWEEP_FALL * 100.0)).abs() < 1e-12);
        // 上がるときはそのまま
        assert_eq!(s.pressure(&a, 1.0, 1.0), 1.0);
        // はらい 0 は何もしない
        let mut s = Sweep::default();
        let none = StrokeAssist::default();
        assert_eq!(s.pressure(&none, 1.0, 0.0), 1.0);
        assert_eq!(s.pressure(&none, 0.0, 1.0), 0.0);
        // 半分なら下がり方は 2 倍まで
        let half = StrokeAssist { sweep: 0.5, ..a };
        let mut s = Sweep::default();
        s.pressure(&half, 1.0, 0.0);
        let p = s.pressure(&half, 0.0, 100.0);
        assert!((p - (1.0 - 2.0 * SWEEP_FALL * 100.0)).abs() < 1e-12);
    }

    #[test]
    fn segments_start_from_the_previous_corner() {
        let mut points: Vec<PostPoint> = (0..=10)
            .map(|i| {
                p(
                    i as f64 * 3.0,
                    if i % 2 == 0 { 0.2 } else { -0.2 },
                    i as f64,
                )
            })
            .collect();
        points.push(p(30.0, 30.0, 11.0));
        let out = plan(&points, &[11], 1.0, None).unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0].1, "角で区切る");
        assert!(!out[1].1);
        assert_eq!(
            out[1].0,
            vec![points[11]],
            "2 点の区間はそのまま、前の点は入れない"
        );
        let first = &out[0].0;
        assert_eq!(first[0], points[0]);
        assert!(plan(&points, &[11], 0.01, None).is_none());
    }
}

mod brush_curve {
    use pigmentra_core::brush::curve::*;

    #[test]
    fn the_curve_passes_through_its_points_and_keeps_a_line_straight() {
        // C# StrokeCurveTests.TheCurvePassesThroughItsPointsAndKeepsALineStraight
        let (x, y) = point(0.0, 0.0, 10.0, 3.0, 20.0, -4.0, 31.0, 2.0, 0.0);
        assert!((x - 10.0).abs() < 1e-9 && (y - 3.0).abs() < 1e-9);
        let (x, y) = point(0.0, 0.0, 10.0, 3.0, 20.0, -4.0, 31.0, 2.0, 1.0);
        assert!((x - 20.0).abs() < 1e-9 && (y + 4.0).abs() < 1e-9);
        for i in 0..=10 {
            let t = i as f64 / 10.0;
            let (x, y) = point(0.0, 0.0, 2.0, 1.0, 10.0, 5.0, 11.0, 5.5, t);
            assert!((y - x * 0.5).abs() < 1e-9, "t={t}");
        }
        assert_eq!(reflect(1.0, 2.0, 3.0, 3.0), (5.0, 4.0));
        assert!(coincident(1.0, 1.0, 1.0 + 1e-7, 1.0));
        assert!(!coincident(1.0, 1.0, 1.0 + 1e-5, 1.0));
    }
}

mod brush_dual {
    use pigmentra_core::brush::dual::*;
    use pigmentra_core::brush::influence::INFLUENCE_STREAM;
    use pigmentra_core::brush::plan::TipRun;
    use pigmentra_core::brush::random::NetRandom;
    use pigmentra_core::brush::spray::SprayFrame;
    use pigmentra_core::brush::COLOR_STREAM;
    use pigmentra_core::brush::DUAL_STREAM;
    use std::sync::Arc;
    #[allow(unused_imports)]
    use {pigmentra_core::brush::*, std::f64::consts::PI};

    fn at(pressure: f64) -> PendingDab {
        PendingDab {
            x: 0.0,
            y: 0.0,
            pressure,
            arc: 0.0,
            direction: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.25,
            speed: 0.0,
        }
    }

    fn dual_brush(dual: DualBrush) -> Brush {
        Brush {
            dual: Some(dual),
            seed: 5,
            ..Brush::default()
        }
    }

    #[test]
    fn a_plain_dual_brush_draws_nothing_and_looks_plain() {
        let b = dual_brush(DualBrush::default());
        let mut run = DualRun::new(&b);
        assert!(run.random.is_none());
        assert_eq!(run.look(&b, &at(0.3)), DualLook::PLAIN);
    }

    #[test]
    fn the_pressure_scales_the_items_it_is_turned_on_for() {
        let mut b = dual_brush(DualBrush::default());
        b.influences.dual_size.pressure.on = true;
        b.influences.dual_thickness.pressure.on = true;
        let mut run = DualRun::new(&b);
        let look = run.look(&b, &at(0.4));
        assert_eq!(
            (look.size, look.flow, look.spacing, look.roundness),
            (0.4, 1.0, 1.0, 0.4)
        );
    }

    #[test]
    fn the_angle_adds_the_line_the_rotation_and_the_random_turn() {
        let mut b = dual_brush(DualBrush {
            angle_line: true,
            angle_rotation: true,
            ..DualBrush::default()
        });
        let mut run = DualRun::new(&b);
        assert!((run.look(&b, &at(1.0)).turn - 0.75).abs() < 1e-15);
        b.dual.as_mut().unwrap().angle_random = 0.5;
        let mut run = DualRun::new(&b);
        let mut r = NetRandom::new(5 ^ DUAL_INFLUENCE_STREAM);
        let want = 0.75 + (r.next_double() * 2.0 - 1.0) * PI * 0.5;
        assert_eq!(run.look(&b, &at(1.0)).turn, want);
    }

    /// 選び・反転の比べに使う 4 枚の筆先（組み込みの別々の画像）。
    fn four_tips() -> Vec<Arc<BrushTip>> {
        ["grain", "dots", "rim", "charcoal"]
            .iter()
            .map(|id| builtin_tip(id).unwrap())
            .collect()
    }

    fn index_of(list: &[Arc<BrushTip>], tip: Option<&BrushTip>) -> Option<usize> {
        let tip = tip?;
        list.iter().position(|t| std::ptr::eq(t.as_ref(), tip))
    }

    /// 主のブラシ（種 seed ^ DUAL_TIP_STREAM、同じ筆先と規則）の描点を n 個置いたときの、筆先の番号と反転の並び（主の `next_dab`）。
    fn main_sequence(
        tips: &[Arc<BrushTip>],
        selection: TipSelection,
        rules: [FlipRule; 2],
        n: usize,
    ) -> Vec<Option<(Option<usize>, bool, bool)>> {
        let main = Brush {
            seed: 5 ^ DUAL_TIP_STREAM,
            tip: TipShape {
                images: tips.to_vec(),
                selection,
                flip_x: rules[0],
                flip_y: rules[1],
                ..TipShape::default()
            },
            ..Brush::default()
        };
        let mut random = NetRandom::new(main.seed);
        let mut run = TipRun::new(&main);
        let dab = at(1.0);
        (0..n)
            .map(|i| {
                let c = main.stamp_controls(&dab, i as u64, 1.0, None);
                main.next_dab(&c, &dab, 4.0, 0.0, 4.0, &mut random, &mut run)
                    .map(|p| (index_of(tips, p.tip), p.flip_x, p.flip_y))
            })
            .collect()
    }

    /// 2 つ目（種 5、同じ筆先と規則）の 2 つ目のダブを n 個置いたときの並び（[`DualTips::place`]）。
    fn dual_sequence(
        tips: &[Arc<BrushTip>],
        selection: TipSelection,
        rules: [FlipRule; 2],
        n: usize,
    ) -> Vec<Option<(Option<usize>, bool, bool)>> {
        let b = dual_brush(DualBrush {
            tips: tips.to_vec(),
            selection,
            flip_x: rules[0],
            flip_y: rules[1],
            ..DualBrush::default()
        });
        let d = b.dual.as_ref().unwrap();
        let mut run = DualTips::new(&b);
        let frame = SprayFrame::document(d.radius, 0.0);
        (0..n)
            .map(|_| {
                run.place(d, &spot(0.0, 0.0, 0.5), 4.0, frame)
                    .map(|p| (index_of(tips, p.tip), p.flip_x, p.flip_y))
            })
            .collect()
    }

    #[test]
    fn the_secondary_picks_and_flips_its_tips_through_the_main_brushs_functions() {
        // 主の種を 2 つ目の種（ブラシの種 ^ DUAL_TIP_STREAM）にすると、繰り返し方法 6 種・反転 4 種のどれでも、選ばれる筆先の番号と
        // 反転の並びが主と同じ（同じ関数・同じ乱数の列を通る）
        let tips = four_tips();
        let flips = [
            [FlipRule::Off, FlipRule::Off],
            [FlipRule::On, FlipRule::Off],
            [FlipRule::Random, FlipRule::Random],
            [FlipRule::OnFold, FlipRule::On],
        ];
        for selection in [
            TipSelection::Random,
            TipSelection::Sequential,
            TipSelection::PingPong,
            TipSelection::Hold,
            TipSelection::Once,
            TipSelection::Shuffle,
        ] {
            for rules in flips {
                let want = main_sequence(&tips, selection, rules, 24);
                let got = dual_sequence(&tips, selection, rules, 24);
                assert_eq!(got, want, "{selection:?} {rules:?}");
            }
        }
        // 例: 折り返しは 0 1 2 3 2 1 0 1 …、折り返し時に反転は戻る向きだけ
        let got = dual_sequence(
            &tips,
            TipSelection::PingPong,
            [FlipRule::OnFold, FlipRule::Off],
            8,
        );
        let indices: Vec<usize> = got.iter().map(|g| g.unwrap().0.unwrap()).collect();
        assert_eq!(indices, [0, 1, 2, 3, 2, 1, 0, 1]);
        let back: Vec<bool> = got.iter().map(|g| g.unwrap().1).collect();
        assert_eq!(back, [false, false, false, false, true, true, true, false]);
        // 一巡のみは 4 つの後は置かない
        let once = dual_sequence(&tips, TipSelection::Once, flips[0], 6);
        assert!(once[..4].iter().all(Option::is_some) && once[4..].iter().all(Option::is_none));
    }

    #[test]
    fn the_secondary_spray_places_the_main_brushs_particles() {
        // 主に同じ散布・同じ角度・種 ^ DUAL_TIP_STREAM を入れると、粒子の数・位置・大きさ・向きが同じ（影響元は使わない）
        let spray = Spray {
            size: 3.0,
            link_size: true,
            density: 6.0,
            bias: 0.4,
            angle: 20.0,
            direction: SprayDirection::Whole,
            random_angle: Some(0.5),
        };
        let b = dual_brush(DualBrush {
            radius: 4.0,
            angle: 30.0,
            spray: Some(spray),
            ..DualBrush::default()
        });
        let d = b.dual.as_ref().unwrap();
        let mut main = Brush {
            seed: 5 ^ DUAL_TIP_STREAM,
            spray: Some(spray),
            influences: Influences::none(),
            ..Brush::default()
        };
        main.base.radius = 4.0;
        main.tip.angle = 30.0;
        let dab = PendingDab {
            x: 10.0,
            y: 20.0,
            direction: 0.5,
            ..at(1.0)
        };
        let frame = SprayFrame::document(4.0, 0.0);
        let mut want = Vec::new();
        let (mut random, mut run) = (NetRandom::new(main.seed), TipRun::new(&main));
        for i in 0..5 {
            let c = main.stamp_controls(&dab, i, 1.0, None);
            for _ in 0..run.spray.count(&main, &c) {
                let plan = main
                    .next_dab(&c, &dab, 4.0, 0.0, 4.0, &mut random, &mut run)
                    .and_then(|p| run.spray.place(&main, &c, &dab, p, frame));
                want.push(plan.map(|p| (p.x, p.y, p.radius, p.angle)));
            }
        }
        let mut got = Vec::new();
        let mut tips = DualTips::new(&b);
        for _ in 0..5 {
            for _ in 0..tips.count(d) {
                let p = tips.place(d, &spot(10.0, 20.0, 0.5), 4.0, frame);
                got.push(p.map(|p| (p.x, p.y, p.radius, p.angle.unwrap())));
            }
        }
        assert_eq!(got.len(), 30);
        assert_eq!(got, want);
        // 散布の間は旧形の数を使わない
        let counted = DualBrush {
            count: 4,
            ..d.clone()
        };
        assert_eq!(DualTips::new(&b).count(&counted), 6);
    }

    #[test]
    fn a_plain_secondary_draws_nothing_from_its_new_streams() {
        // 筆先 1 枚・反転なし・散布なしの 2 つ目は、筆先も反転もそのまま（今の 2 つ目のダブの画素のまま）
        let b = dual_brush(DualBrush {
            tip: builtin_tip("dots"),
            count: 3,
            ..DualBrush::default()
        });
        let d = b.dual.as_ref().unwrap();
        let mut tips = DualTips::new(&b);
        assert_eq!(tips.count(d), 3);
        let p = tips
            .place(d, &spot(1.0, 2.0, 0.0), 5.0, SprayFrame::document(8.0, 0.0))
            .unwrap();
        assert!(std::ptr::eq(p.tip.unwrap(), d.tip.as_deref().unwrap()));
        assert_eq!(
            (p.x, p.y, p.radius, p.angle, p.flip_x, p.flip_y),
            (1.0, 2.0, 5.0, None, false, false)
        );
        assert!(tips.run.spray.particles(None).is_none());
        let fresh = NetRandom::new(5 ^ DUAL_TIP_STREAM).next_double();
        assert_eq!(tips.random.next_double(), fresh, "引いていない");
    }

    #[test]
    fn the_secondary_texture_is_the_main_ceilings_formula_on_the_pool() {
        // 乗算: 溜まりへ置く覆い c に掛けた値は、主の天井（不透明度の係数 c）に質感を掛けた値と同じ。ほかの 7 つ: 主の天井と同じ式
        // c + (合わせた値 − c) × 深さ
        let image = builtin_tip("grain").unwrap();
        for mode in TextureMode::ALL {
            let tex = PaperTexture {
                mode,
                scale: 1.5,
                angle: if mode == TextureMode::Overlay {
                    30.0
                } else {
                    0.0
                },
                ..PaperTexture::new(image.clone(), 0.7)
            };
            let depth = 0.7f32;
            for y in 0..5i64 {
                let g = rows::Grain::new(&tex, y);
                for x in 0..9i64 {
                    for c in [0.0f32, 0.3, 0.75, 1.0] {
                        let got = rows::dual_textured(&tex, &g, depth, c, x);
                        let want = match mode.as_blend() {
                            None => rows::texture_scale_one(&g, depth, c, x),
                            Some(m) => {
                                let grain = rows::grain_one(&g, x);
                                c + (rows::combine32(m, c, grain) - c) * depth
                            }
                        };
                        assert_eq!(got, want, "{mode:?} ({x}, {y}) {c}");
                        assert_eq!(textured_at(&tex, c, x, y), got, "{mode:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_new_stream_differs_from_every_other_stream() {
        use pigmentra_core::brush::color_change::{COLOR_CHANGE_STREAM, COLOR_STROKE_STREAM};
        use pigmentra_core::brush::plan::{FLIP_STREAM, SHUFFLE_STREAM};
        use pigmentra_core::brush::spray::SPRAY_STREAM;
        // ブラシの種に混ぜる値の全部（主の列と、2 つ目が実際に引く列: 2 つ目の種 `種 ^ DUAL_TIP_STREAM` に、反転・並べ替え・散布が
        // 自分の値をさらに混ぜる）。種に ^ で混ぜるので、混ぜる値が違えばどの種でも列が違う
        let streams = [
            ("種そのもの（描点の乱数）", 0),
            ("COLOR_STREAM", COLOR_STREAM),
            ("DUAL_STREAM", DUAL_STREAM),
            ("INFLUENCE_STREAM", INFLUENCE_STREAM),
            ("COLOR_CHANGE_STREAM", COLOR_CHANGE_STREAM),
            ("COLOR_STROKE_STREAM", COLOR_STROKE_STREAM),
            ("FLIP_STREAM", FLIP_STREAM),
            ("SHUFFLE_STREAM", SHUFFLE_STREAM),
            ("SPRAY_STREAM", SPRAY_STREAM),
            ("DUAL_INFLUENCE_STREAM", DUAL_INFLUENCE_STREAM),
            ("DUAL_TIP_STREAM", DUAL_TIP_STREAM),
            (
                "DUAL_TIP_STREAM ^ FLIP_STREAM",
                DUAL_TIP_STREAM ^ FLIP_STREAM,
            ),
            (
                "DUAL_TIP_STREAM ^ SHUFFLE_STREAM",
                DUAL_TIP_STREAM ^ SHUFFLE_STREAM,
            ),
            (
                "DUAL_TIP_STREAM ^ SPRAY_STREAM",
                DUAL_TIP_STREAM ^ SPRAY_STREAM,
            ),
        ];
        for (i, (name_a, a)) in streams.iter().enumerate() {
            for (name_b, b) in &streams[i + 1..] {
                assert_ne!(a, b, "{name_a} と {name_b}");
            }
        }
    }

    #[test]
    fn the_spacing_factor_has_a_floor() {
        assert_eq!(step(4.0, 1.0), 4.0);
        assert_eq!(step(4.0, 0.5), 2.0);
        assert_eq!(step(4.0, 0.0), 4.0 * MIN_SPACING_FACTOR);
    }
}

mod brush_dynamics {
    use pigmentra_core::brush::dynamics::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::random::NetRandom,
        pigmentra_core::brush::settings::{ColorDynamics, DualBrushMode},
        pigmentra_core::math::{clamp01, to_byte},
        pigmentra_core::types::Rgba8,
    };

    #[test]
    fn hsv_conversion_is_the_textbook_one() {
        // C# BrushDynamicsTests.HsvConversionIsTheTextbookOne
        assert_eq!(rgb_to_hsv(1.0, 0.0, 0.0), (0.0, 1.0, 1.0));
        let (h, s, v) = rgb_to_hsv(0.0, 1.0, 0.0);
        assert!((h - 1.0 / 3.0).abs() < 1e-12 && s == 1.0 && v == 1.0);
        assert_eq!(rgb_to_hsv(0.5, 0.5, 0.5), (0.0, 0.0, 0.5));
        for (r, g, b) in [(0.2, 0.4, 0.9), (0.9, 0.1, 0.5), (0.3, 0.3, 0.1)] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let (r2, g2, b2) = hsv_to_rgb(h, s, v);
            assert!((r - r2).abs() < 1e-12 && (g - g2).abs() < 1e-12 && (b - b2).abs() < 1e-12);
        }
    }

    #[test]
    fn dual_modes_combine_coverage() {
        // C# BrushDynamicsTests.DualModesCombineCoverage
        use DualBrushMode::*;
        for m in DualBrushMode::ALL {
            assert_eq!(m.combine(0.0, 0.7), 0.0, "{m:?}");
        }
        assert_eq!(Multiply.combine(0.5, 0.5), 0.25);
        assert_eq!(Darken.combine(0.5, 0.25), 0.25);
        assert_eq!(Overlay.combine(0.25, 0.5), 0.25);
        assert_eq!(Overlay.combine(0.75, 0.5), 0.75);
        assert_eq!(ColorDodge.combine(0.25, 0.5), 0.5);
        assert_eq!(ColorDodge.combine(0.25, 1.0), 1.0);
        assert_eq!(ColorBurn.combine(0.5, 0.0), 0.0);
        assert_eq!(ColorBurn.combine(0.75, 0.5), 0.5);
        assert_eq!(LinearBurn.combine(0.5, 0.25), 0.0);
        assert_eq!(HardMix.combine(0.5, 0.5), 1.0);
        assert_eq!(HardMix.combine(0.5, 0.25), 0.0);
        assert_eq!(Subtract.combine(0.75, 0.25), 0.5);
    }

    #[test]
    fn pen_tilt_is_measured_from_upright() {
        // C# BrushDynamicsTests.PenTiltIsMeasuredFromUpright
        assert_eq!(pen_tilt::amount(0.0, 0.0), 0.0);
        assert_eq!(pen_tilt::amount(pen_tilt::MAX_ANGLE, 0.0), 1.0);
        assert!((pen_tilt::amount(std::f64::consts::FRAC_PI_4, 0.0) - 0.5).abs() < 1e-12);
        assert!((pen_tilt::amount(0.0, -std::f64::consts::FRAC_PI_4) - 0.5).abs() < 1e-12);
        assert_eq!(pen_tilt::azimuth(0.0, 0.0), 0.0);
        assert!((pen_tilt::azimuth(0.3, 0.3) - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert!((pen_tilt::azimuth(0.0, 0.4) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn fade_falls_linearly_to_zero() {
        assert_eq!(fade(0, 99), 1.0);
        assert_eq!(fade(4, 0), 1.0);
        assert_eq!(fade(4, 2), 0.5);
        assert_eq!(fade(4, 9), 0.0);
    }
}

mod brush_edge {
    use pigmentra_core::brush::edge::*;

    #[test]
    fn levels_round_trip_by_name_and_index() {
        for a in AntiAlias::ALL {
            assert_eq!(AntiAlias::from_id(a.id()), Some(a));
            assert_eq!(AntiAlias::from_index(a.index()), Some(a));
        }
        assert_eq!(AntiAlias::from_id("soft"), None);
        assert_eq!(AntiAlias::from_index(4), None);
        assert_eq!(AntiAlias::default(), AntiAlias::None);
        assert_eq!(
            AntiAlias::ALL.map(AntiAlias::band),
            [0.0, 0.5, 1.0, 2.0],
            "帯の幅は段の順に広がる"
        );
    }

    #[test]
    fn a_band_no_wider_than_the_soft_edge_is_the_old_formula() {
        for h in [0.0, 0.3, 0.8] {
            for i in 0..=100 {
                let d = i as f64 / 80.0;
                let old = if d > 1.0 {
                    0.0
                } else if d <= h {
                    1.0
                } else {
                    let t = (1.0 - d) / (1.0 - h);
                    t * t * (3.0 - 2.0 * t)
                };
                assert_eq!(cover64(d, h, 0.0, 1.0), old);
                assert_eq!(cover64(d, h, (1.0 - h) * 0.5, 1.0), old);
                assert_eq!(cover64(d, h, 1.0 - h, 1.0), old);
            }
        }
    }

    #[test]
    fn the_band_is_centred_on_the_half_cover_radius() {
        // 硬さ 1 の丸の帯の中心はもとの半径（覆い 0.5）、硬さ 0.8 でぼかしより広い帯は今の式の半分の半径
        let half = |h: f64, band: f64| {
            let (lo, hi) = bounds(h, band);
            let mid = (lo + hi) * 0.5;
            assert!((cover64(mid, h, band, 1.0) - 0.5).abs() < 1e-12);
            mid
        };
        assert!((half(1.0, 0.1) - 1.0).abs() < 1e-12);
        assert!((half(0.8, 0.5) - 0.9).abs() < 1e-12);
        // 帯は対称: 中心から等しく離れた所の覆いは足して 1
        for k in 1..10 {
            let x = k as f64 * 0.01;
            let s = cover64(1.0 - x, 1.0, 0.2, 1.0) + cover64(1.0 + x, 1.0, 0.2, 1.0);
            assert!((s - 1.0).abs() < 1e-12, "{s}");
        }
    }

    #[test]
    fn cover_falls_monotonically_and_is_zero_outside() {
        for (h, band, k) in [(1.0, 0.1, 1.0), (0.5, 0.9, 1.0), (1.0, 3.0, 0.3)] {
            let (_, outer) = bounds(h, band);
            let mut last = f64::INFINITY;
            for i in 0..=400 {
                let d = i as f64 / 100.0;
                let c = cover64(d, h, band, k);
                assert!(c <= last + 1e-15 && (0.0..=1.0).contains(&c));
                if d >= outer {
                    assert_eq!(c, 0.0);
                }
                last = c;
            }
        }
    }

    #[test]
    fn small_dabs_get_a_density_for_their_area() {
        // 中（帯 1）の硬い丸: 半径 0.5 以上は濃さ 1、それより小さいと半径²·4
        for (r, k) in [(2.0, 1.0), (0.5, 1.0), (0.3, 0.36), (0.1, 0.04)] {
            let e = band_and_density(1.0, 1.0, r, r);
            assert_eq!(e.band, 1.0);
            assert!((e.density - k).abs() < 1e-12, "{r} {}", e.density);
        }
        // 細い楕円は短い軸だけ薄くなる
        let e = band_and_density(1.0, 1.0, 5.0, 0.25);
        assert!((e.density - 0.5).abs() < 1e-12);
        // 弱は太い線では 0.5 のまま、細い線では 1 まで広げる（間は続く）
        assert_eq!(band_and_density(0.5, 1.0, 3.0, 3.0).band, 0.5);
        assert_eq!(band_and_density(0.5, 1.0, 1.0, 1.0).band, 0.5);
        assert_eq!(band_and_density(0.5, 1.0, 0.5, 0.5).band, 1.0);
        assert!((band_and_density(0.5, 1.0, 0.75, 0.75).band - 0.75).abs() < 1e-12);
        assert_eq!(band_and_density(0.0, 1.0, 0.1, 0.1), Edge::OFF);
    }

    #[test]
    fn ellipse_gradient_uses_the_scaled_direction_when_d_is_positive() {
        // d > 0 のときは (u/radius, v/minor) の大きさを d で割る（中心の式ではない）
        let g = ellipse_gradient(3.0, 4.0, 5.0, 5.0, 2.0);
        let want = ((3.0f64 / 5.0).powi(2) + (4.0f64 / 2.0).powi(2)).sqrt() / 5.0;
        assert!((g - want).abs() < 1e-12, "{g} {want}");
        assert!((g - 0.5).abs() > 1e-3, "中心の式（1/minor）とは違う: {g}");
        // 中心（d = 0）は短い軸の向き
        assert_eq!(ellipse_gradient(0.0, 0.0, 0.0, 5.0, 2.0), 0.5);
    }

    #[test]
    fn ellipse_gradient_divides_by_d_instead_of_multiplying() {
        // d で割る（掛けない）: u=0, v=4, d=4, radius=4, minor=2 → (4/2)/4 = 0.5
        let g = ellipse_gradient(0.0, 4.0, 4.0, 4.0, 2.0);
        assert!((g - 0.5).abs() < 1e-12, "{g}");
    }

    #[test]
    fn box_floor_measures_the_outside_distance_from_the_box() {
        // 箱 (bu, bv) = (3, 1) の外の (5, 0): 外の距離は 5 − 3 = 2、mid=0.5, g=1 → 2.5
        let f = box_floor(0.0, 1.0, 0.5, (5.0, 0.0), (3.0, 1.0));
        assert!((f - 2.5).abs() < 1e-12, "{f}");
        // 箱の中は外の距離 0 なので、値は d のまま
        assert_eq!(box_floor(0.7, 1.0, 0.5, (1.0, 0.5), (3.0, 1.0)), 0.7);
    }

    #[test]
    fn band_for_outer_inverts_bounds() {
        // h=0.5, outer=1.2: mid=(1+h)/2=0.75、帯は 2×(1.2−0.75)=0.9
        let b = band_for_outer(0.5, 1.2);
        assert!((b - 0.9).abs() < 1e-12, "{b}");
        // bounds の外の端が outer に戻る
        let (_, hi) = bounds(0.5, b);
        assert!((hi - 1.2).abs() < 1e-12, "{hi}");
    }

    #[test]
    fn band_and_density_uses_the_half_cover_radius() {
        // h=0.5 のとき覆いが半分になる半径は mid=(1+h)/2=0.75
        let e = band_and_density(1.0, 0.5, 0.5, 0.5);
        assert_eq!(e.band, 1.0);
        // 短い軸 0.5×0.75=0.375 は rho=0.5 より細いので濃さは 0.375/0.5=0.75、二乗で 0.5625
        assert!((e.density - 0.5625).abs() < 1e-12, "{}", e.density);
    }

    #[test]
    fn a_density_below_one_scales_the_band_cover() {
        // 濃さ 0.5 のダブは帯の式の覆いを 0.5 倍する（今の式の分岐には入らない）
        let c = cover64_floored(0.5, 0.5, 0.5, 0.2, 0.5);
        assert!((c - 0.5).abs() < 1e-12, "{c}");
    }

    #[test]
    fn widen_axes_grows_axes_narrower_than_half_the_band() {
        let e = Edge {
            band: 1.0,
            density: 1.0,
        };
        // h=0.5: 覆いが半分になる半径は t×0.75。t=0.5 は 0.375 < rho=0.5 なので 0.5/0.375 倍
        let (fa, fb) = widen_axes(&e, 0.5, 0.5, 2.0);
        assert!((fa - 0.5 / 0.375).abs() < 1e-12, "{fa}");
        // 太い軸は広げない
        assert_eq!(fb, 1.0);
    }

    #[test]
    fn texel_length_uses_the_inverse_metric() {
        // J·Jᵀ = [[1, 1], [1, 2]]（xy ≠ 0）, det = 1×2 − 1×1 = 1
        let m = TexelMetric::from_columns((1.0, 1.0), (0.0, 1.0));
        assert!(m.usable());
        // v=(1,0): (1×2 − 0 + 0)/1 = 2 → √2
        assert!((m.texel_length(1.0, 0.0) - 2.0f64.sqrt()).abs() < 1e-12);
        // v=(0,1): (0 − 0 + 1×1)/1 = 1
        assert!((m.texel_length(0.0, 1.0) - 1.0).abs() < 1e-12);
        // v=(1,1): (2 − 2 + 1)/1 = 1（xy の交差項が効く）
        assert!((m.texel_length(1.0, 1.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_metric_turns_frame_lengths_into_texels() {
        // テクセル 1 つが枠で x に 2、y に 0.5（軸に沿う）
        let m = TexelMetric::from_columns((2.0, 0.0), (0.0, 0.5));
        assert!(m.usable());
        assert!((m.gradient(1.0, 0.0) - 2.0).abs() < 1e-12);
        assert!((m.gradient(0.0, 1.0) - 0.5).abs() < 1e-12);
        assert!((m.texel_length(4.0, 0.0) - 2.0).abs() < 1e-12);
        assert!((m.texel_length(0.0, 1.0) - 2.0).abs() < 1e-12);
        let (big, small) = m.eigen();
        assert!(
            (big - 4.0).abs() < 1e-12 && (small - 0.25).abs() < 1e-12,
            "{big} {small}"
        );
        assert!(!TexelMetric::from_columns((1.0, 1.0), (2.0, 2.0)).usable());
    }

    #[test]
    fn is_off_only_without_a_band_at_full_density() {
        // 帯なし・濃さ 1 だけが「今の式のまま」
        assert!(Edge::OFF.is_off());
        assert!(Edge {
            band: 0.0,
            density: 1.0
        }
        .is_off());
        // 帯があるか濃さが 1 でなければ、今の式ではない
        assert!(!Edge {
            band: 0.1,
            density: 1.0
        }
        .is_off());
        assert!(!Edge {
            band: 0.0,
            density: 0.5
        }
        .is_off());
    }

    #[test]
    fn band_and_density_picks_the_narrower_axis() {
        // 細い線の広げは短い軸（a=0.5 < b=0.8）で決まる（帯は 1 まで）
        let e = band_and_density(0.6, 1.0, 0.5, 0.8);
        assert_eq!(e.band, 1.0, "広げは短い軸 0.5 で 1");
        assert_eq!(e.density, 1.0);
        // 短い軸が 2 番目でも同じ結果
        let e2 = band_and_density(0.6, 1.0, 0.8, 0.5);
        assert_eq!(e2.band, e.band);
        assert_eq!(e2.density, e.density);
    }

    #[test]
    fn above_is_strict() {
        assert!(above(1.0, 0.0));
        assert!(!above(0.0, 0.0), "等しいときは偽（否定して「以下」に使う）");
        assert!(!above(-1.0, 0.0));
    }

    #[test]
    fn band_for_outer_keeps_the_outer_edge_when_the_band_is_wide() {
        // h=0.5: mid=0.75、2×mid=1.5。outer=2.0 はこれを超えるので、いちばん広い帯は outer のまま
        assert_eq!(band_for_outer(0.5, 2.0), 2.0);
    }

    #[test]
    fn ellipse_gradient_squares_the_minor_axis_term() {
        // u=0, v=3, minor=1, d=3: 短い軸の項は (v/minor)² = 9 で、√9/3 = 1
        let g = ellipse_gradient(0.0, 3.0, 3.0, 4.0, 1.0);
        assert!((g - 1.0).abs() < 1e-12, "{g}");
    }

    #[test]
    fn a_hard_dab_without_a_band_is_covered_at_its_radius() {
        // 硬さ 1・帯なしの丸: 半径の上（d = 1）は覆い 1 のまま塗る（硬い縁）
        assert_eq!(cover64(1.0, 1.0, 0.0, 1.0), 1.0);
        assert_eq!(cover64_floored(1.0, 1.0, 1.0, 0.0, 1.0), 1.0);
        // 半径の外は 0
        assert_eq!(cover64(1.0 + 1e-9, 1.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn texel_length_divides_by_the_determinant() {
        // テクセルが X に 2・Y に 1 の長さの枠（J·Jᵀ = diag(4, 1)、det = 4）: 各軸のテクセル 1 つ分のベクトルは長さ 1
        let m = TexelMetric {
            xx: 4.0,
            xy: 0.0,
            yy: 1.0,
        };
        assert!((m.texel_length(2.0, 0.0) - 1.0).abs() < 1e-12);
        assert!((m.texel_length(0.0, 1.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn usable_compares_the_determinant_with_xx_times_yy() {
        // 一方の軸だけがごく短くても、直交していれば潰れていない（det = xx·yy が 1e-12·xx·yy を超える）
        let thin = |xx: f64, yy: f64| TexelMetric { xx, xy: 0.0, yy }.usable();
        assert!(thin(1.0, 1e-9));
        assert!(thin(1e-7, 1.0));
        // 大きな計量でも、det が xx·yy の 1e-12 倍に届かなければ潰れている
        let (xx, yy) = (1e6, 1e6);
        let xy = (xx * yy - 0.5f64).sqrt();
        assert!(!TexelMetric { xx, xy, yy }.usable());
    }
}

mod brush_effects {
    use pigmentra_core::brush::effects::*;
    #[allow(unused_imports)]
    use pigmentra_core::types::Rgba8;

    #[test]
    fn blur_averages_premultiplied_and_ignores_transparent_colour() {
        // C# BrushEffectTests.BlurLeavesZeroAlphaRgbAndIgnoresItsColorInTheAverage の式の部分
        let mut f = EffectFrame::new(0, 0, 3, 1);
        f.set(0, 0, Rgba8::new(200, 0, 0, 255));
        f.set(1, 0, Rgba8::new(0, 255, 0, 0)); // 透明の RGB は平均に入らない
        f.set(2, 0, Rgba8::new(0, 0, 100, 255));
        f.build_integral();
        let c = pigmentra_core::brush::rows::blur32(&f, 1, 0, 1, 3, 1);
        assert_eq!(c, Rgba8::new(100, 0, 50, 170));
        assert_eq!(f.len(), 3);
    }

    #[test]
    fn sample_is_bilinear_and_exact_on_pixels() {
        use pigmentra_core::brush::rows::sample32;
        let mut f = EffectFrame::new(2, 2, 2, 1);
        f.set(2, 2, Rgba8::new(0, 0, 0, 255));
        f.set(3, 2, Rgba8::new(255, 255, 255, 255));
        assert_eq!(sample32(&f, 2.0, 2.0, 4, 3), Rgba8::new(0, 0, 0, 255));
        assert_eq!(sample32(&f, 2.5, 2.0, 4, 3).r, 128);
        assert_eq!(sample32(&f, 3.5, 2.0, 4, 3), Rgba8::new(255, 255, 255, 255));
        // キャンバスの端の外は端を延ばす
    }

    #[test]
    fn byte255_rounds_and_clamps() {
        assert_eq!(byte255(-3.0), 0);
        assert_eq!(byte255(254.5), 255);
        assert_eq!(byte255(300.0), 255);
        assert_eq!(byte255(127.49), 127);
    }

    #[test]
    fn mix_effect_keeps_rgb_when_both_are_transparent() {
        assert_eq!(
            pigmentra_core::brush::rows::mix_effect32(
                Rgba8::new(9, 8, 7, 0),
                Rgba8::new(1, 2, 3, 0),
                0.5
            ),
            Rgba8::new(9, 8, 7, 0)
        );
    }
}

mod brush_influence {
    use pigmentra_core::brush::influence::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::random::NetRandom,
        pigmentra_core::curve::{Curve, CurvePoint},
        pigmentra_core::error::CoreError,
        pigmentra_core::math::{clamp01, require_finite},
        pigmentra_core::Reason,
    };

    fn pt(x: f64, y: f64) -> CurvePoint {
        CurvePoint { x, y }
    }

    #[test]
    fn the_default_and_a_straight_curve_return_the_pressure_untouched() {
        for r in [
            InputResponse::default(),
            InputResponse::new(0.0, vec![]).unwrap(),
            InputResponse::new(0.0, STRAIGHT.to_vec()).unwrap(),
        ] {
            assert!(r.is_identity());
            assert_eq!(r, InputResponse::default());
            for p in [0.0, 1e-300, 0.1234567891011, 0.5, 0.999999999, 1.0] {
                assert_eq!(r.apply(p).to_bits(), p.to_bits());
            }
        }
    }

    #[test]
    fn the_minimum_lifts_pressure_zero_and_keeps_one() {
        let r = InputResponse::new(0.25, vec![]).unwrap();
        assert!(!r.is_identity());
        assert_eq!(r.apply(0.0), 0.25);
        assert_eq!(r.apply(1.0), 1.0);
        assert_eq!(r.apply(0.5), 0.25 + 0.75 * 0.5);
        // 最小値 1 は筆圧を無視して 1
        let full = InputResponse::new(1.0, vec![]).unwrap();
        assert_eq!(full.apply(0.0), 1.0);
        assert_eq!(full.apply(0.3), 1.0);
    }

    #[test]
    fn a_signed_minimum_makes_the_factor_run_from_minus_one_to_one() {
        let r = InputResponse::new_signed(-1.0, vec![]).unwrap();
        assert_eq!(r.apply(0.0), -1.0);
        assert_eq!(r.apply(0.5), 0.0);
        assert_eq!(r.apply(1.0), 1.0);
        assert!(r.validate().is_err() && r.validate_signed().is_ok());
        // 曲線だけ変えても、最小値は保つ
        let bent = r
            .with_curve(vec![pt(0.0, 0.0), pt(0.5, 0.8), pt(1.0, 1.0)])
            .unwrap();
        assert_eq!(bent.min(), -1.0);
        assert!((bent.apply(0.5) - (-1.0 + 2.0 * 0.8)).abs() < 1e-12);
        // f32 に丸めても負の最小値は残る
        let r = InputResponse::new_signed(-0.1, vec![])
            .unwrap()
            .rounded_to_f32();
        assert_eq!(r.min(), -0.1f32 as f64);
        assert!(InputResponse::new_signed(-1.01, vec![]).is_err());
    }

    #[test]
    fn a_curve_bends_the_response_and_the_minimum_applies_after_it() {
        let soft = vec![pt(0.0, 0.0), pt(0.5, 0.8), pt(1.0, 1.0)];
        let r = InputResponse::new(0.0, soft.clone()).unwrap();
        assert!((r.apply(0.5) - 0.8).abs() < 1e-12, "{}", r.apply(0.5));
        assert_eq!(r.apply(0.0), 0.0);
        assert_eq!(r.apply(1.0), 1.0);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = r.apply(i as f64 / 100.0);
            assert!(v >= last - 1e-12 && (0.0..=1.0).contains(&v), "{i}: {v}");
            last = v;
        }
        let both = InputResponse::new(0.2, soft).unwrap();
        assert!((both.apply(0.5) - (0.2 + 0.8 * 0.8)).abs() < 1e-12);
        assert_eq!(both.apply(0.0), 0.2);
        assert_eq!(both.apply(1.0), 1.0);
    }

    #[test]
    fn a_curve_that_ends_below_one_scales_the_top() {
        let r = InputResponse::new(0.0, vec![pt(0.0, 0.0), pt(1.0, 0.6)]).unwrap();
        assert!((r.apply(1.0) - 0.6).abs() < 1e-12);
        assert!((r.apply(0.5) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn bad_minimums_and_curves_are_refused() {
        for min in [-0.1, 1.01, f64::NAN, f64::INFINITY] {
            assert!(InputResponse::new(min, vec![]).is_err(), "{min}");
        }
        let bad: Vec<Vec<CurvePoint>> = vec![
            vec![pt(0.0, 0.0)],                                           // 1 点
            vec![pt(0.0, 0.0), pt(0.5, 0.5)],                             // 終わりが 1 でない
            vec![pt(0.1, 0.0), pt(1.0, 1.0)],                             // 始まりが 0 でない
            vec![pt(0.0, 0.0), pt(0.5, 1.5), pt(1.0, 1.0)],               // 値が 1 を超える
            vec![pt(0.0, 0.0), pt(0.5, -0.1), pt(1.0, 1.0)],              // 値が負
            vec![pt(0.0, 0.0), pt(0.5, f64::NAN), pt(1.0, 1.0)],          // 有限でない
            vec![pt(0.0, 0.0), pt(0.01, 0.5), pt(1.0, 1.0)],              // 間隔が狭い
            vec![pt(0.0, 0.0), pt(0.6, 0.5), pt(0.4, 0.7), pt(1.0, 1.0)], // 入力の順でない
            (0..17)
                .map(|i| pt(i as f64 / 16.0, i as f64 / 16.0))
                .collect(), // 17 点
        ];
        for (i, curve) in bad.into_iter().enumerate() {
            assert!(InputResponse::new(0.0, curve).is_err(), "case {i}");
        }
        let sixteen: Vec<CurvePoint> = (0..16)
            .map(|i| pt(i as f64 / 15.0, i as f64 / 15.0))
            .collect();
        assert!(InputResponse::new(0.0, sixteen).is_ok());
    }

    #[test]
    fn a_checked_curve_goes_in_and_comes_back_out_unchanged() {
        let shaped = Curve::new(vec![pt(0.0, 0.0), pt(0.4, 0.7), pt(1.0, 1.0)]).unwrap();
        let r = InputResponse::from_curve(0.1, shaped.clone()).unwrap();
        assert_eq!(r.curve_shape(), shaped);
        assert_eq!(r.curve().len(), 3);
        assert_eq!(r.min(), 0.1);
        // 点の列から作ったものと同じ（評価も含めて）
        let from_points = InputResponse::new(0.1, shaped.points().to_vec()).unwrap();
        assert_eq!(r, from_points);
        for p in [0.0, 0.2, 0.4, 0.77, 1.0] {
            assert_eq!(r.apply(p).to_bits(), from_points.apply(p).to_bits());
        }
        // 差し替えは最小値を保つ。直線へ戻すと既定の曲線（点なし）に戻る
        let back = r.with_curve_shape(Curve::identity()).unwrap();
        assert_eq!(back.min(), 0.1);
        assert!(back.curve().is_empty());
        assert_eq!(back, InputResponse::new(0.1, vec![]).unwrap());
        assert_eq!(InputResponse::default().curve_shape(), Curve::identity());
        assert!(InputResponse::from_curve(1.5, Curve::identity()).is_err());
        assert!(InputResponse::from_curve(f64::NAN, Curve::identity()).is_err());
    }

    #[test]
    fn rounding_to_f32_is_stable_and_keeps_the_shape() {
        let r = InputResponse::new(
            0.123456789012345,
            vec![
                pt(0.0, 0.0),
                pt(0.3333333333333333, 0.7777777777777777),
                pt(1.0, 1.0),
            ],
        )
        .unwrap();
        let once = r.rounded_to_f32();
        assert_eq!(once.rounded_to_f32(), once);
        assert_eq!(once.min(), 0.123_456_79_f32 as f64);
        assert_eq!(once.curve().len(), 3);
        assert!((once.apply(0.4) - r.apply(0.4)).abs() < 1e-6);
    }

    fn x(pressure: f64, upright: f64, slow: f64) -> InputValues {
        InputValues {
            pressure,
            upright,
            slow,
        }
    }

    fn used(min: f64, curve: Vec<CurvePoint>) -> InputUse {
        InputUse {
            on: true,
            response: InputResponse::new(min, curve).unwrap(),
        }
    }

    #[test]
    fn an_influence_multiplies_the_responses_of_the_inputs_it_uses() {
        let soft = vec![pt(0.0, 0.0), pt(0.5, 0.8), pt(1.0, 1.0)];
        let i = Influence {
            pressure: used(0.2, vec![]),
            tilt: used(0.0, soft.clone()),
            speed: used(0.5, vec![]),
            random: used(0.1, vec![]),
        };
        let v = x(0.5, 0.25, 0.4);
        let expect = (0.2 + 0.8 * 0.5)
            * InputResponse::new(0.0, soft).unwrap().apply(0.25)
            * (0.5 + 0.5 * 0.4)
            * (0.1 + 0.9 * 0.7);
        let got = i.factor(&v, Some(0.7)).unwrap();
        assert!((got - expect).abs() < 1e-12, "{got} {expect}");
        // 筆圧でない入力だけを掛ける口は、筆圧を掛けない
        let others = i.times_others(2.0, &v, Some(0.7));
        assert!((others - 2.0 * expect / (0.2 + 0.8 * 0.5)).abs() < 1e-12);
    }

    #[test]
    fn inputs_that_are_off_are_not_multiplied_even_with_a_response() {
        // 切った入力の応え（最小値と曲線）は残るが、係数には掛けない: 値はビットまで同じ
        let mut i = Influence::BY_PRESSURE;
        i.tilt.response = InputResponse::new(0.3, vec![pt(0.0, 1.0), pt(1.0, 0.0)]).unwrap();
        i.speed.response = InputResponse::new(0.9, vec![]).unwrap();
        i.random.response = InputResponse::new(0.4, vec![]).unwrap();
        for v in [0.0, 1e-300, 0.123_456_789, 0.5, 1.0] {
            let values = x(v, 0.37, 0.61);
            assert_eq!(i.factor(&values, Some(0.9)).unwrap().to_bits(), v.to_bits());
            assert_eq!(i.times_others(v, &values, Some(0.9)).to_bits(), v.to_bits());
        }
        // どの入力も使わなければ係数は無い（呼び手は何も掛けない）
        assert_eq!(Influence::OFF.factor(&x(0.5, 0.5, 0.5), Some(0.5)), None);
        assert_eq!(Influence::OFF.pressure_factor(0.5), None);
        let kept = Influence {
            pressure: InputUse {
                on: false,
                response: InputResponse::new(0.5, vec![]).unwrap(),
            },
            ..Influence::OFF
        };
        assert!(!kept.is_on() && !kept.is_default());
        assert_eq!(kept.factor(&x(0.1, 0.1, 0.1), None), None);
    }

    #[test]
    fn the_default_straight_inputs_return_the_input_itself() {
        // 既定の応えの傾き・速度は、今までの式（1 − 傾き・1 − 速さの割合）をそのまま掛ける
        let i = Influence {
            tilt: InputUse::STRAIGHT,
            speed: InputUse::STRAIGHT,
            ..Influence::OFF
        };
        let v = x(0.0, 1.0 - 0.3, 1.0 - 0.25);
        let fade = 0.875;
        assert_eq!(
            i.times_others(fade, &v, None).to_bits(),
            (fade * (1.0 - 0.3) * (1.0 - 0.25)).to_bits()
        );
    }

    #[test]
    fn random_values_follow_the_seed_and_the_item_order_and_none_are_drawn_when_unused() {
        let mut inf = Influences::none();
        inf.flow.random = InputUse::STRAIGHT;
        inf.texture_density.random = InputUse::STRAIGHT;
        let draws = |seed: i32| {
            let mut r = NetRandom::new(seed);
            (0..3)
                .map(|_| inf.draw_random(Some(&mut r)))
                .collect::<Vec<_>>()
        };
        assert_eq!(draws(7), draws(7));
        assert_ne!(draws(7), draws(8));
        // 使う項目だけ、項目の並びの順に 1 つずつ引く（流量が先、質感の濃さが次）
        let mut r = NetRandom::new(7);
        let mut plain = NetRandom::new(7);
        let first = inf.draw_random(Some(&mut r));
        assert_eq!(first[2], Some(plain.next_double()));
        assert_eq!(first[5], Some(plain.next_double()));
        for (k, v) in first.iter().enumerate() {
            assert_eq!(v.is_some(), k == 2 || k == 5, "{k}");
            if let Some(v) = v {
                assert!((0.0..1.0).contains(v));
            }
        }
        // どの項目もランダムを使わなければ、1 つも引かない（列は進まない）
        let none = Influences::default();
        assert!(!none.uses(Input::Random));
        let mut r = NetRandom::new(11);
        assert_eq!(none.draw_random(Some(&mut r)), [None; 8]);
        assert_eq!(r.next_double(), NetRandom::new(11).next_double());
    }

    #[test]
    fn only_a_spray_source_using_the_tilt_makes_the_influences_use_the_tilt() {
        let mut inf = Influences::none();
        assert!(!inf.uses(Input::Tilt));
        inf.spray_mut(SprayItem::Density).input_mut(Input::Tilt).on = true;
        assert!(inf.uses(Input::Tilt));
        assert!(!inf.uses(Input::Speed));
        // ランダムは自分の乱数の列から引くので、影響元の乱数の列を要るかには数えない
        inf.spray_mut(SprayItem::Size).input_mut(Input::Random).on = true;
        assert!(!inf.uses(Input::Random));
    }

    #[test]
    fn the_default_influences_match_the_simple_brush_switches() {
        let d = Influences::default();
        assert_eq!(d.pressure_switches(), PressureSwitches::default());
        assert!(d.size.pressure.on && d.opacity.pressure.on && !d.flow.pressure.on);
        assert!(Item::ALL
            .into_iter()
            .filter(|i| !matches!(i, Item::Size | Item::Opacity))
            .all(|i| d.get(i).is_default()));
        assert_eq!(d.speed_max, Influences::DEFAULT_SPEED_MAX);
        let mut i = Influences::none();
        i.size.pressure.response = InputResponse::new(0.4, vec![]).unwrap();
        i.set_pressure_switches(PressureSwitches {
            size: true,
            opacity: false,
            flow: true,
        });
        // 切り替えだけを入れ替え、応えは残す
        assert_eq!(i.size.pressure.response.min(), 0.4);
        assert_eq!(
            i.pressure_switches(),
            PressureSwitches {
                size: true,
                opacity: false,
                flow: true
            }
        );
        assert_eq!(
            Influences::from_switches(PressureSwitches::NONE),
            Influences::none()
        );
    }

    #[test]
    fn validate_refuses_a_speed_limit_that_is_not_positive_and_finite() {
        assert!(Influences::default().validate().is_ok());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let i = Influences {
                speed_max: bad,
                ..Influences::default()
            };
            assert!(i.validate().is_err(), "{bad}");
        }
        // 応えは作るときに検査するので、持っている応えはいつも通る（範囲外・有限でない・形の合わない曲線は作れない）
        let mut i = Influences::none();
        for item in Item::ALL {
            for input in Input::ALL {
                i.get_mut(item).input_mut(input).response =
                    InputResponse::new(0.25, vec![pt(0.0, 1.0), pt(1.0, 0.0)]).unwrap();
            }
        }
        assert!(i.validate().is_ok());
        assert!(InputResponse::new(-0.01, vec![]).is_err());
        assert!(InputResponse::new(f64::INFINITY, vec![]).is_err());
        assert!(InputResponse::new(0.0, vec![pt(0.0, 0.0), pt(0.5, 1.2), pt(1.0, 1.0)]).is_err());
    }
}

mod brush_mix {
    use pigmentra_core::brush::mix::*;
    use pigmentra_core::brush::rows::{mix_effect32, mixed32, tally32};
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::effects::EffectFrame, pigmentra_core::brush::mix_space,
        pigmentra_core::error::CoreError, pigmentra_core::math::require_finite,
        pigmentra_core::types::Rgba8, pigmentra_core::Reason,
    };

    /// 色の混ぜの打点（混ぜる・標準の空間・最初でない打点）。
    fn plain_dab(carry: [f64; 4], paint: f64) -> MixDab {
        MixDab::new(
            &ColorMix {
                mode: MixMode::Mix,
                ..ColorMix::default()
            },
            carry,
            (paint, 1.0),
            (0, 0),
            0,
            false,
        )
    }

    #[test]
    fn the_default_does_not_mix_and_is_valid() {
        let m = ColorMix::default();
        assert!(!m.is_active());
        assert!(m.is_default());
        assert!(m.validate().is_ok());
        assert!(!m.wants_composite());
    }

    #[test]
    fn ranges_are_checked() {
        for bad in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
            for field in 0..3 {
                let mut m = ColorMix::default();
                match field {
                    0 => m.paint = bad,
                    1 => m.density = bad,
                    _ => m.stretch = bad,
                }
                assert!(m.validate().is_err(), "{field} {bad}");
            }
        }
        let edge = ColorMix {
            paint: 0.0,
            density: 1.0,
            stretch: 1.0,
            ..ColorMix::default()
        };
        assert!(edge.validate().is_ok());
    }

    #[test]
    fn mixing_weights_by_alpha_and_keeps_the_brush_alpha() {
        let red = [255.0, 0.0, 0.0, 255.0];
        let blue = [0.0, 0.0, 255.0, 255.0];
        // 量 0.5 の不透明どうし: 真ん中
        assert_eq!(mix_colors(blue, red, 0.5), Some([127.5, 0.0, 127.5, 255.0]));
        // 量 1 は荷そのもの、量 0 は下地そのもの（アルファは荷のまま）
        assert_eq!(mix_colors(blue, red, 1.0), Some([255.0, 0.0, 0.0, 255.0]));
        assert_eq!(mix_colors(blue, red, 0.0), Some([0.0, 0.0, 255.0, 255.0]));
        // 透明な下地の色は混ざらない（量によらず荷の色）
        let clear = [0.0, 255.0, 0.0, 0.0];
        assert_eq!(mix_colors(clear, red, 0.2), Some([255.0, 0.0, 0.0, 255.0]));
        // 半透明の荷は荷の重みが半分になるが、アルファは荷のまま
        let faint = [255.0, 0.0, 0.0, 51.0];
        let m = mix_colors(blue, faint, 0.5).unwrap();
        assert_eq!(m[3], 51.0);
        assert!(m[2] > m[0], "下地の重みの方が大きい {m:?}");
        // 量 0 で透明な下地は何も混ぜる色が無い
        assert_eq!(mix_colors(clear, red, 0.0), None);
    }

    #[test]
    fn the_mixed_pixel_matches_the_effect_mix_on_opaque_inputs() {
        // 効果のブラシの mix_effect（アルファ重みの補間）と、不透明どうしでは同じ重み・同じ丸め
        for (u, c, amount) in [
            (
                Rgba8::new(10, 200, 30, 255),
                Rgba8::new(250, 5, 90, 255),
                0.37,
            ),
            (
                Rgba8::new(0, 0, 0, 255),
                Rgba8::new(255, 255, 255, 255),
                0.5,
            ),
            (
                Rgba8::new(33, 66, 99, 255),
                Rgba8::new(99, 66, 33, 255),
                0.9,
            ),
        ] {
            let dab = plain_dab(straight(c), amount);
            let ours = mixed32(&dab, u).unwrap();
            let theirs = mix_effect32(u, c, amount as f32);
            assert_eq!(ours, theirs, "{u:?} {c:?} {amount}");
        }
    }

    #[test]
    fn the_carry_drags_the_picked_colour_by_the_stretch() {
        let draw = Rgba8::new(255, 0, 0, 255);
        // 最初の打点・色延び 0 は描く色
        assert_eq!(
            next_carry(None, draw, 0.7, MixSpace::Standard),
            [255.0, 0.0, 0.0, 255.0]
        );
        let loaded = Some([0.0, 0.0, 200.0, 255.0]);
        assert_eq!(
            next_carry(loaded, draw, 0.0, MixSpace::Standard),
            [255.0, 0.0, 0.0, 255.0]
        );
        // 色延び 1 は前の荷のまま（アルファは描く色）
        assert_eq!(
            next_carry(loaded, draw, 1.0, MixSpace::Standard),
            [0.0, 0.0, 200.0, 255.0]
        );
        assert_eq!(
            next_carry(loaded, draw, 0.5, MixSpace::Standard),
            [127.5, 0.0, 100.0, 255.0]
        );
    }

    #[test]
    fn the_load_becomes_the_mixed_average_and_stays_when_nothing_is_picked() {
        let dab = plain_dab([255.0, 0.0, 0.0, 255.0], 0.5);
        // 何も拾えない（下地が透明）
        let mut empty = MixTally::default();
        tally32(&mut empty, 1.0, Rgba8::new(9, 9, 9, 0));
        tally32(&mut empty, 1.0, Rgba8::new(9, 9, 9, 0));
        assert_eq!(dab.loaded_after(&empty), dab.carry);
        assert_eq!(dab.loaded_after(&MixTally::default()), dab.carry);
        // 青い不透明な下地: 荷 = 赤と青の半々
        let mut blue = MixTally::default();
        tally32(&mut blue, 1.0, Rgba8::new(0, 0, 255, 255));
        tally32(&mut blue, 0.5, Rgba8::new(0, 0, 255, 255));
        assert_eq!(dab.loaded_after(&blue), [127.5, 0.0, 127.5, 255.0]);
        // 被覆の半分が透明なら、拾う重みも半分（青の重み 0.25、赤の重み 0.5）
        let mut half = MixTally::default();
        tally32(&mut half, 1.0, Rgba8::new(0, 0, 255, 255));
        tally32(&mut half, 1.0, Rgba8::new(0, 0, 0, 0));
        let l = dab.loaded_after(&half);
        assert!((l[0] - 255.0 * 0.5 / 0.75).abs() < 1e-9, "{l:?}");
        assert!((l[2] - 255.0 * 0.25 / 0.75).abs() < 1e-9, "{l:?}");
    }

    #[test]
    fn tallies_merge_in_order_like_a_per_tile_sum() {
        let mut a = MixTally::default();
        tally32(&mut a, 0.3, Rgba8::new(10, 20, 30, 200));
        let mut b = MixTally::default();
        tally32(&mut b, 0.7, Rgba8::new(40, 50, 60, 255));
        let mut total = MixTally::default();
        total.merge(a);
        total.merge(b);
        // 積は f32、合計は f64
        assert_eq!(total.cover, f64::from(0.3f32) + f64::from(0.7f32));
        assert_eq!(
            total.weight,
            f64::from(0.3f32 * (200.0f32 / 255.0)) + f64::from(0.7f32)
        );
    }

    #[test]
    fn settle_folds_the_dab_into_the_load_and_clears_the_tally() {
        let mut run = MixRun::default();
        let dab = plain_dab([255.0, 0.0, 0.0, 255.0], 0.0);
        run.dab = Some(dab);
        tally32(&mut run.tally, 1.0, Rgba8::new(0, 255, 0, 255));
        run.settle();
        assert_eq!(run.loaded, Some([0.0, 255.0, 0.0, 255.0]));
        assert_eq!(run.tally, MixTally::default());
        assert!(run.dab.is_none());
        // 打点が無ければ荷はそのまま
        run.settle();
        assert_eq!(run.loaded, Some([0.0, 255.0, 0.0, 255.0]));
    }
}

mod brush_mix_space {
    use pigmentra_core::brush::mix_space::*;
    #[allow(unused_imports)]
    use pigmentra_core::generator::{to_linear, to_srgb};

    fn byte(v: f64) -> i32 {
        v.round() as i32
    }

    fn rgb(v: [f64; 3]) -> [i32; 3] {
        v.map(byte)
    }

    #[test]
    #[allow(clippy::needless_range_loop)] // 3×3 の積の添字
    fn the_matrices_are_inverses_and_keep_white_white() {
        for i in 0..3 {
            for j in 0..3 {
                let v: f64 = (0..3).map(|k| FROM_LMS[i][k] * TO_LMS[k][j]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((v - want).abs() < 1e-8, "{i} {j} {v}");
            }
        }
        let white = mix([255.0; 3], [255.0; 3], 0.5, 0);
        assert_eq!(rgb(white), [255, 255, 255]);
    }

    #[test]
    fn the_ends_are_not_mixed_and_a_same_colour_stays() {
        let (a, b) = ([12.0, 200.0, 99.0], [250.0, 3.0, 128.0]);
        for level in 0..=4 {
            assert_eq!(mix(a, b, 0.0, level), a);
            assert_eq!(mix(a, b, 1.0, level), b);
            // 同じ色どうしはどの重みでも同じ色（暗くならない）
            for t in [0.2, 0.5, 0.9] {
                let m = mix(a, a, t, level);
                for c in 0..3 {
                    assert!((m[c] - a[c]).abs() < 0.6, "{level} {t} {m:?}");
                }
            }
        }
    }

    #[test]
    fn blue_and_yellow_make_a_dark_green_where_the_standard_mix_is_grey() {
        let (blue, yellow) = ([0.0, 0.0, 255.0], [240.0, 208.0, 0.0]);
        let m = mix(blue, yellow, 0.6, 0);
        // 緑が一番強く、R は小さい
        assert!(m[1] > m[0] && m[1] > m[2], "{m:?}");
        assert!(m[0] < 60.0, "{m:?}");
        // 標準の混ぜ（sRGB の補間）は R・G・B が近い灰色
        let std = [144.0, 124.8, 102.0];
        let spread = |c: [f64; 3]| {
            c.iter().cloned().fold(f64::MIN, f64::max) - c.iter().cloned().fold(f64::MAX, f64::min)
        };
        assert!(spread(m) > spread(std) * 1.5, "{m:?}");
    }

    #[test]
    fn a_little_yellow_on_white_is_strongly_yellow() {
        let m = mix([255.0; 3], [240.0, 208.0, 0.0], 0.6, 0);
        // 標準の混ぜの青は 102。知覚的は白の反射がほとんど変わらないので、黄が強く出て青がもっと落ちる
        assert!(m[2] < 70.0, "{m:?}");
        assert!(m[0] > 235.0, "{m:?}");
    }

    #[test]
    fn a_stronger_correction_makes_the_mix_lighter() {
        let (blue, yellow) = ([0.0, 0.0, 255.0], [240.0, 208.0, 0.0]);
        let light = |m: [f64; 3]| m[0] * 0.2126 + m[1] * 0.7152 + m[2] * 0.0722;
        let mut last = -1.0;
        for level in 0..=4 {
            let l = light(mix(blue, yellow, 0.5, level));
            assert!(l > last, "{level} {l} {last}");
            last = l;
        }
        // 段の上限を超えた値は最高と同じ
        assert_eq!(mix(blue, yellow, 0.5, 9), mix(blue, yellow, 0.5, 4));
        // 端の色は補正で動かない
        assert_eq!(mix(blue, yellow, 0.0, 0), mix(blue, yellow, 0.0, 4));
    }

    #[test]
    fn a_heavier_weight_moves_the_mix_towards_that_colour() {
        let (a, b) = ([30.0, 60.0, 200.0], [220.0, 180.0, 20.0]);
        let mut last = f64::MIN;
        for k in 1..10 {
            let m = mix(a, b, f64::from(k) / 10.0, 4);
            assert!(m[0] > last, "{k}");
            last = m[0];
        }
    }

    #[test]
    fn fractional_values_interpolate_the_table() {
        let l = linear_of(100.5);
        assert!(l > to_linear(100) && l < to_linear(101));
        assert_eq!(linear_of(255.0), to_linear(255));
        assert_eq!(linear_of(-3.0), to_linear(0));
        assert_eq!(linear_of(300.0), to_linear(255));
    }
}

mod brush_plan {
    use pigmentra_core::brush::plan::*;
    use pigmentra_core::brush::random::NetRandom;
    #[allow(unused_imports)]
    use pigmentra_core::brush::*;

    #[test]
    fn speed_flow_multiplies_the_flow_control() {
        let mut brush = Brush::default();
        brush.influences.flow.speed.on = true;
        brush.influences.speed_max = 3000.0;
        let dab = PendingDab {
            x: 0.0,
            y: 0.0,
            pressure: 1.0,
            arc: 0.0,
            direction: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.0,
            speed: 1500.0,
        };
        let c = brush.stamp_controls(&dab, 0, 1.0, None);
        // 速さ 1500 / 上限 3000 → 1 − clamp01(0.5) = 0.5 を流量の係数に掛ける（足さない）
        assert!((c.flow - 0.5).abs() < 1e-12, "{}", c.flow);
    }

    fn still_dab() -> PendingDab {
        PendingDab {
            x: 0.0,
            y: 0.0,
            pressure: 1.0,
            arc: 0.0,
            direction: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.0,
            speed: 0.0,
        }
    }

    /// ブラシの最初の描点の計画（大きさ 4）。
    fn first_plan<'a>(brush: &'a Brush, dab: &PendingDab) -> (StampControls, DabPlan<'a>) {
        let c = brush.stamp_controls(dab, 0, 1.0, None);
        let mut random = NetRandom::new(0);
        let mut tips = TipRun::new(brush);
        let plan = brush
            .next_dab(&c, dab, 4.0, 0.0, 4.0, &mut random, &mut tips)
            .expect("大きさは正");
        (c, plan)
    }

    #[test]
    fn the_pen_rotation_turns_the_dab_the_same_way() {
        // ペンの軸の回転は筆先の角度に足す（回した向きに回る）
        let mut brush = Brush::default();
        brush.controls.rotation_angle = true;
        let dab = PendingDab {
            rotation: 0.25,
            ..still_dab()
        };
        let (_, plan) = first_plan(&brush, &dab);
        assert!((plan.angle - 0.25).abs() < 1e-15, "{}", plan.angle);
    }

    #[test]
    fn a_texture_with_no_depth_is_not_applied() {
        // 深さ 0 の質感は「無し」と同じで当てない。深さがあれば当てる
        let applied = |depth: f64| {
            let brush = Brush {
                texture: Some(PaperTexture::new(builtin_tip("grain").unwrap(), depth)),
                ..Brush::default()
            };
            let (c, plan) = first_plan(&brush, &still_dab());
            brush.dab_shape(&plan, &c).texture.is_some()
        };
        assert!(!applied(0.0));
        assert!(applied(0.5));
    }

    #[test]
    fn the_tilt_turns_the_dab_only_when_the_angle_follows_the_tilt() {
        // 傾きで大きさだけを変えるブラシは、ペンを倒した向きへ筆先を回さない
        let dab = PendingDab {
            tilt_x: 0.3,
            tilt_y: 0.4,
            ..still_dab()
        };
        let mut brush = Brush::default();
        brush.influences.size.tilt.on = true;
        assert_eq!(brush.stamp_controls(&dab, 0, 1.0, None).tilt_turn, 0.0);
        // 角度を傾きに沿わせると、倒した向きだけ回す
        brush.controls.tilt_angle = true;
        let turn = brush.stamp_controls(&dab, 0, 1.0, None).tilt_turn;
        assert!((turn - pen_tilt::azimuth(0.3, 0.4)).abs() < 1e-15, "{turn}");
    }
}

#[cfg(feature = "stroke-profile")]
mod brush_profile {
    use glam::DVec2;
    use pigmentra_core::brush::profile::*;
    use pigmentra_core::{Brush, BrushSettings, Document, Rgba8};

    #[test]
    fn a_stroke_adds_time_and_calls_to_every_stage_it_passes() {
        reset();
        let mut doc = Document::new(128, 128).unwrap();
        let layer = doc.add_layer("a").unwrap();
        let brush = Brush::from(BrushSettings {
            radius: 8.0,
            color: Rgba8::new(10, 20, 30, 255),
            ..BrushSettings::default()
        });
        let mut stroke = doc.begin_brush_stroke(layer, &brush).unwrap();
        for i in 0..20 {
            stroke
                .add_point(&mut doc, 10.0 + 5.0 * i as f64, 40.0, 1.0, DVec2::ZERO)
                .unwrap();
        }
        let stamps = doc.end_stroke(stroke).unwrap().stamps;
        let totals = take();
        let of = |stage: Stage| totals.iter().find(|(s, _)| *s == stage).unwrap().1;
        assert!(of(Stage::Stamp).calls >= stamps, "描点ごとに数える");
        assert!(of(Stage::Pixels).calls > 0 && of(Stage::Pixels).nanos > 0.0);
        assert!(of(Stage::Kernel).calls > 0);
        assert!(of(Stage::FirstTouch).calls > 0, "最初のタイルの写し");
        assert_eq!(of(Stage::Dual).calls, 0, "デュアルでないブラシは通らない");
    }
}

mod brush_random {
    use pigmentra_core::brush::random::*;

    /// Unity 2022.3 の Mono で `new Random(seed)` から引いた値（tools の外で 1 回だけ測った値。golden の sweeps でも見張る）。
    #[test]
    fn matches_monos_system_random() {
        let cases: [(i32, [u64; 6], [i32; 3], u64); 6] = [
            (
                0,
                [
                    0x3fe73d6286ae7ac5,
                    0x3fea278783344f0f,
                    0x3fe893a451b12749,
                    0x3fe1dc74dbe3b8ea,
                    0x3fca5f4b5d34be97,
                    0x3fe1e2625d63c4c5,
                ],
                [4, 113, 0],
                0x5ed79d4eca81cd2e,
            ),
            (
                -1,
                [
                    0x3fcfd45f463fa8bf,
                    0x3fbc59b7a038b36f,
                    0x3fdde380c33bc702,
                    0x3fe8b0fb20b161f6,
                    0x3fe50a65102a14ca,
                    0x3fdbb2b5cbb7656c,
                ],
                [1, 241, 0],
                0x2e6fb228bc15b8fa,
            ),
            (
                7,
                [
                    0x3fd886af25b10d5e,
                    0x3febe15398f7c2a7,
                    0x3fe52668c12a4cd2,
                    0x3faac20bd8358418,
                    0x3fd773a4caaee74a,
                    0x3fe5a32e18ab465c,
                ],
                [0, 244, 0],
                0xfb56e8ef9dfa9f00,
            ),
            (
                i32::MIN,
                [
                    0x3fe73d6286ae7ac5,
                    0x3fea278783344f0f,
                    0x3fe893a453312749,
                    0x3fe1dc74dbe3b8ea,
                    0x3fca5f4b5d34be97,
                    0x3fe1e2625ce3c4c5,
                ],
                [4, 113, 0],
                0x6abfb226ed5d67be,
            ),
            (
                0x2545F491 ^ 7,
                [
                    0x3fd6e1b168adc363,
                    0x3fe5a77cf7eb4efa,
                    0x3fbfca310c3f9462,
                    0x3fc2864a47250c95,
                    0x3fe2585aba64b0b5,
                    0x3fdf2f9737be5f2e,
                ],
                [2, 147, 0],
                0xe51c550aca6089f4,
            ),
            (
                -987654321,
                [
                    0x3fe5eae3a62bd5c7,
                    0x3fd5e33d12abc67a,
                    0x3fec7d7370b8fae7,
                    0x3fce6f8dab3cdf1b,
                    0x3fee917edc7d22fe,
                    0x3fdc3f24cbb87e4a,
                ],
                [1, 169, 0],
                0x4bca87ae950d6a46,
            ),
        ];
        for (seed, doubles, ints, hash) in cases {
            let mut r = NetRandom::new(seed);
            for d in doubles {
                assert_eq!(r.next_double().to_bits(), d, "種 {seed}");
            }
            assert_eq!(
                [r.next_below(5), r.next_below(256), r.next_below(1)],
                ints,
                "種 {seed}"
            );
            let mut h: u64 = 14695981039346656037;
            for _ in 0..100_000 {
                for b in r.next_double().to_bits().to_le_bytes() {
                    h ^= b as u64;
                    h = h.wrapping_mul(1099511628211);
                }
            }
            assert_eq!(h, hash, "種 {seed} の 10 万個");
        }
    }
}

mod brush_refer {
    //! 道（スカラー・SSE4.1・AVX2・NEON と画素ごとの式）とスレッドの数・ワーカーの経路によらず、はみ出し防止のストロークが同じバイトになること。
    use glam::DVec2;
    use pigmentra_core::brush::refer::*;
    use pigmentra_core::brush::rows::PER_PIXEL;
    use pigmentra_core::math::simd::{forced, Level};
    use pigmentra_core::{
        builtin_tip, Brush, BrushSettings, CanvasSymmetry, DualBrush, LayerId, PaperTexture,
        PressureSwitches, SymmetryMode,
    };
    use std::sync::atomic::Ordering;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        pigmentra_core::layer::LayerSetId,
        pigmentra_core::math::require_finite,
        pigmentra_core::near_color::{similar, ColorDistance},
        pigmentra_core::types::{Channel, LayerKind, Rect, Rgba8, RowOrder, TileCoord},
        pigmentra_core::{Document, Reason},
        std::collections::{HashMap, HashSet},
        std::sync::{Arc, Mutex},
    };

    fn scene() -> (Document, LayerId, LayerId) {
        let mut d = Document::with_tile_size(160, 96, 32).unwrap();
        let r = d.add_layer("参照").unwrap();
        for y in 0..96 {
            for (x, a) in [(70, 128), (71, 255), (72, 255), (73, 128)] {
                d.set_pixel(r, x, y, Rgba8::new(10, 10, 10, a)).unwrap();
            }
            if y % 3 == 0 {
                d.set_pixel(r, 110 + (y % 7), y, Rgba8::new(0, 0, 0, 255))
                    .unwrap();
            }
        }
        let p = d.add_layer("塗る").unwrap();
        d.clear_history().unwrap();
        (d, r, p)
    }

    fn brushes() -> Vec<Brush> {
        let base = Brush::simple(
            BrushSettings {
                radius: 18.0,
                hardness: 0.6,
                spacing: 0.1,
                opacity: 0.9,
                flow: 0.7,
                color: Rgba8::new(200, 40, 30, 255),
                ..BrushSettings::default()
            },
            PressureSwitches::NONE,
        );
        let lines = |amount: f64, mode: ExpandMode, expand: bool| ReferenceLines {
            enabled: true,
            expand,
            amount,
            mode,
            ..ReferenceLines::default()
        };
        let mut out = Vec::new();
        for l in [
            lines(0.0, ExpandMode::Round, false),
            lines(4.0, ExpandMode::Round, true),
            lines(4.0, ExpandMode::Square, true),
            lines(6.0, ExpandMode::Darkest, true),
            lines(-3.0, ExpandMode::Round, true),
        ] {
            let mut b = base.clone();
            b.reference_lines = l;
            out.push(b.clone());
            // デュアル・紙の質感・ダブごとの色（画素ごとの色の道）・対称
            let mut d = b.clone();
            d.dual = Some(DualBrush {
                radius: 6.0,
                ..DualBrush::default()
            });
            d.texture = Some(PaperTexture::new(builtin_tip("grain").unwrap(), 0.5));
            out.push(d);
            let mut c = b.clone();
            c.color.hue = 0.2;
            c.color.per_tip = true;
            c.seed = 3;
            out.push(c);
            let mut s = b.clone();
            s.symmetry =
                CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(80.0, 48.0), 2).unwrap();
            out.push(s);
        }
        out
    }

    fn run(b: &Brush) -> Vec<u8> {
        let (mut d, r, p) = scene();
        let marked: HashSet<LayerId> = [r].into_iter().collect();
        let mut s = d.begin_brush_stroke(p, b).unwrap();
        assert!(s
            .use_reference_layers(&mut d, &marked, Channel::Color)
            .unwrap());
        for (x, y) in [(20.0, 30.0), (90.0, 50.0), (150.0, 70.0), (60.0, 80.0)] {
            s.add_point(&mut d, x, y, 1.0, DVec2::ZERO).unwrap();
        }
        d.end_stroke(s).unwrap();
        d.layer(p)
            .unwrap()
            .surface(Channel::Color)
            .map(|s| {
                let mut out = Vec::new();
                for y in 0..96 {
                    for x in 0..160 {
                        out.extend_from_slice(&s.pixel(x, y).unwrap().to_array());
                    }
                }
                out
            })
            .unwrap_or_default()
    }

    fn per_pixel<R>(f: impl FnOnce() -> R) -> R {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                PER_PIXEL.store(false, Ordering::Relaxed);
            }
        }
        PER_PIXEL.store(true, Ordering::Relaxed);
        let _reset = Reset;
        f()
    }

    #[test]
    fn every_level_thread_count_and_worker_path_paints_the_same_bytes() {
        for (i, b) in brushes().iter().enumerate() {
            let reference = forced::with_level(Level::Scalar, || per_pixel(|| run(b)));
            assert!(reference.chunks_exact(4).any(|p| p[3] != 0), "{i}: 描いた");
            for level in forced::supported() {
                assert_eq!(
                    forced::with_level(level, || run(b)),
                    reference,
                    "{i}: {level:?}"
                );
            }
            let old = pigmentra_core::brush::set_parallel_dab_pixels(1);
            for threads in [1, 3] {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .unwrap();
                assert_eq!(
                    pool.install(|| run(b)),
                    reference,
                    "{i}: {threads} スレッド"
                );
            }
            pigmentra_core::brush::set_parallel_dab_pixels(old);
        }
    }
}

mod brush_ribbon {
    use pigmentra_core::brush::plan::TipRun;
    #[allow(unused_imports)]
    use pigmentra_core::brush::*;
    use std::sync::Arc;

    fn tip(w: u32, h: u32) -> Arc<BrushTip> {
        Arc::new(BrushTip::new("t", w, h, vec![255; (w * h) as usize]).unwrap())
    }

    fn ribbon_brush(images: Vec<Arc<BrushTip>>, selection: TipSelection) -> Brush {
        let mut b = Brush::default();
        b.tip.images = images;
        b.tip.selection = selection;
        b.tip.ribbon = true;
        b
    }

    #[test]
    fn consecutive_stamps_cover_the_arc_without_gaps() {
        // 幅 4・高さ 1 の筆先: 1 枚の長さは半径の 8 倍。半径 2・間隔 3 の描点を並べると、帯は前の帯の終わりから続く
        let brush = ribbon_brush(vec![tip(4, 1)], TipSelection::Sequential);
        let mut run = TipRun::new(&brush);
        let mut covered = 0.0;
        for k in 0..20u64 {
            let arc = 3.0 * k as f64;
            for p in run.ribbon_pieces(&brush, k, arc, 2.0, 3.0).unwrap() {
                let (lo, hi) = (arc + p.cut.lo * 2.0, arc + p.cut.hi * 2.0);
                assert!((lo - covered).abs() < 1e-9, "{k}: {lo} {covered}");
                assert!(hi > lo);
                covered = hi;
            }
        }
        assert!((covered - (57.0 + 1.5)).abs() < 1e-9, "{covered}");
    }

    #[test]
    fn several_tips_follow_the_repeat_order_by_arc_length() {
        let brush = ribbon_brush(
            vec![tip(2, 1), tip(2, 1), tip(2, 1)],
            TipSelection::PingPong,
        );
        let mut run = TipRun::new(&brush);
        let mut order = Vec::new();
        for k in 0..40u64 {
            for p in run.ribbon_pieces(&brush, k, k as f64, 1.0, 1.0).unwrap() {
                if order.last() != Some(&p.tip) {
                    order.push(p.tip);
                }
            }
        }
        // 1 枚の長さは半径の 4 倍（線の長さ 4）なので、40 の長さで 10 枚: 0 1 2 1 0 1 2 1 0 1
        let want: Vec<Option<usize>> = [0, 1, 2, 1, 0, 1, 2, 1, 0, 1].map(Some).to_vec();
        assert_eq!(order, want);
    }

    #[test]
    fn the_same_stamp_reuses_its_cut_and_still_dabs_add_nothing() {
        let brush = ribbon_brush(vec![tip(4, 1)], TipSelection::Sequential);
        let mut run = TipRun::new(&brush);
        // 押した点の描点は写さない
        assert!(run
            .ribbon_pieces(&brush, 0, 0.0, 2.0, 3.0)
            .unwrap()
            .is_empty());
        let a = run.ribbon_pieces(&brush, 1, 3.0, 2.0, 3.0).unwrap();
        assert_eq!(run.ribbon_pieces(&brush, 1, 3.0, 2.0, 3.0).unwrap(), a);
        assert!(!a.is_empty());
        // 線の長さの進まない描点（時刻で置いたダブ）は帯が空
        assert!(run
            .ribbon_pieces(&brush, 2, 3.0, 2.0, 3.0)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn once_stops_after_the_last_tip() {
        let brush = ribbon_brush(vec![tip(1, 1), tip(1, 1)], TipSelection::Once);
        let mut run = TipRun::new(&brush);
        let mut total = 0.0;
        for k in 0..20u64 {
            for p in run.ribbon_pieces(&brush, k, k as f64, 1.0, 1.0).unwrap() {
                total += p.cut.hi - p.cut.lo;
            }
        }
        // 1 枚の長さ 2（半径 1）× 2 枚
        assert!((total - 4.0).abs() < 1e-9, "{total}");
    }
}

mod brush_rows {
    //! 行の核（[`super`]）が、道（スカラー・SSE4.1・AVX2・NEON）によらず、画素ごとの式（`apply_at`）と同じバイトを出すこと。ブラシ・レイヤーの中身・
    //! タイルの大きさ・点の列を乱数で振って、同じ入力を画素ごとの式（行の核を使わない）と この CPU が持つ全部の道の行の核で描き、レイヤーの全バイトと
    //! ダブの数・変わったかが一致することを確かめる。

    use glam::DVec2;
    use pigmentra_core::brush::rows::*;
    use pigmentra_core::math::simd::forced;
    use pigmentra_core::Rgba8;
    use pigmentra_core::TileCoord;
    use pigmentra_core::{
        builtin_tip, Channel, ColorMix, Document, DualBrush, DualBrushMode, LayerLocks, MixBlur,
        MixMode, MixSpace, PaperTexture, SelectionMask, TextureMode,
    };
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use {core::arch::aarch64::*, pigmentra_core::math::simd::Neonx4};
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use {
        core::arch::x86_64::*,
        pigmentra_core::math::simd::{Avx2x8, Sse41x4},
    };
    #[allow(unused_imports)]
    use {
        pigmentra_core::blend::lanes::NORMAL,
        pigmentra_core::blend::{blend_block, fade_block},
        pigmentra_core::brush::rows::color::apply_color_range,
        pigmentra_core::brush::rows::effect::{apply_effect_range, BLUR, CLONE, SMUDGE},
        pigmentra_core::brush::*,
        pigmentra_core::math::simd::{self, clamp01_32, to_byte32, Lanes32, Level, Scalar1},
    };

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        }
        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[self.below(items.len() as u64) as usize]
        }
        fn chance(&mut self, p: f64) -> bool {
            self.unit() < p
        }
        fn channel(&mut self) -> u8 {
            let r = self.next();
            match r & 7 {
                0 => 0,
                1 => 255,
                _ => (r >> 8) as u8,
            }
        }
        fn alpha(&mut self) -> u8 {
            let r = self.next();
            match r & 7 {
                0 | 1 => 0,
                2 | 3 => 255,
                _ => (r >> 8) as u8,
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Ground {
        Empty,
        Uniform,
        Noise,
        Opaque,
    }

    /// 1 つの事例の入力。
    struct Case {
        brush: Brush,
        size: (u32, u32),
        tile: u32,
        ground: Ground,
        points: Vec<(f64, f64, f64)>,
        selection: bool,
        locked: bool,
        parallel: bool,
        /// ストロークの予算を小さくして、途中で断られるようにする。
        tight_budget: bool,
        seed: u64,
    }

    /// 最後に引く項目（前の項目の乱数の列を変えない）: アンチエイリアスの段、比較暗・質感の回転・筆先の並びの繰り返し方法と反転のしかた。
    fn draw_late_options(case: &mut Case, r: &mut Rng) {
        case.brush.base.anti_alias = r.pick(&AntiAlias::ALL);
        case.brush.tip.darken_overlap = r.chance(0.3);
        if let Some(t) = case.brush.texture.as_mut() {
            if r.chance(0.4) {
                t.angle = r.pick(&[30.0, 90.0, 143.0, -20.0]);
            }
        }
        if r.chance(0.25) {
            case.brush.tip.images = ["grain", "dots", "rim"]
                .iter()
                .filter_map(|n| builtin_tip(n))
                .collect();
            case.brush.tip.selection = r.pick(&[
                pigmentra_core::TipSelection::Random,
                pigmentra_core::TipSelection::Sequential,
                pigmentra_core::TipSelection::PingPong,
                pigmentra_core::TipSelection::Hold,
                pigmentra_core::TipSelection::Once,
                pigmentra_core::TipSelection::Shuffle,
            ]);
            let rule = |r: &mut Rng| {
                r.pick(&[
                    pigmentra_core::FlipRule::Off,
                    pigmentra_core::FlipRule::On,
                    pigmentra_core::FlipRule::Random,
                    pigmentra_core::FlipRule::OnFold,
                ])
            };
            case.brush.tip.flip_x = rule(r);
            case.brush.tip.flip_y = rule(r);
        }
    }

    fn random_case(seed: u64) -> Case {
        let mut r = Rng(seed.wrapping_mul(0x2545F4914F6CDD1D) | 1);
        // 300 は行が STACK_ROW（256）より長いタイル（置き場がヒープの道）
        let tile = r.pick(&[8u32, 16, 24, 32, 37, 64, 300]);
        let size = (r.pick(&[40u32, 77, 96, 330]), r.pick(&[33u32, 64, 90]));
        let radius = r.pick(&[0.6, 1.0, 2.5, 5.0, 9.0, 17.0, 31.0]);
        let mut b = Brush::simple(
            BrushSettings {
                radius,
                hardness: r.pick(&[0.0, 0.25, 0.8, 1.0]),
                spacing: r.pick(&[0.05, 0.15, 0.5, 1.0]),
                opacity: r.pick(&[1.0, 0.6, 0.3]),
                flow: r.pick(&[1.0, 0.5, 0.1]),
                color: Rgba8::new(
                    r.channel(),
                    r.channel(),
                    r.channel(),
                    r.pick(&[255, 255, 200, 90]),
                ),
                erase: r.chance(0.2),
                anti_alias: AntiAlias::None,
            },
            pigmentra_core::PressureSwitches {
                size: r.chance(0.5),
                opacity: r.chance(0.5),
                flow: r.chance(0.5),
            },
        );
        b.seed = r.next() as i32;
        if r.chance(0.4) {
            b.tip.angle = r.pick(&[0.0, 30.0, 90.0, 200.0]);
            b.tip.roundness = r.pick(&[1.0, 0.5, 0.2]);
            b.tip.follow_direction = r.chance(0.5);
        }
        if r.chance(0.35) {
            b.tip.image = builtin_tip(r.pick(&[
                "grain",
                "charcoal",
                "bristles",
                "dots",
                "rim",
                "rounded-square",
            ]));
            let flip = |on: bool| {
                if on {
                    pigmentra_core::FlipRule::On
                } else {
                    pigmentra_core::FlipRule::Off
                }
            };
            b.tip.flip_x = flip(r.chance(0.3));
            b.tip.flip_y = flip(r.chance(0.3));
        }
        if r.chance(0.3) {
            b.jitter.size = 0.3;
            b.jitter.angle = 0.4;
            b.jitter.roundness = 0.3;
            b.jitter.scatter = 0.3;
            b.jitter.opacity = 0.2;
            b.jitter.flow = 0.2;
            b.jitter.count = r.pick(&[1u32, 2, 3]);
        }
        if r.chance(0.3) {
            b.texture = Some(PaperTexture {
                scale: r.pick(&[1.0, 2.0, 0.7]),
                mode: if r.chance(0.8) {
                    TextureMode::Multiply
                } else {
                    TextureMode::Darken
                },
                ..PaperTexture::new(builtin_tip("grain").unwrap(), r.pick(&[0.3, 0.6, 1.0]))
            });
        }
        if r.chance(0.25) {
            b.dual = Some(DualBrush {
                radius: (radius / 3.0).max(0.6),
                spacing: 0.3,
                scatter: 0.4,
                count: 2,
                hardness: 0.4,
                angle: r.pick(&[0.0, 30.0, 100.0]),
                roundness: r.pick(&[1.0, 0.5]),
                tip: if r.chance(0.4) {
                    builtin_tip(r.pick(&["grain", "bristles", "rim"]))
                } else {
                    None
                },
                mode: r.pick(&[
                    DualBrushMode::Multiply,
                    DualBrushMode::Darken,
                    DualBrushMode::Overlay,
                ]),
                ..DualBrush::default()
            });
        }
        // 効果のブラシ（塗らず、読み元の枠から読んだ色を混ぜる）。消しゴムとは組まない
        if r.chance(0.3) {
            b.base.erase = false;
            b.effect = match r.below(3) {
                0 => BrushEffect::Blur {
                    radius: r.pick(&[1u32, 2, 3, 5]),
                },
                1 => BrushEffect::Smudge {
                    strength: r.pick(&[0.2, 0.5, 1.0]),
                },
                _ => BrushEffect::Clone {
                    offset: DVec2::new(r.pick(&[-9.0, 0.0, 6.5, 14.25]), r.pick(&[-7.0, 3.0, 0.5])),
                },
            };
        }
        // 画素ごとの色: ダブごとの色の変化、色の混ぜ（混ぜる・伸ばす）。消しゴム・効果のブラシとは組まない
        if b.effect.is_paint() && !b.base.erase {
            if r.chance(0.2) {
                b.color.hue = 0.3;
                b.color.brightness = 0.2;
                b.color.per_tip = true;
            }
            if r.chance(0.3) {
                b.mix = ColorMix {
                    mode: if r.chance(0.5) {
                        MixMode::Mix
                    } else {
                        MixMode::Smear
                    },
                    paint: r.pick(&[0.0, 0.3, 0.5, 1.0]),
                    density: r.pick(&[1.0, 0.7]),
                    stretch: r.pick(&[0.0, 0.5, 1.0]),
                    ..ColorMix::default()
                };
                // 下地混色の拡張: 重ねる・知覚的な混ぜ（輝度の補正 0〜4）・にじむ強さの固定値・筆の初めの絵の具の量
                if r.chance(0.5) {
                    if r.chance(0.3) {
                        b.mix.mode = MixMode::Layer;
                    }
                    if r.chance(0.5) {
                        b.mix.space = MixSpace::Perceptual;
                        b.mix.correction = r.pick(&[0u8, 1, 2, 3, 4]);
                    }
                    if r.chance(0.4) {
                        b.mix.blur = MixBlur::Fixed(r.pick(&[0.0, 1.0, 2.5, 5.0, 8.0]));
                    }
                    if r.chance(0.4) {
                        b.mix.load = r.pick(&[0.0, 0.25, 0.6]);
                    }
                }
            }
        }
        if r.chance(0.15) {
            b.assist.taper_in = 5.0;
            b.assist.taper_out = 8.0;
        }
        let n = 3 + r.below(8) as usize;
        let mut points = Vec::new();
        for _ in 0..n {
            points.push((
                r.unit() * (size.0 as f64 + 20.0) - 10.0,
                r.unit() * (size.1 as f64 + 20.0) - 10.0,
                r.unit(),
            ));
        }
        let mut case = Case {
            brush: b,
            size,
            tile,
            ground: r.pick(&[
                Ground::Empty,
                Ground::Uniform,
                Ground::Noise,
                Ground::Opaque,
            ]),
            points,
            selection: r.chance(0.2),
            locked: r.chance(0.15),
            parallel: r.chance(0.25),
            tight_budget: r.chance(0.1),
            seed,
        };
        draw_late_options(&mut case, &mut r);
        case
    }

    /// レイヤーの全バイト、ダブの数、画素が変わったか、取り消して元に戻ったか。
    #[derive(Debug, PartialEq)]
    struct Outcome {
        pixels: Vec<u8>,
        stamps: u64,
        changed: bool,
        restored: bool,
        /// 予算などで断られたときの理由（断られたストロークは取り消されて、レイヤーは元のまま）。
        refused: Option<String>,
        /// 同じ点の列を描いて取り消したあとに、レイヤーが元のままか。
        cancel_restored: bool,
    }

    fn run(case: &Case) -> Option<Outcome> {
        let mut doc = Document::with_tile_size(case.size.0, case.size.1, case.tile).unwrap();
        let layer = doc.add_layer("a").unwrap();
        let ts = case.tile as usize;
        let mut rng = Rng(case.seed ^ 0xABCDEF);
        for ty in 0..case.size.1.div_ceil(case.tile) {
            for tx in 0..case.size.0.div_ceil(case.tile) {
                let mut bytes = vec![0u8; ts * ts * 4];
                for (i, p) in bytes.chunks_exact_mut(4).enumerate() {
                    let (x, y) = (
                        tx * case.tile + (i % ts) as u32,
                        ty * case.tile + (i / ts) as u32,
                    );
                    if x >= case.size.0 || y >= case.size.1 {
                        continue;
                    }
                    let px = match case.ground {
                        Ground::Empty => [0, 0, 0, 0],
                        Ground::Uniform => [40, 120, 200, 255],
                        Ground::Noise => [rng.channel(), rng.channel(), rng.channel(), rng.alpha()],
                        Ground::Opaque => [rng.channel(), rng.channel(), rng.channel(), 255],
                    };
                    p.copy_from_slice(&px);
                }
                if !matches!(case.ground, Ground::Empty) {
                    doc.import_tile(layer, Channel::Color, TileCoord::new(tx, ty), &bytes)
                        .unwrap();
                }
            }
        }
        doc.clear_history().unwrap();
        if case.selection {
            let (w, h) = (case.size.0 as f64, case.size.1 as f64);
            let mask = SelectionMask::ellipse(&doc, w / 2.0, h / 2.0, w * 0.4, h * 0.35).unwrap();
            doc.set_selection(Some(mask)).unwrap();
        }
        if case.locked {
            doc.set_layer_locks(layer, LayerLocks::TRANSPARENCY)
                .unwrap();
        }
        doc.set_stroke_budget_bytes(if case.tight_budget { 40_000 } else { 256 << 20 })
            .unwrap();
        let read = |doc: &Document| {
            doc.layers()[0].surface(Channel::Color).map_or_else(
                || vec![0; (case.size.0 * case.size.1 * 4) as usize],
                |s| s.to_canvas_bytes(),
            )
        };
        let before = read(&doc);
        let old = set_parallel_dab_pixels(if case.parallel {
            1
        } else {
            PARALLEL_DAB_PIXELS
        });
        // 同じ点の列を 1 つのストロークとして描く。断られたら（予算など）理由を返す。断られたストロークは文書が取り消している
        let draw = |doc: &mut Document,
                    finish: bool|
         -> Result<Option<pigmentra_core::StrokeResult>, String> {
            let mut stroke = doc
                .begin_brush_stroke(layer, &case.brush)
                .map_err(|e| format!("{e:?}"))?;
            let mut time = 0.0;
            for &(x, y, p) in &case.points {
                time += 0.01;
                let sample = BrushSample::new(x, y, p, time, DVec2::ZERO).unwrap();
                stroke
                    .add_sample(doc, sample)
                    .map_err(|e| format!("{e:?}"))?;
            }
            if finish {
                Ok(Some(doc.end_stroke(stroke).map_err(|e| format!("{e:?}"))?))
            } else {
                doc.cancel_stroke(stroke);
                Ok(None)
            }
        };
        // 透明部分のロックのレイヤーへの消しゴムなど、始められない組はどの道でも同じく断られる
        if doc.begin_brush_stroke(layer, &case.brush).is_err() {
            set_parallel_dab_pixels(old);
            return None;
        }
        doc.cancel_active_stroke();
        let outcome = match draw(&mut doc, true) {
            Ok(result) => {
                let result = result.expect("確定した");
                let pixels = read(&doc);
                if result.changed {
                    doc.undo().unwrap();
                }
                let restored = read(&doc) == before;
                // 取り消しも同じく元へ戻る
                let _ = draw(&mut doc, false);
                let cancel_restored = read(&doc) == before;
                Outcome {
                    pixels,
                    stamps: result.stamps,
                    changed: result.changed,
                    restored,
                    refused: None,
                    cancel_restored,
                }
            }
            Err(reason) => {
                let pixels = read(&doc);
                Outcome {
                    restored: pixels == before,
                    cancel_restored: true,
                    pixels,
                    stamps: 0,
                    changed: false,
                    refused: Some(reason),
                }
            }
        };
        set_parallel_dab_pixels(old);
        Some(outcome)
    }

    /// 行の核を使わず画素ごとの式で描く間だけ f を走らせる。
    fn per_pixel<R>(f: impl FnOnce() -> R) -> R {
        use std::sync::atomic::Ordering;
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                PER_PIXEL.store(false, Ordering::Relaxed);
            }
        }
        PER_PIXEL.store(true, Ordering::Relaxed);
        let _reset = Reset;
        f()
    }

    #[test]
    fn every_level_paints_the_same_bytes_as_the_per_pixel_formula() {
        let levels = forced::supported();
        let mut checked = 0;
        let mut refusals = 0;
        for seed in 0..300 {
            let case = random_case(seed);
            let reference = forced::with_level(Level::Scalar, || per_pixel(|| run(&case)));
            let Some(reference) = reference else {
                for &level in &levels {
                    assert!(
                        forced::with_level(level, || run(&case)).is_none(),
                        "{level:?} seed {seed}"
                    );
                }
                continue;
            };
            assert!(
                reference.restored && reference.cancel_restored,
                "取り消しで戻る seed {seed}"
            );
            refusals += usize::from(reference.refused.is_some());
            for &level in &levels {
                let got =
                    forced::with_level(level, || run(&case)).expect("同じ入力は同じく始められる");
                assert_eq!(got.stamps, reference.stamps, "{level:?} seed {seed}");
                assert_eq!(got.changed, reference.changed, "{level:?} seed {seed}");
                assert_eq!(got.refused, reference.refused, "{level:?} seed {seed}");
                assert!(got.restored && got.cancel_restored, "{level:?} seed {seed}");
                if got.pixels != reference.pixels {
                    let at = got
                        .pixels
                        .iter()
                        .zip(&reference.pixels)
                        .position(|(a, b)| a != b)
                        .unwrap();
                    panic!(
                        "{level:?} seed {seed}: 画素 ({}, {}) チャンネル {} で {} ≠ {}",
                        (at / 4) as u32 % case.size.0,
                        (at / 4) as u32 / case.size.0,
                        at % 4,
                        got.pixels[at],
                        reference.pixels[at]
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 0 || levels == [Level::Scalar]);
        assert!(refusals > 0, "予算で断られる事例も通る");
    }

    /// 縁のアンチエイリアスの段ごとに、硬い丸・細い線・1 画素より小さいダブ・回して潰した丸・小さな画像の筆先・デュアルの丸を、どの道でも
    /// 画素ごとの式と同じバイトで描く（乱数の事例とは別に、段のある形を必ず通す）。
    #[test]
    fn anti_aliased_shapes_paint_the_same_bytes_on_every_level() {
        let levels = forced::supported();
        let shapes: Vec<Brush> = {
            let base = |radius: f64, hardness: f64| {
                Brush::from(BrushSettings {
                    radius,
                    hardness,
                    spacing: 0.2,
                    color: Rgba8::new(200, 30, 60, 255),
                    ..BrushSettings::default()
                })
            };
            let mut ellipse = base(9.0, 1.0);
            ellipse.tip.roundness = 0.2;
            ellipse.tip.angle = 37.0;
            let mut thin = base(4.0, 1.0);
            thin.tip.roundness = 0.05;
            thin.tip.angle = 120.0;
            let mut tip = base(0.4, 1.0);
            tip.tip.image = builtin_tip("rounded-square");
            let mut dual = base(7.0, 0.9);
            dual.dual = Some(DualBrush {
                radius: 1.2,
                hardness: 1.0,
                roundness: 0.5,
                angle: 20.0,
                ..DualBrush::default()
            });
            let needle = |radius: f64, roundness: f64, angle: f64| {
                let mut b = base(radius, 1.0);
                b.tip.roundness = roundness;
                b.tip.angle = angle;
                b
            };
            vec![
                base(6.0, 1.0),
                base(1.3, 0.95),
                base(0.3, 1.0),
                ellipse,
                thin,
                tip,
                dual,
                needle(6.0, 0.05, 15.0),
                needle(3.0, 0.1, 45.0),
                needle(12.0, 0.04, 70.0),
            ]
        };
        for (i, shape) in shapes.into_iter().enumerate() {
            for level in AntiAlias::ALL {
                let mut brush = shape.clone();
                brush.base.anti_alias = level;
                let case = Case {
                    brush,
                    size: (77, 64),
                    tile: 16,
                    ground: Ground::Noise,
                    points: vec![
                        (5.3, 7.1, 0.3),
                        (40.7, 33.2, 1.0),
                        (70.25, 12.5, 0.6),
                        (30.0, 58.0, 0.1),
                    ],
                    selection: false,
                    locked: false,
                    parallel: i % 2 == 0,
                    tight_budget: false,
                    seed: i as u64,
                };
                let reference = forced::with_level(Level::Scalar, || per_pixel(|| run(&case)))
                    .expect("始められる");
                assert!(reference.changed, "{i} {level:?}");
                for &l in &levels {
                    let got = forced::with_level(l, || run(&case)).expect("始められる");
                    assert_eq!(got.pixels, reference.pixels, "形 {i} {level:?} 道 {l:?}");
                }
            }
        }
    }

    /// 道を固定する別のスレッドが、ストロークの途中で道を切り替えても落ちない（判断と実行で道を別々に読むと、その間にスカラーの道へ
    /// 変わって、行の核の入口が使えない道に当たる）。固定を切り替えるのは試験だけだが、ほかの試験のストロークと並んで走るので起こりうる。
    #[test]
    fn a_level_switched_by_another_thread_does_not_break_a_stroke() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let levels = forced::supported();
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    for &level in &levels {
                        forced::with_level(level, std::thread::yield_now);
                    }
                }
            });
            let _stop = Stop(&stop);
            for seed in 0..60 {
                let _ = run(&random_case(seed));
            }
        });
    }

    /// 整数の値のレーンを添字にする変換（`Slice32::to_i32`）は、どの道でも `truncate_i32`（x86_64 の `cvttps2dq` と同じ）と同じ値になる。
    /// 範囲の外・NaN・無限大は `i32::MIN`、範囲の中は 0 へ切り捨て（NEON の `vcvtq_s32_f32` は範囲の外を飽和、NaN を 0 にするので、
    /// 揃え直してあることの確かめ）。
    #[test]
    fn to_i32_follows_the_truncating_conversion_on_every_level() {
        use pigmentra_core::math::simd::on_each_level32;
        unsafe fn check<V: Slice32>() {
            let values = [
                0.0f32,
                -0.0,
                0.5,
                -0.5,
                1.9999,
                -1.9999,
                255.5,
                -255.5,
                8_388_607.5,
                -8_388_607.5,
                2_147_483_520.0,
                2_147_483_648.0,
                -2_147_483_648.0,
                -2_147_483_904.0,
                1e30,
                -1e30,
                f32::MAX,
                f32::MIN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NAN,
                f32::from_bits(0xFFC0_0000),
                f32::from_bits(0x7F80_0001),
                f32::MIN_POSITIVE,
            ];
            for start in 0..values.len() {
                let v = V::from_fn(|k| values[(start + k) % values.len()]);
                let mut out = [0x5A5A_5A5Ai32; 8];
                V::to_i32(v, &mut out);
                for k in 0..V::N {
                    let x = values[(start + k) % values.len()];
                    assert_eq!(out[k], truncate_i32(x), "{x}");
                }
                assert!(
                    out[V::N..].iter().all(|&o| o == 0x5A5A_5A5A),
                    "先頭の N 個より後ろは書かない"
                );
            }
        }
        on_each_level32!(check);
    }

    /// 大きな有限の角度（`f64::MAX` など）は、360 度で割った余りの角度と同じ読みになり、NaN を返さない（行の核の `Grain` も、画素ごとの `grain_at` も）。
    #[test]
    fn a_huge_finite_texture_angle_reads_like_its_remainder_of_a_full_turn() {
        let image = builtin_tip("grain").expect("grain");
        for angle in [f64::MAX, -f64::MAX, 1e300, 360.0 * 7.0 + 143.0] {
            let remainder = angle % 360.0;
            let (mut huge, mut small) = (
                PaperTexture::new(image.clone(), 1.0),
                PaperTexture::new(image.clone(), 1.0),
            );
            (huge.angle, small.angle) = (angle, remainder);
            for (x, y) in [(3.5, 4.5), (40.5, 17.5), (100.5, 99.5)] {
                let got = huge.grain_at(x, y);
                assert!(got.is_finite(), "{angle}: {got}");
                assert_eq!(got, small.grain_at(x, y), "{angle}");
            }
            let (a, b) = (Grain::new(&huge, 5), Grain::new(&small, 5));
            for px in [0, 7, 63, 200] {
                let got = grain_one(&a, px);
                assert!(got.is_finite(), "{angle}: {got}");
                assert_eq!(got.to_bits(), grain_one(&b, px).to_bits(), "{angle}: {px}");
            }
        }
    }

    /// リボンの帯（範囲・画像の位置・横の端を延ばす読み）を、まっすぐな線・曲がった線・反転・潰し・複数の筆先・アンチエイリアスで、どの道でも
    /// 画素ごとの式と同じバイトで描く。
    #[test]
    fn ribbon_cuts_paint_the_same_bytes_on_every_level() {
        let levels = forced::supported();
        let base = |radius: f64| {
            let mut b = Brush::from(BrushSettings {
                radius,
                hardness: 1.0,
                spacing: 0.15,
                color: Rgba8::new(30, 90, 200, 255),
                ..BrushSettings::default()
            });
            b.tip.ribbon = true;
            b.tip.images = ["grain", "dots", "rim"]
                .iter()
                .filter_map(|n| builtin_tip(n))
                .collect();
            b.tip.selection = pigmentra_core::TipSelection::PingPong;
            b
        };
        let mut flipped = base(7.0);
        flipped.tip.flip_x = pigmentra_core::FlipRule::OnFold;
        flipped.tip.flip_y = pigmentra_core::FlipRule::On;
        flipped.tip.roundness = 0.6;
        let mut single = base(12.0);
        single.tip.images.clear();
        single.tip.image = builtin_tip("charcoal");
        let mut tiny = base(1.5);
        tiny.base.anti_alias = AntiAlias::ALL[AntiAlias::ALL.len() - 1];
        let mut soft = base(9.0);
        soft.base.flow = 0.4;
        soft.base.opacity = 0.7;
        for (i, brush) in [base(5.0), flipped, single, tiny, soft]
            .into_iter()
            .enumerate()
        {
            for points in [
                vec![(4.3, 30.1, 1.0), (72.7, 31.2, 1.0)],
                vec![
                    (5.3, 7.1, 0.3),
                    (40.7, 33.2, 1.0),
                    (70.25, 12.5, 0.6),
                    (30.0, 58.0, 0.1),
                ],
            ] {
                let case = Case {
                    brush: brush.clone(),
                    size: (77, 64),
                    tile: 16,
                    ground: Ground::Noise,
                    points,
                    selection: i == 1,
                    locked: false,
                    parallel: i % 2 == 0,
                    tight_budget: false,
                    seed: i as u64,
                };
                let reference = forced::with_level(Level::Scalar, || per_pixel(|| run(&case)))
                    .expect("始められる");
                assert!(reference.changed, "{i}");
                for &l in &levels {
                    let got = forced::with_level(l, || run(&case)).expect("始められる");
                    assert_eq!(got.pixels, reference.pixels, "リボン {i} 道 {l:?}");
                }
            }
        }
    }
}

mod brush_spray {
    use pigmentra_core::brush::plan::TipRun;
    use pigmentra_core::brush::random::NetRandom;
    use pigmentra_core::brush::spray::*;
    #[allow(unused_imports)]
    use {pigmentra_core::brush::*, std::f64::consts::PI};

    fn pending(direction: f64) -> PendingDab {
        PendingDab {
            x: 100.0,
            y: 50.0,
            pressure: 1.0,
            arc: 0.0,
            direction,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.0,
            speed: 0.0,
        }
    }

    /// 半径 8 の丸いブラシに散布を入れたもの。
    fn sprayed(spray: Spray) -> Brush {
        let mut b = Brush::simple(
            BrushSettings {
                radius: 8.0,
                ..BrushSettings::default()
            },
            PressureSwitches::NONE,
        );
        b.spray = Some(spray);
        b.seed = 3;
        b
    }

    fn pressure_use() -> InputUse {
        InputUse {
            on: true,
            response: InputResponse::new(0.0, vec![]).unwrap(),
        }
    }

    /// 描点を `stamps` 個置いたときの粒子の列（2D の枠。ダブの半径はブラシの半径）。
    fn particles(brush: &Brush, dab: &PendingDab, stamps: usize) -> Vec<(f64, f64, f64, f64)> {
        let mut random = NetRandom::new(brush.seed);
        let mut tips = TipRun::new(brush);
        let frame = SprayFrame::document(brush.base.radius, 0.0);
        let mut out = Vec::new();
        for i in 0..stamps {
            let c = brush.stamp_controls(dab, i as u64, 1.0, None);
            for _ in 0..tips.spray.count(brush, &c) {
                let Some(plan) = brush.next_dab(
                    &c,
                    dab,
                    brush.base.radius * c.size_pressure,
                    0.0,
                    brush.base.radius,
                    &mut random,
                    &mut tips,
                ) else {
                    continue;
                };
                if let Some(p) = tips.spray.place(brush, &c, dab, plan, frame) {
                    out.push((p.x, p.y, p.radius, p.angle));
                }
            }
        }
        out
    }

    fn mean_distance(brush: &Brush) -> f64 {
        let dab = pending(0.0);
        let p = particles(brush, &dab, 400);
        p.iter()
            .map(|(x, y, ..)| (x - dab.x).hypot(y - dab.y))
            .sum::<f64>()
            / p.len() as f64
    }

    #[test]
    fn the_count_follows_the_density_and_its_influence_and_zero_places_nothing() {
        let b = sprayed(Spray {
            density: 7.0,
            ..Spray::default()
        });
        let dab = pending(0.0);
        assert_eq!(particles(&b, &dab, 10).len(), 70);
        let mut half = b.clone();
        half.influences.spray_density.pressure = pressure_use();
        let soft = PendingDab {
            pressure: 0.5,
            ..dab
        };
        // 7 × 0.5 = 3.5 → 4（四捨五入）
        assert_eq!(particles(&half, &soft, 10).len(), 40);
        let none = PendingDab {
            pressure: 0.0,
            ..dab
        };
        assert!(particles(&half, &none, 10).is_empty());
        // 散布の無いブラシは数のゆらぎの数のまま
        let mut plain = b.clone();
        plain.spray = None;
        plain.jitter.count = 3;
        let c = plain.stamp_controls(&dab, 0, 1.0, None);
        assert_eq!(TipRun::new(&plain).spray.count(&plain, &c), 3);
    }

    #[test]
    fn particles_stay_in_the_circle_and_the_bias_pulls_them_in_or_out() {
        for bias in [-1.0, 0.0, 1.0] {
            let b = sprayed(Spray {
                density: 20.0,
                bias,
                ..Spray::default()
            });
            let dab = pending(0.0);
            for (x, y, ..) in particles(&b, &dab, 50) {
                assert!((x - dab.x).hypot(y - dab.y) <= 8.0 + 1e-9, "偏向 {bias}");
            }
        }
        let at = |bias| {
            mean_distance(&sprayed(Spray {
                bias,
                ..Spray::default()
            }))
        };
        let (inner, even, outer) = (at(1.0), at(0.0), at(-1.0));
        // 一様（指数 0.5）の平均は 2R/3、指数 2 は R/3、指数 1/8 は R/9 × 8 = 8R/9
        assert!((even - 8.0 * 2.0 / 3.0).abs() < 0.3, "{even}");
        assert!((inner - 8.0 / 3.0).abs() < 0.3, "{inner}");
        assert!((outer - 8.0 * 8.0 / 9.0).abs() < 0.3, "{outer}");
        assert_eq!(spray_distance(0.25, 0.0), 0.5);
    }

    #[test]
    fn the_particle_size_follows_its_influence_and_the_brush_size_when_linked() {
        let b = sprayed(Spray {
            size: 6.0,
            ..Spray::default()
        });
        let dab = pending(0.0);
        assert!(particles(&b, &dab, 3).iter().all(|p| p.2 == 3.0));
        let mut soft = b.clone();
        soft.influences.spray_size.pressure = pressure_use();
        let half = PendingDab {
            pressure: 0.5,
            ..dab
        };
        assert!(particles(&soft, &half, 3).iter().all(|p| p.2 == 1.5));
        // 連動: 筆圧で半分になったブラシの粒子は半分
        let mut linked = b.clone();
        linked.spray.as_mut().unwrap().link_size = true;
        linked.influences.size.pressure = pressure_use();
        assert!(particles(&linked, &dab, 3).iter().all(|p| p.2 == 3.0));
        assert!(particles(&linked, &half, 3).iter().all(|p| p.2 == 1.5));
        // 連動していなければ、ブラシの大きさが変わっても粒子は同じ
        let mut unlinked = linked.clone();
        unlinked.spray.as_mut().unwrap().link_size = false;
        assert!(particles(&unlinked, &half, 3).iter().all(|p| p.2 == 3.0));
        // 最低 1 ピクセルの下限
        let tiny = sprayed(Spray {
            size: 0.2,
            ..Spray::default()
        });
        let mut random = NetRandom::new(0);
        let mut tips = TipRun::new(&tiny);
        let c = tiny.stamp_controls(&dab, 0, 1.0, None);
        let plan = tiny
            .next_dab(&c, &dab, 8.0, 0.5, 8.0, &mut random, &mut tips)
            .unwrap();
        let p = tips
            .spray
            .place(&tiny, &c, &dab, plan, SprayFrame::document(8.0, 0.5))
            .unwrap();
        assert_eq!(p.radius, 0.5);
    }

    #[test]
    fn a_stamp_with_a_zero_brush_radius_places_no_particles_until_the_radius_returns() {
        let mut b = sprayed(Spray::default());
        b.influences.size.pressure = pressure_use();
        let dab = pending(0.0);
        let none = PendingDab {
            pressure: 0.0,
            ..dab
        };
        assert!(particles(&b, &none, 5).is_empty());
        assert_eq!(particles(&b, &dab, 5).len(), 25);
    }

    #[test]
    fn the_particle_direction_follows_the_choice_and_the_random_strength() {
        let line = 0.7;
        let dab = pending(line);
        let angles = |direction, random_angle| {
            let mut b = sprayed(Spray {
                angle: 30.0,
                direction,
                random_angle,
                ..Spray::default()
            });
            b.tip.angle = 45.0;
            particles(&b, &dab, 4)
        };
        let base = 30f64.to_radians();
        assert!(angles(SprayDirection::None, None)
            .iter()
            .all(|p| p.3 == base));
        assert!(angles(SprayDirection::Line, None)
            .iter()
            .all(|p| (p.3 - base - line).abs() < 1e-12));
        assert!(angles(SprayDirection::Whole, None).iter().all(|p| (p.3
            - base
            - 45f64.to_radians())
        .abs()
            < 1e-12));
        for (x, y, _, a) in angles(SprayDirection::Center, None) {
            let toward = (dab.y - y).atan2(dab.x - x);
            assert!((a - base - toward).abs() < 1e-12);
        }
        let spread = angles(SprayDirection::Line, Some(0.5));
        let turns: Vec<f64> = spread.iter().map(|p| p.3 - base - line).collect();
        assert!(turns.iter().all(|t| t.abs() <= PI * 0.5));
        assert!(turns.iter().any(|t| t.abs() > PI * 0.25), "{turns:?}");
        // ランダムを足しても、最初の粒子の位置は同じ（向きの乱数は粒子の最後に引く）
        let (a, b) = (angles(SprayDirection::Line, None), spread);
        assert_eq!(a.len(), b.len());
        assert!(a
            .iter()
            .zip(&b)
            .take(1)
            .all(|(p, q)| p.0 == q.0 && p.1 == q.1));
    }

    #[test]
    fn the_same_seed_makes_the_same_particles_and_another_seed_others() {
        let b = sprayed(Spray::default());
        let dab = pending(0.0);
        assert_eq!(particles(&b, &dab, 8), particles(&b, &dab, 8));
        let mut other = b.clone();
        other.seed = 4;
        assert_ne!(particles(&b, &dab, 8), particles(&other, &dab, 8));
    }

    #[test]
    fn out_of_range_or_non_finite_values_are_refused() {
        let ok = Spray::default();
        assert!(ok.validate().is_ok());
        for bad in [
            Spray { size: 0.0, ..ok },
            Spray {
                size: MAX_SPRAY_SIZE + 1.0,
                ..ok
            },
            Spray {
                size: f64::NAN,
                ..ok
            },
            Spray { density: 0.5, ..ok },
            Spray {
                density: 101.0,
                ..ok
            },
            Spray { bias: 1.5, ..ok },
            Spray {
                bias: f64::INFINITY,
                ..ok
            },
            Spray { angle: 400.0, ..ok },
            Spray {
                random_angle: Some(1.5),
                ..ok
            },
            Spray {
                random_angle: Some(f64::NAN),
                ..ok
            },
        ] {
            let b = Brush {
                spray: Some(bad),
                ..Brush::default()
            };
            assert!(b.validate().is_err(), "{bad:?}");
        }
    }
}

mod brush_stencil {
    use pigmentra_core::brush::stencil::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        pigmentra_core::math::{require_finite, to_byte},
        pigmentra_core::types::{Channel, ChannelKind, Rgba8},
        pigmentra_core::Reason,
        rayon::prelude::*,
        std::sync::{Arc, OnceLock},
    };

    fn image(w: usize, h: usize, f: impl Fn(usize, usize) -> Rgba8) -> Vec<u8> {
        let mut v = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                v[(y * w + x) * 4..][..4].copy_from_slice(&f(x, y).to_array());
            }
        }
        v
    }

    #[test]
    fn the_mip_budget_counts_the_levels_beyond_the_image() {
        // C# StencilTests: 64² のミップは 32² + 16² + … + 1² = 1365 画素 = 5,460 バイト
        let px = image(64, 64, |x, y| Rgba8::new(x as u8, y as u8, 7, 255));
        assert!(StencilImage::new(64, 64, px.clone(), ImageColorSpace::Srgb, 5459).is_err());
        let s = StencilImage::new(64, 64, px, ImageColorSpace::Srgb, 5460).unwrap();
        assert_eq!(s.mip_bytes(), 5460);
        assert_eq!(s.mips.widths.len(), 7);
    }

    #[test]
    fn auto_reads_a_grey_image_as_a_mask() {
        let grey = Arc::new(
            StencilImage::new(
                4,
                4,
                image(4, 4, |x, y| {
                    let v = (x * 60) as u8;
                    Rgba8::new(v, v, v, (y * 80) as u8)
                }),
                ImageColorSpace::Srgb,
                u64::MAX,
            )
            .unwrap(),
        );
        let colour = Arc::new(
            StencilImage::new(
                4,
                4,
                image(4, 4, |x, y| {
                    if x == 3 && y == 3 {
                        Rgba8::new(10, 11, 10, 255)
                    } else {
                        Rgba8::new(255, 255, 255, 255)
                    }
                }),
                ImageColorSpace::Srgb,
                u64::MAX,
            )
            .unwrap(),
        );
        assert!(grey.is_grey());
        assert!(!colour.is_grey(), "色の付いた画素 1 つで十分");
        let mode = |i: &Arc<StencilImage>, m| {
            BrushStencil::new(i.clone(), m, StencilTiling::None, false, None, &[]).mode()
        };
        assert_eq!(mode(&grey, StencilMode::Auto), StencilMode::Mask);
        assert_eq!(mode(&colour, StencilMode::Auto), StencilMode::Color);
        assert_eq!(
            mode(&grey, StencilMode::Color),
            StencilMode::Color,
            "選んだモードは保つ"
        );
    }

    #[test]
    fn points_and_mappings_refuse_bad_values() {
        assert!(StencilMapping::new(f64::NAN, 0.0, 0.0, 0.0, 1.0, 0.0).is_err());
        assert!(StencilPoint::new(f64::INFINITY, 0.0, 1.0).is_err());
        assert!(StencilPoint::new(0.0, 0.0, -1.0).is_err());
        assert_eq!(StencilMapping::translation(2.0, 3.0).map(0, 0), (2.5, 3.5));
        assert!(
            (StencilMapping::new(0.6, 0.0, 0.0, 0.8, 0.5, 0.0)
                .unwrap()
                .footprint()
                - 1.0)
                .abs()
                < 1e-12
        );
        assert_eq!(linear_to_srgb(0), 0);
        assert_eq!(linear_to_srgb(255), 255);
        assert_eq!(luminance(77, 77, 77), 77);
    }
}

mod brush_tip {
    use pigmentra_core::brush::tip::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::random::NetRandom,
        pigmentra_core::error::CoreError,
        pigmentra_core::math::{clamp01, to_byte},
        pigmentra_core::Reason,
        std::collections::HashMap,
        std::sync::{Arc, OnceLock},
    };

    #[test]
    fn tips_validate_their_input() {
        // C# BrushTests.BrushTipsValidateTheirInput
        assert!(BrushTip::new("a", 0, 4, vec![]).is_err());
        assert!(BrushTip::new("a", 2049, 1, vec![0; 2049]).is_err());
        assert!(BrushTip::new("a", 2, 2, vec![0; 3]).is_err());
        let t = BrushTip::new("a", 2, 1, vec![0, 255]).unwrap();
        assert_eq!(t.at(1, 0), 255);
    }

    #[test]
    fn sampling_is_bilinear_and_zero_outside() {
        let t = BrushTip::new("a", 2, 1, vec![0, 255]).unwrap();
        assert_eq!(t.sample(-0.01, 0.5), 0.0);
        assert_eq!(t.sample(0.75, 0.5), 1.0); // 画素 1 の中心は (0.75, 0.5)
        assert_eq!(t.sample(0.5, 0.5), 0.5); // 2 つの画素の中ほど
        assert_eq!(t.sample(0.75, 0.25), 0.75); // 行の中心から 1/4 だけ下（下の外は 0）
        assert_eq!(t.sample_tiled(1.5, 0.5), 1.0);
        assert_eq!(t.sample_tiled(3.5, 0.5), 1.0); // 繰り返す
        assert_eq!(t.sample_tiled(1.0, 0.5), 0.5);
    }

    #[test]
    fn every_builtin_tip_exists() {
        for id in BUILTIN_TIPS {
            let t = builtin_tip(id).unwrap();
            assert_eq!(t.name(), id);
            assert!(t.alpha().iter().any(|&a| a > 0), "{id}");
        }
        assert!(builtin_tip("nope").is_none());
    }
}

mod brush_water_edge {
    use glam::DVec2;
    use pigmentra_core::brush::water_edge::*;
    use pigmentra_core::math::simd::{forced, Level};
    use pigmentra_core::{Brush, BrushSettings, Document, PressureSwitches};
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::rows,
        pigmentra_core::brush::{
            worth_parallel, BrushStencil, Selected, StencilMode, StrokeState, StrokeTile,
        },
        pigmentra_core::error::CoreError,
        pigmentra_core::math::require_finite,
        pigmentra_core::selection::SelectionMask,
        pigmentra_core::surface::{LiveTile, Surface},
        pigmentra_core::types::{ChannelKind, Rgba8, TileCoord},
        pigmentra_core::Reason,
        rayon::prelude::*,
        std::collections::HashMap,
    };

    /// 道を固定して、水彩境界のブラシの線を描く（行の核の道・画素ごとの式の両方を通るブラシ）。
    fn stroke_on(level: Level, b: &Brush) -> Vec<u8> {
        forced::with_level(level, || {
            let mut d = Document::with_tile_size(120, 80, 32).unwrap();
            let l = d.add_layer("L").unwrap();
            let mut s = d.begin_brush_stroke(l, b).unwrap();
            for (x, y) in [(12.0, 20.0), (60.0, 55.5), (108.25, 30.0)] {
                s.add_point(&mut d, x, y, 1.0, DVec2::ZERO).unwrap();
            }
            d.end_stroke(s).unwrap();
            d.composite(d.bounds()).unwrap()
        })
    }

    #[test]
    fn every_level_paints_the_same_edge() {
        let levels = forced::supported();
        for (hardness, tip_colors, after_stroke) in
            [(1.0, false, false), (0.3, false, true), (0.6, true, false)]
        {
            let mut b = Brush::simple(
                BrushSettings {
                    radius: 10.0,
                    hardness,
                    spacing: 0.1,
                    opacity: 0.8,
                    color: pigmentra_core::Rgba8::new(40, 100, 200, 255),
                    ..BrushSettings::default()
                },
                PressureSwitches::NONE,
            );
            if tip_colors {
                b.color.hue = 0.2;
                b.color.per_tip = true;
            }
            b.water_edge = Some(WaterEdge {
                width: 5.0,
                opacity: 0.3,
                darkness: 0.7,
                after_stroke,
                blur: if after_stroke { 1.5 } else { 0.0 },
            });
            let reference = stroke_on(Level::Scalar, &b);
            assert!(reference.chunks_exact(4).any(|p| p[3] > 0));
            for &level in &levels {
                assert_eq!(stroke_on(level, &b), reference, "{level:?}");
            }
        }
    }

    fn brute(cover: &[f32], ww: usize, wh: usize, cap2: u32) -> Vec<u32> {
        let mut out = vec![cap2; ww * wh];
        for y in 0..wh {
            for x in 0..ww {
                for qy in 0..wh {
                    for qx in 0..ww {
                        if cover[qy * ww + qx] <= 0.0 {
                            let dx = x.abs_diff(qx) as u32;
                            let dy = y.abs_diff(qy) as u32;
                            let d = dx * dx + dy * dy;
                            if d < out[y * ww + x] {
                                out[y * ww + x] = d;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn a_scale_found_after_the_first_dabs_redoes_their_edge() {
        // 3D で中心のテクセルの画面の大きさが分からないダブが先に来ると、縁は係数 1 で付く。後で係数が決まったら、塗った所全部を
        // その係数で計算し直す（係数 2 は、幅 2 倍のブラシを初めから描いたのと同じバイト）
        let brush = |width: f64| {
            let mut b = Brush::simple(
                BrushSettings {
                    radius: 8.0,
                    hardness: 0.8,
                    spacing: 0.1,
                    color: pigmentra_core::Rgba8::new(40, 100, 200, 255),
                    ..BrushSettings::default()
                },
                PressureSwitches::NONE,
            );
            b.water_edge = Some(WaterEdge {
                width,
                opacity: 0.3,
                darkness: 0.7,
                after_stroke: false,
                blur: 0.0,
            });
            b
        };
        let draw = |b: &Brush, scale_after_first: Option<f64>| {
            let mut d = Document::with_tile_size(120, 80, 32).unwrap();
            let l = d.add_layer("L").unwrap();
            let mut s = d.begin_brush_stroke(l, b).unwrap();
            for (i, (x, y)) in [(12.0, 20.0), (40.0, 30.0), (60.0, 55.5), (108.25, 30.0)]
                .into_iter()
                .enumerate()
            {
                s.add_point(&mut d, x, y, 1.0, DVec2::ZERO).unwrap();
                if i == 1 {
                    if let Some(k) = scale_after_first {
                        s.set_water_edge_scale(&mut d, k).unwrap();
                    }
                }
            }
            d.end_stroke(s).unwrap();
            d.composite(d.bounds()).unwrap()
        };
        let wide = draw(&brush(6.0), None);
        assert_ne!(draw(&brush(3.0), None), wide);
        assert_eq!(draw(&brush(3.0), Some(2.0)), wide);
    }

    #[test]
    fn distances_match_a_brute_force_search() {
        let (ww, wh) = (23usize, 17usize);
        let mut cover = vec![1.0f32; ww * wh];
        // 外の画素を散らす（決まった並び）
        for (i, c) in cover.iter_mut().enumerate() {
            if (i * 37 + i / 5) % 29 == 0 {
                *c = 0.0;
            }
        }
        // 上下の行を読む形（8 まで）と、下側の包絡（9 から）の両方
        for reach in [1, 3, 6, 8, 9, 13, 40] {
            let cap2 = ((reach + 1) * (reach + 1)) as u32;
            assert_eq!(
                squared_distances(&cover, ww, wh, reach),
                brute(&cover, ww, wh, cap2),
                "{reach}"
            );
        }
        // 外の無い箱は、どこも届く距離の外
        let full = vec![0.5f32; 9];
        assert!(squared_distances(&full, 3, 3, 2).iter().all(|&d| d == 9));
    }

    #[test]
    fn the_band_shape_is_monotone_and_ends_at_one() {
        assert_eq!(shape(0.0), 0.0);
        assert_eq!(shape(1.0), 1.0);
        let mut last = 0.0;
        for i in 1..=100 {
            let s = shape(i as f32 / 100.0);
            assert!(s > last);
            last = s;
        }
    }

    #[test]
    fn the_box_blur_keeps_a_flat_field_and_spreads_a_step() {
        let (w, h) = (9usize, 5usize);
        let mut flat = vec![0.7f32; w * h];
        blur_box(&mut flat, w, h, 2.5);
        assert!(flat.iter().all(|&v| (v - 0.7).abs() < 1e-6));
        let mut step: Vec<f32> = (0..w * h)
            .map(|i| if i % w < 4 { 1.0 } else { 0.0 })
            .collect();
        blur_box(&mut step, w, h, 1.0);
        assert!(step[3] < 1.0 && step[4] > 0.0, "{step:?}");
    }

    #[test]
    fn ranges_are_checked() {
        assert!(WaterEdge::default().validate().is_ok());
        for bad in [
            WaterEdge {
                width: 0.05,
                ..WaterEdge::default()
            },
            WaterEdge {
                width: 20.5,
                ..WaterEdge::default()
            },
            WaterEdge {
                opacity: 1.5,
                ..WaterEdge::default()
            },
            WaterEdge {
                darkness: -0.1,
                ..WaterEdge::default()
            },
            WaterEdge {
                blur: 21.0,
                ..WaterEdge::default()
            },
        ] {
            assert_eq!(
                bad.validate(),
                Err(CoreError::InvalidArgument(Reason::WaterEdgeRange))
            );
        }
        assert_eq!(
            WaterEdge {
                width: f64::NAN,
                ..WaterEdge::default()
            }
            .validate(),
            Err(CoreError::InvalidArgument(Reason::WaterEdge))
        );
    }

    #[test]
    fn a_post_corrected_stroke_gets_its_edge_from_the_redrawn_line_only() {
        // 後補正の描き直しの後の縁は、整えた入力を初めから描いた線（後補正なし）と同じ画素。揺れた元の線の縁の印は残らない
        // （描いている間に付ける縁も、ドラッグ後に処理の縁とぼかし幅も）
        let wobbly: Vec<pigmentra_core::BrushSample> = (0..=112)
            .map(|i| {
                let y = 48.0 + if (i / 2) % 2 == 0 { 0.6 } else { -0.6 };
                pigmentra_core::BrushSample::new(
                    24.0 + f64::from(i),
                    y,
                    1.0,
                    f64::from(i) / 200.0,
                    DVec2::ZERO,
                )
                .unwrap()
            })
            .collect();
        let draw = |b: &Brush, samples: &[pigmentra_core::BrushSample]| {
            let mut d = Document::with_tile_size(160, 96, 32).unwrap();
            let l = d.add_layer("L").unwrap();
            let mut s = d.begin_brush_stroke(l, b).unwrap();
            for p in samples {
                s.add_sample(&mut d, *p).unwrap();
            }
            d.end_stroke(s).unwrap();
            d.composite(d.bounds()).unwrap()
        };
        for (what, edge) in [
            (
                "描いている間",
                WaterEdge {
                    width: 4.0,
                    opacity: 0.3,
                    darkness: 0.6,
                    after_stroke: false,
                    blur: 0.0,
                },
            ),
            (
                "ドラッグ後",
                WaterEdge {
                    width: 4.0,
                    opacity: 0.3,
                    darkness: 0.6,
                    after_stroke: true,
                    blur: 2.0,
                },
            ),
        ] {
            let mut plain = Brush::simple(
                BrushSettings {
                    radius: 12.0,
                    hardness: 0.7,
                    spacing: 0.1,
                    color: pigmentra_core::Rgba8::new(48, 112, 192, 255),
                    ..BrushSettings::default()
                },
                PressureSwitches::NONE,
            );
            plain.water_edge = Some(edge);
            let mut corrected = plain.clone();
            corrected.assist.post = pigmentra_core::PostCorrection {
                on: true,
                strength: 10.0, // 許し 1 画素 > 揺れ 0.6
                by_speed: false,
                by_view_scale: false,
                ..pigmentra_core::PostCorrection::default()
            };
            // 整えた入力（描き直しが与える列）
            let points: Vec<pigmentra_core::brush::PostPoint> = wobbly
                .iter()
                .map(|s| pigmentra_core::brush::PostPoint {
                    x: s.x,
                    y: s.y,
                    pressure: s.pressure,
                    time: s.time,
                    tilt: s.tilt,
                    rotation: s.rotation,
                })
                .collect();
            let plan = pigmentra_core::brush::correction_plan(
                &points,
                &[],
                corrected.assist.post.tolerance(false),
                None,
            )
            .expect("揺れは許しより小さいので整える");
            let fixed: Vec<pigmentra_core::BrushSample> = plan
                .into_iter()
                .flat_map(|(points, _)| points)
                .map(|p| {
                    pigmentra_core::BrushSample::new(p.x, p.y, p.pressure, p.time, p.tilt).unwrap()
                })
                .collect();
            let raw = draw(&plain, &wobbly);
            let redrawn = draw(&corrected, &wobbly);
            let from_scratch = draw(&plain, &fixed);
            assert_ne!(redrawn, raw, "{what}: 描き直した");
            let differing = redrawn
                .iter()
                .zip(&from_scratch)
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                differing, 0,
                "{what}: 整えた入力を初めから描いた線と違うバイト"
            );
        }
    }
}

mod brush {
    use pigmentra_core::brush::{
        cos_sin, lerp_angle, worth_parallel_for, PARALLEL_DAB_PIXELS, SCALAR_PIXEL_NANOS,
    };
    use std::f64::consts::PI;

    #[test]
    fn the_worker_threshold_follows_the_pixel_cost() {
        let limit = PARALLEL_DAB_PIXELS;
        // 画素ごとの式（30 ナノ秒）の箱は、今までと同じ 128² から
        assert!(!worth_parallel_for(limit, limit - 1, SCALAR_PIXEL_NANOS));
        assert!(worth_parallel_for(limit, limit, SCALAR_PIXEL_NANOS));
        // 速いブラシは、同じ時間になる大きな箱から（硬い丸は 30 倍）
        assert!(!worth_parallel_for(limit, limit * 30 - 1, 1));
        assert!(worth_parallel_for(limit, limit * 30, 1));
        assert!(!worth_parallel_for(limit, 100_000, 3));
        assert!(worth_parallel_for(limit, 200_000, 3));
        assert!(worth_parallel_for(limit, 40_000, 14));
        // 既定より小さい値は箱の画素数そのものの下限（試験が小さな箱でもワーカーの経路を通す）。0 は常に、最大は決して
        assert!(worth_parallel_for(1, 1, 1));
        assert!(worth_parallel_for(0, 0, 1));
        assert!(!worth_parallel_for(64, 63, 30));
        assert!(worth_parallel_for(64, 64, 1));
        assert!(!worth_parallel_for(i64::MAX, i64::MAX, 30));
    }

    #[test]
    fn cos_sin_keeps_the_libm_bits() {
        for a in [0.0f64, -0.0, 0.3, -1.2, PI, 7.0, f64::MIN_POSITIVE] {
            let (c, s) = cos_sin(a);
            assert_eq!(c.to_bits(), a.cos().to_bits(), "{a}");
            assert_eq!(s.to_bits(), a.sin().to_bits(), "{a}");
        }
    }

    #[test]
    fn rotation_is_interpolated_the_short_way() {
        let (a, b) = (170f64.to_radians(), (-170f64).to_radians());
        let mid = lerp_angle(a, b, 0.5);
        assert!((mid - PI).abs() < 1e-12, "{mid}");
        assert_eq!(lerp_angle(0.3, 0.3, 0.7), 0.3);
        assert!((lerp_angle(0.0, 1.0, 0.25) - 0.25).abs() < 1e-15);
        assert!(
            (lerp_angle(-3.0, 3.0, 0.5).cos() + 1.0).abs() < 0.01,
            "±3 の間は π の側"
        );
    }
}

mod composite {
    use pigmentra_core::composite::*;
    use pigmentra_core::document::Document;
    use pigmentra_core::math::to_byte;
    use pigmentra_core::math::UNIT;
    #[allow(unused_imports)]
    use {
        pigmentra_core::adjust::AdjustKernel,
        pigmentra_core::blend::{blend, blend_row, clip_onto, clip_row, fade, fade_row, RowAmount},
        pigmentra_core::document::EvalSet,
        pigmentra_core::error::CoreError,
        pigmentra_core::layer::{Layer, LayerId, LayerSetId},
        pigmentra_core::normal,
        pigmentra_core::surface::{Readers, Surface, Tile},
        pigmentra_core::types::{
            BlendMode, Channel, ChannelKind, LayerKind, Rect, Rgba8, RowOrder, TileCoord,
        },
        rayon::prelude::*,
        std::sync::{Arc, OnceLock},
    };

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        }
        fn byte(&mut self) -> u8 {
            let r = self.next();
            match r & 7 {
                0 => 0,
                1 => 255,
                _ => (r >> 8) as u8,
            }
        }
    }

    fn whole(opacity: f64) -> RowAmount<'static> {
        RowAmount {
            opacity,
            mask: None,
        }
    }

    /// 粗い合成の確かめ用の文書: 3 × 1 枚のタイル（右端は部分。3 枚以下のタイルは呼んだスレッドだけで合成する）に、合成モード・不透明度・
    /// マスク・クリッピング・通過のグループ・調整・塗りつぶし・Normal のチャンネルを重ねる。
    fn coarse_document() -> Document {
        use pigmentra_core::adjust::AdjustmentSettings;
        let mut doc = Document::with_tile_size(300, 100, 128).unwrap();
        let mut rng = Rng(11);
        let ts = doc.tile_size() as usize;
        let coords: Vec<TileCoord> = doc.canvas_tiles().collect();
        let mut random_tiles = |doc: &mut Document, id: LayerId, channel: Channel, mask: bool| {
            let mut bytes = vec![0u8; ts * ts * 4];
            for c in &coords {
                for (i, p) in bytes.chunks_exact_mut(4).enumerate() {
                    // キャンバスの外の余白は 0（読み込みの決まり）
                    let x = c.x * ts as u32 + (i % ts) as u32;
                    let y = c.y * ts as u32 + (i / ts) as u32;
                    if x >= doc.width() || y >= doc.height() {
                        p.copy_from_slice(&[0; 4]);
                        continue;
                    }
                    let a = rng.byte();
                    let rgb = if mask {
                        [0, 0, 0]
                    } else {
                        [rng.byte(), rng.byte(), rng.byte()]
                    };
                    p.copy_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
                }
                if mask {
                    doc.import_mask_tile(id, *c, &bytes).unwrap();
                } else {
                    doc.import_tile(id, channel, *c, &bytes).unwrap();
                }
            }
        };
        let modes = [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Overlay,
            BlendMode::SoftLight,
            BlendMode::ColorDodge,
            BlendMode::Hue,
            BlendMode::Luminosity,
            BlendMode::Screen,
        ];
        let mut ids = Vec::new();
        for (i, mode) in modes.into_iter().enumerate() {
            let id = doc.add_layer(&format!("l{i}")).unwrap();
            random_tiles(&mut doc, id, Channel::Color, false);
            doc.set_layer_blend_mode(id, mode).unwrap();
            doc.set_layer_opacity(id, [1.0, 0.7, 0.35][i % 3], false)
                .unwrap();
            if i % 3 == 1 {
                doc.add_layer_mask(id).unwrap();
                random_tiles(&mut doc, id, Channel::Color, true);
            }
            if i % 4 == 2 {
                doc.set_layer_clipping(id, true).unwrap();
            }
            if i % 2 == 0 {
                doc.set_channel_enabled(id, Channel::Normal, true).unwrap();
                random_tiles(&mut doc, id, Channel::Normal, false);
            }
            ids.push(id);
        }
        doc.add_adjustment_layer(
            "levels",
            AdjustmentSettings::levels(0.1, 0.9, 1.4, 0.05, 0.95).unwrap(),
            None,
            None,
        )
        .unwrap();
        let group = doc.group_layers(&ids[5..8], "group").unwrap();
        doc.set_layer_opacity(group, 0.6, false).unwrap();
        let fill = doc
            .add_fill_layer(
                "fill",
                &[(Channel::Color, Rgba8::new(30, 90, 200, 255))],
                None,
            )
            .unwrap();
        doc.set_layer_blend_mode(fill, BlendMode::Multiply).unwrap();
        doc.set_layer_opacity(fill, 0.25, false).unwrap();
        doc
    }

    /// 粗い合成（読み元の刻みが 4 より大きい）は、歩幅つきの読み元を詰めてから行の核へ渡す。歩幅つきのまま渡すとスカラーの道に落ちて遅くなるので、
    /// 核が SIMD に入れない刻みで呼ばれないことと、画素が全体の合成のその位置の画素と同じバイトであることを、歩幅・チャンネル・タイルの端で確かめる。
    #[test]
    fn a_coarse_composite_hands_the_row_kernels_only_packed_sources() {
        // 対照: 歩幅つきの読み元を核へ直に渡すと数える（数える仕組みが働いていることの確かめ）
        let (mut dst, src) = (vec![0u8; 16 * 4], vec![255u8; 16 * 8]);
        let before = pigmentra_core::blend::scalar_steps::count();
        blend_row(&mut dst, &src, 8, whole(1.0), BlendMode::Normal);
        assert_eq!(pigmentra_core::blend::scalar_steps::count(), before + 1);

        let doc = coarse_document();
        let coords: Vec<TileCoord> = doc.canvas_tiles().collect();
        assert!(
            coords.len() < PARALLEL_MINIMUM_TILES,
            "呼んだスレッドだけで合成する"
        );
        let before = pigmentra_core::blend::scalar_steps::count();
        for channel in [Channel::Color, Channel::Normal] {
            for stride in [2, 4, 8, 16] {
                for tile in doc
                    .composite_coarse_tiles(channel, &coords, stride)
                    .unwrap()
                {
                    let (w, h) = tile.size();
                    for j in 0..h {
                        for i in 0..w {
                            let (x, y) = (tile.rect.x + i * stride, tile.rect.y + j * stride);
                            let want = doc.composite_pixel(channel, x, y).unwrap().to_array();
                            let at = ((j * w + i) * 4) as usize;
                            assert_eq!(
                                &tile.pixels[at..at + 4],
                                &want,
                                "{channel:?} 歩幅 {stride} ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(
            pigmentra_core::blend::scalar_steps::count(),
            before,
            "粗い合成が、歩幅つきの読み元を行の核へ直に渡した"
        );
    }

    /// 行の核が画素ごとの式（blend・clip_onto）と同じバイトを出すか、近道の境（透明・不透明・量 1・極小の量）とマスクを含めて。
    #[test]
    fn spans_match_the_pixel_formulas() {
        let mut rng = Rng(7);
        let amounts = [
            1.0,
            0.7,
            0.5,
            1.0 / 255.0,
            1e-305,
            f64::from_bits(1),
            0.99999999,
        ];
        let mut factor = [0.0; 256];
        for (h, f) in factor.iter_mut().enumerate() {
            *f = 1.0 - 0.8 * UNIT[h];
        }
        for mode in BlendMode::LAYER_MODES {
            for &amount in &amounts {
                let n = 512;
                let below: Vec<u8> = (0..n * 4).map(|_| rng.byte()).collect();
                let over: Vec<u8> = (0..n * 4).map(|_| rng.byte()).collect();
                let mask: Vec<u8> = (0..n * 4).map(|_| rng.byte()).collect();
                for masked in [false, true] {
                    let a = RowAmount {
                        opacity: amount,
                        mask: masked.then_some((&mask[..], 4, &factor)),
                    };
                    let mut res = below.clone();
                    blend_row(&mut res, &over, 4, a, mode);
                    let mut g = below.clone();
                    clip_row(&mut g, &over, 4, a, mode);
                    let mut nres = below.clone();
                    normal::blend_row(&mut nres, &over, 4, a, mode);
                    for i in 0..n {
                        let d = Rgba8::from_slice(&below[i * 4..]);
                        let s = Rgba8::from_slice(&over[i * 4..]);
                        let am = a.at(i);
                        assert_eq!(
                            Rgba8::from_slice(&res[i * 4..]),
                            blend(d, s, am, mode),
                            "{mode:?} {amount} {d:?} {s:?}"
                        );
                        assert_eq!(
                            Rgba8::from_slice(&g[i * 4..]),
                            clip_onto(d, s, am, mode),
                            "clip {mode:?} {amount}"
                        );
                        assert_eq!(
                            Rgba8::from_slice(&nres[i * 4..]),
                            normal::blend_unchecked(d, s, am, mode),
                            "normal {mode:?} {amount}"
                        );
                    }
                }
            }
        }
        // 一様な読み元（刻み 0）
        let mut res = vec![10u8, 20, 30, 128, 0, 0, 0, 0];
        blend_row(
            &mut res,
            &[200, 100, 50, 77],
            0,
            whole(1.0),
            BlendMode::Screen,
        );
        assert_eq!(
            Rgba8::from_slice(&res[4..]),
            Rgba8::new(200, 100, 50, to_byte(77.0 / 255.0))
        );
    }
}

mod curve {
    use pigmentra_core::curve::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::math::clamp01,
        pigmentra_core::math::simd::{self, Lanes},
        std::fmt,
    };

    fn pts(list: &[(f64, f64)]) -> Vec<CurvePoint> {
        list.iter().map(|&(x, y)| CurvePoint { x, y }).collect()
    }

    #[test]
    fn identity_returns_the_input_and_is_the_default() {
        let c = Curve::identity();
        assert_eq!(c, Curve::default());
        assert!(c.is_identity());
        for x in [0., 0.1, 0.5, 0.987, 1.] {
            assert!((c.value(x).unwrap() - x).abs() < 1e-12, "{x}");
        }
        // 範囲外は端に収める
        assert_eq!(c.value(-3.).unwrap(), 0.);
        assert_eq!(c.value(7.).unwrap(), 1.);
        assert!(c.value(f64::NAN).is_err());
        assert!(c.value(f64::INFINITY).is_err());
    }

    #[test]
    fn known_values_pass_through_the_points_and_stay_monotone() {
        let c = Curve::new(pts(&[(0., 0.1), (0.25, 0.3), (0.6, 0.7), (1., 0.95)])).unwrap();
        for p in c.points() {
            assert!((c.value(p.x).unwrap() - p.y).abs() < 1e-12, "{p:?}");
        }
        // PCHIP は点の間で行き過ぎない（単調な点列は単調な曲線になる）
        let mut prev = c.value(0.).unwrap();
        for i in 1..=1000 {
            let y = c.value(f64::from(i) / 1000.).unwrap();
            assert!(y >= prev - 1e-12, "{i}");
            prev = y;
        }
        assert!(!c.is_identity());
        assert_eq!(c.byte_size(), 64 + 24 * 4);
    }

    #[test]
    fn invalid_points_are_refused() {
        assert!(Curve::new(vec![]).is_err());
        assert!(Curve::new(pts(&[(0., 0.)])).is_err(), "1 点");
        assert!(
            Curve::new(pts(&[(0.1, 0.), (1., 1.)])).is_err(),
            "始まりが 0 でない"
        );
        assert!(
            Curve::new(pts(&[(0., 0.), (0.9, 1.)])).is_err(),
            "終わりが 1 でない"
        );
        assert!(
            Curve::new(pts(&[(0., 0.), (0.01, 0.5), (1., 1.)])).is_err(),
            "間隔"
        );
        assert!(Curve::new(pts(&[(0., 0.), (0.5, 0.5), (0.5, 0.6), (1., 1.)])).is_err());
        assert!(
            Curve::new(pts(&[(0., 0.), (0.7, 0.5), (0.3, 0.6), (1., 1.)])).is_err(),
            "逆順"
        );
        assert!(
            Curve::new(pts(&[(0., -0.1), (1., 1.)])).is_err(),
            "y が範囲外"
        );
        assert!(Curve::new(pts(&[(0., 0.), (1., 1.0001)])).is_err());
        assert!(Curve::new(pts(&[(0., f64::NAN), (1., 1.)])).is_err());
        assert!(Curve::new(pts(&[(0., 0.), (f64::NAN, 0.5), (1., 1.)])).is_err());
        // 点の数の上限は 16
        let many = |n: usize| -> Vec<(f64, f64)> {
            (0..n).map(|i| (i as f64 / (n - 1) as f64, 0.5)).collect()
        };
        assert!(Curve::new(pts(&many(16))).is_ok());
        assert!(Curve::new(pts(&many(17))).is_err());
        // 間隔の下限ちょうど（0.02）は通る
        assert!(Curve::new(pts(&[(0., 0.), (0.02, 0.5), (1., 1.)])).is_ok());
    }

    #[test]
    fn two_points_are_a_straight_line_between_the_ends() {
        let c = Curve::new(pts(&[(0., 0.2), (1., 0.8)])).unwrap();
        assert!((c.value(0.5).unwrap() - 0.5).abs() < 1e-12);
        assert!(!c.is_identity());
    }
}

mod document_eval_sync_check {
    fn assert_sync<T: Sync>() {}
    #[test]
    fn document_is_sync() {
        assert_sync::<pigmentra_core::document::eval::Document>();
    }
}

mod document_look {
    use pigmentra_core::look::{LookKind, LookValue, MaterialLook, TextureSource};
    use pigmentra_core::{
        Channel, ChannelInfo, ChannelKind, ColorSpace, Document, HistoryKind, Rgba8,
    };

    fn lil(border: f32) -> MaterialLook {
        let mut look = MaterialLook {
            kind: LookKind::LilToon,
            ..MaterialLook::default()
        };
        look.properties
            .insert("_ShadowBorder".into(), LookValue::Float(border));
        look
    }

    #[test]
    fn a_look_change_is_one_undo_step_and_keeps_pixels_untouched() {
        let mut doc = Document::new(16, 16).unwrap();
        let serial = doc.change_serial();
        let revision = doc.revision();
        doc.set_look(lil(0.3), false).unwrap();
        assert_eq!(doc.look().kind, LookKind::LilToon);
        assert!(
            doc.revision() > revision,
            "バージョンは進む（保存と描き直しの鍵）"
        );
        assert_eq!(doc.change_serial(), serial, "タイルの変化は無い");
        assert_eq!(doc.history().last(), Some(HistoryKind::Look));
        // 同じ設定は段を積まない
        let steps = doc.undo_count();
        doc.set_look(lil(0.3), false).unwrap();
        assert_eq!(doc.undo_count(), steps);
        assert!(doc.undo().unwrap());
        assert!(doc.look().is_default());
        assert!(doc.redo().unwrap());
        assert_eq!(doc.look().float("_ShadowBorder", 0.5), 0.3);
    }

    #[test]
    fn slider_drags_coalesce_until_the_drag_ends() {
        let mut doc = Document::new(16, 16).unwrap();
        doc.set_look(lil(0.1), true).unwrap();
        doc.set_look(lil(0.2), true).unwrap();
        doc.set_look(lil(0.3), true).unwrap();
        assert_eq!(doc.undo_count(), 1);
        doc.end_coalescing();
        doc.set_look(lil(0.4), true).unwrap();
        assert_eq!(doc.undo_count(), 2);
        doc.undo().unwrap();
        assert_eq!(doc.look().float("_ShadowBorder", 0.5), 0.3);
        doc.undo().unwrap();
        assert!(
            doc.look().is_default(),
            "まとめた段の前（最初の変更の前）へ戻る"
        );
        // Escape で止めたドラッグは段ごと捨てる
        doc.set_look(lil(0.7), true).unwrap();
        doc.set_look(lil(0.8), true).unwrap();
        assert!(doc.cancel_coalescing().unwrap());
        assert!(doc.look().is_default());
        assert_eq!(doc.undo_count(), 0);
    }

    #[test]
    fn invalid_looks_are_refused_without_change() {
        let mut doc = Document::new(16, 16).unwrap();
        let mut bad = lil(0.5);
        bad.properties
            .insert("_X".into(), LookValue::Float(f32::NAN));
        assert!(doc.set_look(bad.clone(), false).is_err());
        assert!(doc.look().is_default());
        assert_eq!(doc.undo_count(), 0);
        assert!(doc.restore_look(bad).is_err());
    }

    #[test]
    fn restore_is_only_for_a_fresh_document_and_adds_no_history() {
        let mut doc = Document::new(16, 16).unwrap();
        let revision = doc.revision();
        doc.restore_look(lil(0.4)).unwrap();
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.undo_count(), 0);
        assert_eq!(doc.look().float("_ShadowBorder", 0.5), 0.4);
        doc.add_layer("a").unwrap();
        assert!(doc.restore_look(lil(0.1)).is_err());
    }

    #[test]
    fn snapshots_and_batches_carry_the_look() {
        let mut doc = Document::new(16, 16).unwrap();
        doc.set_look(lil(0.25), false).unwrap();
        let copy = doc.capture_snapshot().unwrap();
        assert_eq!(copy.look(), doc.look());
        // ひな形のように、チャンネルを足して割り当てるのを 1 段に
        let before = doc.undo_count();
        doc.batch(|d| {
            let channel = d.add_channel(ChannelInfo {
                name: "影の強さ".into(),
                kind: ChannelKind::Scalar,
                color_space: ColorSpace::Linear,
                default: Rgba8::new(255, 255, 255, 255),
            })?;
            let mut look = d.look().clone();
            look.textures.insert(
                "_ShadowStrengthMask".into(),
                TextureSource::Channel(channel),
            );
            d.set_look(look, false)
        })
        .unwrap();
        assert_eq!(doc.undo_count(), before + 1);
        assert_eq!(doc.look().channels().len(), 1);
        doc.undo().unwrap();
        assert!(doc.look().textures.is_empty());
        assert_eq!(doc.channels().len(), Channel::STANDARD_COUNT);
    }

    fn received(border: f32) -> pigmentra_core::look::ReceivedLook {
        let mut look = lil(border);
        look.shader = "Hidden/lilToonTransparent".into();
        look.properties.insert(
            "_ShadowColor".into(),
            LookValue::Color([0.1, 0.2, 0.3, 1.0]),
        );
        look.textures
            .insert("_MainTex".into(), TextureSource::Channel(Channel::Color));
        pigmentra_core::look::ReceivedLook {
            look,
            source: "lilToon 2.3.4".into(),
            ..Default::default()
        }
    }

    #[test]
    fn received_values_are_drawn_without_history_and_the_users_items_win() {
        let mut doc = Document::new(16, 16).unwrap();
        let (revision, serial) = (doc.revision(), doc.look_serial());
        assert!(doc.set_received_look(Some(received(0.2))).unwrap());
        assert_eq!(doc.undo_count(), 0, "受け取りは Undo に入らない");
        assert_eq!(
            doc.revision(),
            revision,
            "バージョンも進めない（保存の鍵を変えない）"
        );
        assert!(doc.look_serial() > serial, "描き直しの鍵は進む");
        // 利用者の設定は既定のまま、描く見た目は受けた値（描き方も lilToon）
        assert!(doc.look().is_default());
        let drawn = doc.drawn_look();
        assert_eq!(drawn.kind, LookKind::LilToon);
        assert_eq!(drawn.shader, "Hidden/lilToonTransparent");
        assert_eq!(drawn.float("_ShadowBorder", 0.5), 0.2);
        // 同じものはもう一度受けても変えない
        let serial = doc.look_serial();
        assert!(!doc.set_received_look(Some(received(0.2))).unwrap());
        assert_eq!(doc.look_serial(), serial);

        // 利用者が欄で 1 項目だけ変える: その項目だけが勝ち、ほかは受けた値のまま
        let mut mine = doc.look().clone();
        mine.properties
            .insert("_ShadowBorder".into(), LookValue::Float(0.7));
        doc.set_look(mine, false).unwrap();
        assert_eq!(doc.drawn_look().float("_ShadowBorder", 0.5), 0.7);
        assert_eq!(
            doc.drawn_look().vec4("_ShadowColor", [0.0; 4]),
            [0.1, 0.2, 0.3, 1.0]
        );
        // 新しい値を受けても、利用者の項目は残る
        doc.set_received_look(Some(received(0.4))).unwrap();
        assert_eq!(doc.drawn_look().float("_ShadowBorder", 0.5), 0.7);
        // 利用者の変更を Undo しても、受けた値は残る（Undo は受けた値を戻さない）
        doc.undo().unwrap();
        assert_eq!(doc.drawn_look().float("_ShadowBorder", 0.5), 0.4);
        assert!(doc.received_look().is_some());
        // 外すと利用者の設定だけ（標準）
        doc.set_received_look(None).unwrap();
        assert_eq!(doc.drawn_look(), doc.look());
        assert_eq!(doc.drawn_look().kind, LookKind::Standard);
    }

    #[test]
    fn the_kind_follows_the_received_look_until_the_user_chooses() {
        let mut doc = Document::new(16, 16).unwrap();
        doc.set_received_look(Some(received(0.2))).unwrap();
        // 選んで標準にする: 受けた値があっても標準で描く
        let chosen = MaterialLook {
            kind: LookKind::Standard,
            kind_chosen: true,
            ..MaterialLook::default()
        };
        doc.set_look(chosen.clone(), false).unwrap();
        assert_eq!(doc.drawn_look().kind, LookKind::Standard);
        assert!(!doc.look().is_default(), "選んだことは保存する");
        // 利用者のシェーダー・キーワードは空でなければ勝つ
        let mut mine = chosen;
        mine.kind = LookKind::LilToon;
        mine.shader = "lilToon".into();
        mine.keywords = vec!["A".into()];
        doc.set_look(mine, false).unwrap();
        let drawn = doc.drawn_look();
        assert_eq!(
            (drawn.kind, drawn.shader.as_str()),
            (LookKind::LilToon, "lilToon")
        );
        assert_eq!(drawn.keywords, vec!["A".to_owned()]);
        // 受けたスロットのチャンネルは利用者のスロットと合わさる
        assert_eq!(
            drawn.textures.get("_MainTex"),
            Some(&TextureSource::Channel(Channel::Color))
        );
    }

    #[test]
    fn received_looks_are_checked_and_carried_by_snapshots() {
        let mut doc = Document::new(16, 16).unwrap();
        let mut bad = received(0.5);
        bad.images.insert(
            "_MatCapTex".into(),
            std::sync::Arc::new(pigmentra_core::look::ReceivedImage {
                width: 2,
                height: 2,
                srgb: true,
                pixels: vec![0u8; 15].into(),
            }),
        );
        assert!(doc.set_received_look(Some(bad.clone())).is_err());
        assert!(doc.received_look().is_none());
        bad.images.insert(
            "_MatCapTex".into(),
            std::sync::Arc::new(pigmentra_core::look::ReceivedImage {
                width: 2,
                height: 2,
                srgb: true,
                pixels: vec![0u8; 16].into(),
            }),
        );
        doc.set_received_look(Some(bad)).unwrap();
        assert_eq!(doc.received_look().unwrap().image_bytes(), 16);
        let copy = doc.capture_snapshot().unwrap();
        assert_eq!(copy.received_look(), doc.received_look());
        assert_eq!(copy.drawn_look(), doc.drawn_look());
        // 受けた見た目は描いている間も置き換えられる（画素に触らない）
        let layer = doc.add_layer("a").unwrap();
        let stroke = doc
            .begin_stroke(layer, &pigmentra_core::BrushSettings::default())
            .unwrap();
        assert!(doc.set_received_look(None).unwrap());
        doc.cancel_stroke(stroke);
    }

    #[test]
    fn layer_operations_do_not_touch_the_look() {
        let mut doc = Document::new(16, 16).unwrap();
        doc.set_look(lil(0.6), false).unwrap();
        let a = doc.add_layer("a").unwrap();
        doc.add_layer("b").unwrap();
        // 準備用の文書で行う操作（グループ化）
        doc.group_layers(&[a], "g").unwrap();
        doc.undo().unwrap();
        assert_eq!(doc.look().float("_ShadowBorder", 0.5), 0.6);
    }
}

mod document_resize {
    use pigmentra_core::document::resize::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2,
        pigmentra_core::document::operations::Dirty,
        pigmentra_core::document::{Document, Target},
        pigmentra_core::effects::LayerPath,
        pigmentra_core::math::to_byte,
        pigmentra_core::paths::{render_list, CanvasPath, CanvasPoint, Options, PathSymmetry},
        pigmentra_core::rulers::{Ruler, RulerPlace, MAX_CANVAS_COORD, MIN_CANVAS_SEPARATION},
        pigmentra_core::surface::{PixelReader, Tile},
        pigmentra_core::text::TextSettings,
        pigmentra_core::Reason,
        pigmentra_core::{
            Channel, ChannelKind, CoreError, LayerId, NormalSettings, Rgba8, Surface, SymmetryMode,
            TileCoord,
        },
        rayon::prelude::*,
    };

    fn next(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *state >> 33
    }

    /// 無い・一様（2 色のどちらか。隣と同じ色になりやすい）・画素ありのタイルが混ざった面。端のタイルは余白を 0 にする。
    fn mixed_surface(width: u32, height: u32, ts: u32, seed: u64) -> Surface {
        let mut state = seed;
        let mut surface = Surface::new(width, height, ts);
        let colors = [Rgba8::new(200, 40, 90, 255), Rgba8::new(10, 220, 30, 128)];
        for ty in 0..height.div_ceil(ts) {
            for tx in 0..width.div_ceil(ts) {
                let kind = next(&mut state) % 4;
                if kind == 0 {
                    continue;
                }
                let (w, h) = (ts.min(width - tx * ts), ts.min(height - ty * ts));
                let color = colors[(next(&mut state) % 2) as usize];
                let mut bytes = vec![0u8; (ts * ts * 4) as usize];
                for y in 0..h {
                    for x in 0..w {
                        let p = if kind == 3 {
                            let n = next(&mut state);
                            Rgba8::new(
                                n as u8,
                                (n >> 8) as u8,
                                (n >> 16) as u8,
                                (n >> 24) as u8 % 3 * 100,
                            )
                        } else {
                            color
                        };
                        let at = ((y * ts + x) * 4) as usize;
                        bytes[at..at + 4].copy_from_slice(&p.to_array());
                    }
                }
                surface.restore(TileCoord::new(tx, ty), Tile::from_bytes(&bytes).as_ref());
            }
        }
        surface
    }

    /// 画素ごとに計算した答え（飛ばす・埋めるの省略が無い）。
    fn naive(
        source: &Surface,
        width: u32,
        height: u32,
        map: &dyn Mapping,
        normal: bool,
    ) -> Vec<u8> {
        let mut reader = PixelReader::new(source);
        let mut out = Vec::new();
        for y in 0..height {
            for x in 0..width {
                out.extend_from_slice(&map.pixel(&mut reader, normal, x, y).to_array());
            }
        }
        out
    }

    fn fast(source: &Surface, width: u32, height: u32, map: &dyn Mapping, normal: bool) -> Vec<u8> {
        let mut budget = Budget {
            used: 0,
            limit: None,
        };
        resample_surface(
            source,
            width,
            height,
            map,
            normal,
            &mut || false,
            &mut budget,
        )
        .unwrap()
        .to_canvas_bytes()
    }

    /// 動かした 2 点がどこにあっても（範囲の外・角・同じ点・近すぎる）、直した 2 点は定規の確かめに通る。通る入力は変えない。
    #[test]
    fn fitted_ruler_points_always_pass_the_ruler_check() {
        use pigmentra_core::rulers::{RulerId, RulerKind};
        let check = |ma: DVec2, mb: DVec2| {
            let (a, b, changed) = fit_canvas_points(ma, mb);
            let r = Ruler::canvas(RulerId(1), RulerKind::Line, a, b);
            assert!(r.validate().is_ok(), "{ma:?} {mb:?} -> {a:?} {b:?}");
            let passes = Ruler::canvas(RulerId(1), RulerKind::Line, ma, mb)
                .validate()
                .is_ok();
            assert_eq!(changed, !passes, "{ma:?} {mb:?}");
            if passes {
                assert_eq!((a, b), (ma, mb), "通る入力は変えない");
            }
        };
        let values = [
            0.0,
            1.0,
            -12.3456,
            9.0e6,
            9.5e6,
            9_999_999.995,
            1e7,
            -1e7,
            1.8e7,
            -1.9e7,
            3e7,
        ];
        for ax in values {
            for ay in values {
                for bx in values {
                    for by in values {
                        check(DVec2::new(ax, ay), DVec2::new(bx, by));
                    }
                }
            }
        }
        // 角のまわりの細かい点（向きも距離も変えながら）
        let mut state = 7u64;
        for _ in 0..20_000 {
            let mut coord = || {
                let sign = if next(&mut state).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let near = (next(&mut state) % 1_000_000) as f64 / 1e4;
                sign * (1e7 + near - 50.0)
            };
            let (ax, ay, bx, by) = (coord(), coord(), coord(), coord());
            check(DVec2::new(ax, ay), DVec2::new(bx, by));
        }
    }

    /// 斜めに外へ出る定規（拡大で角の外へ）を、サイズ変更で動かしたあとも、レイヤーの定規の一覧が確かめに通る。知らせはレイヤーごとに 1 つ。
    #[test]
    fn a_ruler_pushed_past_a_corner_by_a_resize_stays_valid_with_one_note_per_layer() {
        use pigmentra_core::rulers::{RulerId, RulerKind};
        let rulers: Vec<Ruler> = [
            ((9e6, 9e6), (9.5e6, 8e6)),
            ((9e6, -9e6), (8e6, -9.5e6)),
            ((-9e6, 9e6), (-9.5e6, 9.9e6)),
            ((-9.9e6, -9.9e6), (-9.9e6, -9.9e6 + 0.5)),
            ((1.0, 1.0), (50.0, 30.0)),
        ]
        .into_iter()
        .enumerate()
        .map(|(k, (a, b))| {
            Ruler::canvas(
                RulerId(k as u128 + 1),
                RulerKind::Line,
                DVec2::new(a.0, a.1),
                DVec2::new(b.0, b.1),
            )
        })
        .collect();
        for fit in [
            Fit::Scale {
                sx: 2.0,
                sy: 2.0,
                scale: 2.0,
            },
            Fit::Scale {
                sx: 3.0,
                sy: 0.5,
                scale: 1.2,
            },
            Fit::Shift((2_000_000, -3_000_000)),
        ] {
            let mut notes = Vec::new();
            let out = fit.rulers(&rulers, "レイヤー", &mut notes);
            assert_eq!(out.len(), rulers.len());
            for (r, before) in out.iter().zip(&rulers) {
                assert!(r.validate().is_ok(), "{r:?}");
                // 守りで動かす前の定規へ戻したのではなく、点を写して直してある
                assert_ne!(r.place, before.place, "{r:?}");
            }
            assert_eq!(notes.len(), 1, "レイヤーごとに 1 つ: {notes:?}");
            // 範囲の中に残る定規は、点だけが写る
            assert_eq!(out[4].id, rulers[4].id);
        }
        // 直す物が無ければ、知らせは出ない
        let mut notes = Vec::new();
        let _ = Fit::Shift((1, 1)).rulers(&rulers[4..], "レイヤー", &mut notes);
        assert!(notes.is_empty());
    }

    /// 範囲の外の点は、その側の端（±1e7）へ寄る（負の側は −1e7）。範囲の中の点と、もう一方の点は動かさない。
    #[test]
    fn a_point_past_the_range_is_pulled_to_the_nearest_edge_on_its_own_side() {
        let edge = MAX_CANVAS_COORD;
        let b = DVec2::new(5.0, -7.0);
        for (outside, pulled) in [
            (DVec2::new(-2.0 * edge, 3.0), DVec2::new(-edge, 3.0)),
            (DVec2::new(4.0, -3.0 * edge), DVec2::new(4.0, -edge)),
            (DVec2::new(2.0 * edge, 3.0), DVec2::new(edge, 3.0)),
            (DVec2::new(-2.0 * edge, 3.0 * edge), DVec2::new(-edge, edge)),
        ] {
            assert_eq!(fit_canvas_points(outside, b), (pulled, b, true));
            assert_eq!(fit_canvas_points(b, outside), (b, pulled, true));
        }
    }

    /// 近づきすぎた 2 点は、`a` を動かさず、`b` を元の向き（`a`→`b`）に最小の間隔（少し余裕を見て）まで離す。
    #[test]
    fn two_points_too_close_are_separated_along_their_own_direction() {
        let step = MIN_CANVAS_SEPARATION * 1.01;
        let a = DVec2::new(5.0, 3.0);
        for dir in [DVec2::Y, -DVec2::Y, DVec2::X, -DVec2::X] {
            let (na, nb, changed) = fit_canvas_points(a, a + dir * 0.001);
            assert_eq!(na, a);
            assert!(changed);
            assert!((nb - (a + dir * step)).length() < 1e-12, "{dir:?}: {nb:?}");
        }
    }

    /// 元の向きへ離すと範囲の外へ出る（`a` が端にある）ときは、その逆の向きへ離す。
    #[test]
    fn two_points_too_close_at_the_edge_are_separated_the_other_way_back_into_the_range() {
        let edge = MAX_CANVAS_COORD;
        let step = MIN_CANVAS_SEPARATION * 1.01;
        for (a, outward) in [
            (DVec2::new(edge, 5.0), DVec2::X),
            (DVec2::new(-edge, 5.0), -DVec2::X),
            (DVec2::new(5.0, edge), DVec2::Y),
            (DVec2::new(5.0, -edge), -DVec2::Y),
        ] {
            let (na, nb, changed) = fit_canvas_points(a, a + outward * 0.001);
            assert!(changed);
            assert_eq!(na, a);
            assert!(
                (nb - (a - outward * step)).length() < 1e-9,
                "外へ向かう向きの逆へ離す（{outward:?}）: {nb:?}"
            );
        }
    }

    /// 2 点とも範囲の外で、同じ角へ寄ってしまい、元の向きもその逆も範囲の外へ出るときは、範囲の内へ向かう斜めに離す（`a` は角のまま）。
    #[test]
    fn two_points_pulled_onto_the_same_corner_are_separated_diagonally_into_the_range() {
        let edge = MAX_CANVAS_COORD;
        let step = MIN_CANVAS_SEPARATION * 1.01;
        let inward = std::f64::consts::FRAC_1_SQRT_2 * step;
        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let corner = DVec2::new(sx * edge, sy * edge);
            // a から b への向きは、x では外へ、y では内へ（その逆は x で内、y で外）。どちらの向きでも角の外へ出る
            let a = corner * 2.0;
            let b = a + DVec2::new(sx * 0.5 * edge, -sy * edge);
            let (na, nb, changed) = fit_canvas_points(a, b);
            assert!(changed);
            assert_eq!(na, corner, "a は角のまま（{sx} {sy}）");
            assert!(
                (nb - (corner - DVec2::new(sx, sy) * inward)).length() < 1e-9,
                "範囲の内へ向かう斜めに離す（{sx} {sy}）: {nb:?}"
            );
        }
    }

    /// 確かめに通らない定規（ID が 0 など）は、動かす前のまま残り、直した数に数えられて知らせの文に入る。
    #[test]
    fn a_ruler_that_cannot_pass_the_check_stays_as_it_was_and_is_counted_in_the_note() {
        use pigmentra_core::rulers::{RulerId, RulerKind};
        let broken = Ruler::canvas(RulerId(0), RulerKind::Line, DVec2::ZERO, DVec2::X * 10.0);
        let fine = Ruler::canvas(RulerId(2), RulerKind::Line, DVec2::ZERO, DVec2::X * 10.0);
        let mut notes = Vec::new();
        let out = Fit::Shift((1, 1)).rulers(&[broken.clone(), fine], "レイヤー", &mut notes);
        assert_eq!(out[0], broken, "動かす前のまま");
        assert_eq!(
            out[1].place,
            RulerPlace::Canvas {
                a: DVec2::ONE,
                b: DVec2::new(11.0, 1.0)
            }
        );
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("定規 1 個"), "{notes:?}");

        // 範囲の外へ出た定規 2 つ（寄せて直す）と通らない定規 1 つ: 3 個
        let past = |id: u128| {
            Ruler::canvas(
                RulerId(id),
                RulerKind::Line,
                DVec2::new(9e6, 9e6),
                DVec2::new(9.5e6, 8e6),
            )
        };
        let mut notes = Vec::new();
        let _ =
            Fit::Shift((2_000_000, 0)).rulers(&[past(3), broken, past(4)], "レイヤー", &mut notes);
        assert!(notes[0].contains("定規 3 個"), "{notes:?}");
    }

    #[test]
    fn skipping_and_filling_tiles_equal_computing_every_pixel() {
        let sizes = [
            (17, 13),
            (40, 31),
            (8, 6),
            (5, 3),
            (1, 1),
            (23, 9),
            (64, 64),
        ];
        for (case, &(sw, sh)) in sizes.iter().enumerate() {
            for ts in [1, 2, 4, 8] {
                let source = mixed_surface(sw, sh, ts, 1 + case as u64 * 31 + ts as u64);
                for &(tw, th) in &sizes {
                    for method in [
                        CanvasResampling::Nearest,
                        CanvasResampling::Bilinear,
                        CanvasResampling::Area,
                    ] {
                        let map = Resampled {
                            xs: Axis::new(sw, tw, method),
                            ys: Axis::new(sh, th, method),
                        };
                        for normal in [false, true] {
                            assert!(
                                fast(&source, tw, th, &map, normal)
                                    == naive(&source, tw, th, &map, normal),
                                "{sw}×{sh} → {tw}×{th} タイル {ts} {method:?} normal={normal}"
                            );
                        }
                    }
                }
                for &(tw, th) in &sizes {
                    for offset in [(0, 0), (3, -2), (-5, 4), (30, 20), (-40, -40), (1, 1)] {
                        let map = Shifted {
                            offset,
                            source: (sw, sh),
                        };
                        assert!(
                            fast(&source, tw, th, &map, false)
                                == naive(&source, tw, th, &map, false),
                            "{sw}×{sh} → {tw}×{th} タイル {ts} offset={offset:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_sparse_surface_renders_only_tiles_that_read_something() {
        // 1 タイルだけ描いた 8192² を半分へ: 取消の確認はタイルのまとまりごとなので、確認の回数が計算したまとまりの数になる
        let mut source = Surface::new(8192, 8192, 128);
        source.restore(
            TileCoord::new(0, 0),
            Tile::from_bytes(&[9u8; 128 * 128 * 4]).as_ref(),
        );
        let map = Resampled {
            xs: Axis::new(8192, 4096, CanvasResampling::Area),
            ys: Axis::new(8192, 4096, CanvasResampling::Area),
        };
        let mut checks = 0;
        let mut budget = Budget {
            used: 0,
            limit: None,
        };
        let out = resample_surface(
            &source,
            4096,
            4096,
            &map,
            false,
            &mut || {
                checks += 1;
                false
            },
            &mut budget,
        )
        .unwrap();
        // 面の初めの 1 回と、計算した 1 まとまりの 1 回。画素ごとに計算すると 4096 タイル ÷ (並列度 × 4) 回になる
        assert_eq!(checks, 2);
        assert_eq!(out.tile_count(), 1);
        assert_eq!(out.pixel(0, 0).unwrap(), Rgba8::from_slice(&[9; 4]));
    }
}

mod document_rulers {
    use glam::DVec2;

    use pigmentra_core::document::rulers::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::document::merge::MergeRefusal,
        pigmentra_core::document::{CoalesceKey, Command, Document},
        pigmentra_core::error::CoreError,
        pigmentra_core::layer::{Layer, LayerId},
        pigmentra_core::rulers::{
            Ruler, RulerId, RulerKind, RulerRef, RulerScope, RulerSpace, SpecialRulers,
            MAX_RULERS_PER_LAYER,
        },
        pigmentra_core::Reason,
        std::collections::{HashMap, HashSet},
    };

    fn ruler(id: u128) -> Ruler {
        Ruler::canvas(RulerId(id), RulerKind::Line, DVec2::ZERO, DVec2::X * 10.0)
    }

    #[test]
    fn a_change_costs_a_base_plus_a_share_per_layer_and_ruler() {
        assert_eq!(change_cost(&[]), 64);
        let one = [(LayerId(1), vec![ruler(1)], vec![ruler(1), ruler(2)])];
        assert_eq!(change_cost(&one), 64 + 32 + 3 * RULER_COST);
        let two = [one[0].clone(), (LayerId(2), Vec::new(), vec![ruler(3)])];
        assert_eq!(
            change_cost(&two),
            64 + (32 + 3 * RULER_COST) + (32 + RULER_COST)
        );
    }

    #[test]
    fn only_ids_held_by_some_layer_are_in_use() {
        let mut d = Document::new(8, 8).unwrap();
        let (a, b) = (d.add_layer("a").unwrap(), d.add_layer("b").unwrap());
        assert!(!d.ruler_id_in_use(RulerId(7)));
        d.set_rulers(a, vec![ruler(7)], false).unwrap();
        d.set_rulers(b, vec![ruler(9)], false).unwrap();
        assert!(d.ruler_id_in_use(RulerId(7)));
        assert!(d.ruler_id_in_use(RulerId(9)));
        assert!(!d.ruler_id_in_use(RulerId(8)));
    }

    /// ID の素の値は乱数だが、種の数え上げは 1 回の発行ごとに 1 つ進む（進まないと、同じ種から作り続ける）。
    #[test]
    fn issuing_ids_advances_the_counter_once_per_id() {
        let mut d = Document::new(8, 8).unwrap();
        let start = d.id_counter;
        let first = d.new_ruler_id();
        assert_eq!(d.id_counter, start + 1);
        let second = d.new_ruler_id();
        assert_eq!(d.id_counter, start + 2);
        assert_ne!(first, second);
        assert_ne!(first.0, 0);

        // 複製の新しい ID: 定規 1 つにつき 1 つ進み、どれも元と、互いに違う
        let layer = d.add_layer("x").unwrap();
        let list: Vec<Ruler> = (1..=3).map(ruler).collect();
        d.set_rulers(layer, list, false).unwrap();
        let original = d.layer(layer).unwrap().clone();
        let mut copies = vec![original.clone(), original.clone()];
        let before = d.id_counter;
        d.renew_ruler_ids(&mut copies);
        assert_eq!(d.id_counter, before + 6, "6 個の定規に 6 回");
        let mut all: Vec<RulerId> = copies
            .iter()
            .flat_map(|l| l.rulers.iter().map(|r| r.id))
            .collect();
        assert_eq!(all.len(), 6);
        assert!(all.iter().all(|id| id.0 != 0 && !d.ruler_id_in_use(*id)));
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 6, "写しの中でも重ならない");
        assert_eq!(
            d.layer(layer).unwrap().rulers,
            original.rulers,
            "元は変わらない"
        );
    }
}

mod document_saved_selections {
    use pigmentra_core::document::saved_selections::*;
    use pigmentra_core::HistoryKind;
    #[allow(unused_imports)]
    use {
        pigmentra_core::document::{Command, Document},
        pigmentra_core::error::CoreError,
        pigmentra_core::selection::{SelectionCombine, SelectionMask},
        pigmentra_core::Reason,
        std::sync::Arc,
    };

    fn doc() -> Document {
        Document::with_tile_size(40, 30, 16).unwrap()
    }
    fn select(doc: &mut Document, x0: i64, y0: i64, x1: i64, y1: i64) {
        let mask = SelectionMask::rectangle(doc, x0, y0, x1, y1);
        doc.set_selection(Some(mask)).unwrap();
    }

    #[test]
    fn saving_renaming_and_deleting_are_one_undo_step_each() {
        let mut d = doc();
        select(&mut d, 2, 2, 12, 12);
        let revision = d.revision();
        assert_eq!(d.save_selection("  髪  ").unwrap(), 0);
        assert_eq!(d.saved_selections()[0].name, "髪", "前後の空白は除く");
        assert!(d.revision() > revision, "バージョンが進む（保存の鍵）");
        assert_eq!(d.history().last(), Some(HistoryKind::SavedSelections));
        select(&mut d, 20, 5, 30, 25);
        assert_eq!(d.save_selection("服").unwrap(), 1);
        let steps = d.undo_count();
        d.rename_saved_selection(0, "前髪").unwrap();
        assert_eq!(d.undo_count(), steps + 1);
        assert_eq!(d.saved_selections()[0].name, "前髪");
        d.delete_saved_selection(1).unwrap();
        assert_eq!(d.saved_selections().len(), 1);
        // 取り消しは 1 段ずつ（消す → 名前 → 服を残す）
        assert!(d.undo().unwrap());
        assert_eq!(d.saved_selections().len(), 2);
        assert!(d.undo().unwrap());
        assert_eq!(d.saved_selections()[0].name, "髪");
        assert!(d.undo().unwrap());
        assert_eq!(d.saved_selections().len(), 1);
        assert!(d.redo().unwrap());
        assert_eq!(d.saved_selections().len(), 2);
    }

    #[test]
    fn saving_the_same_name_again_replaces_in_place_and_nothing_changed_adds_no_step() {
        let mut d = doc();
        select(&mut d, 0, 0, 8, 8);
        d.save_selection("a").unwrap();
        select(&mut d, 4, 4, 20, 20);
        d.save_selection("b").unwrap();
        let steps = d.undo_count();
        // 同じ選択範囲を同じ名前で残し直しても段を積まない
        assert_eq!(d.save_selection("b").unwrap(), 1);
        assert_eq!(d.undo_count(), steps);
        select(&mut d, 10, 10, 30, 25);
        assert_eq!(
            d.save_selection("a").unwrap(),
            0,
            "同じ名前はその場所を入れ替える"
        );
        assert_eq!(d.saved_selections().len(), 2);
        assert_eq!(d.saved_selections()[0].mask.amount(15, 15), 255);
        assert_eq!(d.saved_selections()[0].mask.amount(2, 2), 0);
        assert!(d.undo().unwrap());
        assert_eq!(
            d.saved_selections()[0].mask.amount(2, 2),
            255,
            "取り消すと前の選択範囲"
        );
    }

    #[test]
    fn refusals_change_nothing() {
        let mut d = doc();
        // 選択が無い
        assert!(d.save_selection("x").is_err());
        select(&mut d, 0, 0, 8, 8);
        assert!(d.save_selection("   ").is_err(), "空の名前");
        assert!(d.save_selection("a\nb").is_err(), "制御文字");
        assert!(
            d.save_selection(&"あ".repeat(MAX_SAVED_NAME_CHARS + 1))
                .is_err(),
            "長すぎる"
        );
        assert!(
            d.save_selection(&"あ".repeat(MAX_SAVED_NAME_CHARS)).is_ok(),
            "上限ちょうどは通る"
        );
        assert_eq!(d.saved_selections().len(), 1);
        d.save_selection("b").unwrap();
        let steps = d.undo_count();
        assert!(
            d.rename_saved_selection(1, &"あ".repeat(MAX_SAVED_NAME_CHARS))
                .is_err(),
            "同じ名前"
        );
        assert!(d.rename_saved_selection(5, "z").is_err());
        assert!(d.delete_saved_selection(5).is_err());
        assert!(d
            .recall_saved_selection(5, SelectionCombine::Replace)
            .is_err());
        assert_eq!(d.undo_count(), steps);
        // 上限
        for i in 0..MAX_SAVED_SELECTIONS {
            let _ = d.save_selection(&format!("n{i}"));
        }
        assert_eq!(d.saved_selections().len(), MAX_SAVED_SELECTIONS);
        let steps = d.undo_count();
        assert!(d.save_selection("one too many").is_err());
        assert_eq!(d.undo_count(), steps);
        assert!(
            d.save_selection("b").is_ok(),
            "同じ名前の入れ替えは上限でもできる"
        );
    }

    #[test]
    fn recall_combines_four_ways_in_one_undo_step() {
        let mut d = doc();
        select(&mut d, 0, 0, 20, 20);
        d.save_selection("a").unwrap();
        select(&mut d, 10, 10, 30, 30);
        let amount = |d: &Document, x, y| d.selection().map_or(0, |m| m.amount(x, y));
        // 置き換え
        let steps = d.undo_count();
        d.recall_saved_selection(0, SelectionCombine::Replace)
            .unwrap();
        assert_eq!(d.undo_count(), steps + 1);
        assert_eq!((amount(&d, 5, 5), amount(&d, 25, 25)), (255, 0));
        assert!(d.undo().unwrap());
        assert_eq!(
            (amount(&d, 5, 5), amount(&d, 25, 25)),
            (0, 255),
            "取り消すと今の選択範囲"
        );
        // 足す
        d.recall_saved_selection(0, SelectionCombine::Add).unwrap();
        assert_eq!(
            (amount(&d, 5, 5), amount(&d, 15, 15), amount(&d, 25, 25)),
            (255, 255, 255)
        );
        assert!(d.undo().unwrap());
        // 引く
        d.recall_saved_selection(0, SelectionCombine::Subtract)
            .unwrap();
        assert_eq!((amount(&d, 15, 15), amount(&d, 25, 25)), (0, 255));
        assert!(d.undo().unwrap());
        // 重なり
        d.recall_saved_selection(0, SelectionCombine::Intersect)
            .unwrap();
        assert_eq!(
            (amount(&d, 5, 5), amount(&d, 15, 15), amount(&d, 25, 25)),
            (0, 255, 0)
        );
    }

    #[test]
    fn restore_after_load_adds_no_step_and_checks_the_rules() {
        let mut d = doc();
        let mask = SelectionMask::rectangle(&d, 1, 1, 9, 9);
        let item = |name: &str| SavedSelection {
            name: name.into(),
            mask: mask.clone(),
        };
        let revision = d.revision();
        d.restore_saved_selections(vec![item("a"), item("b")])
            .unwrap();
        assert_eq!(
            (d.undo_count(), d.revision()),
            (0, revision),
            "段もバージョンも増えない"
        );
        assert_eq!(d.saved_selections().len(), 2);
        // 決まりに合わない並びは断り、何も変えない
        let mut e = doc();
        assert!(
            e.restore_saved_selections(vec![item("a"), item("a")])
                .is_err(),
            "名前の重なり"
        );
        assert!(
            e.restore_saved_selections(vec![item(" a")]).is_err(),
            "整っていない名前"
        );
        let other = Document::with_tile_size(41, 30, 16).unwrap();
        let wrong = SavedSelection {
            name: "w".into(),
            mask: SelectionMask::rectangle(&other, 0, 0, 5, 5),
        };
        assert!(
            e.restore_saved_selections(vec![wrong]).is_err(),
            "大きさが違う"
        );
        let many: Vec<_> = (0..=MAX_SAVED_SELECTIONS)
            .map(|i| item(&format!("n{i}")))
            .collect();
        assert!(e.restore_saved_selections(many).is_err(), "上限");
        assert!(e.saved_selections().is_empty());
        // 履歴ができた後は断る
        select(&mut e, 0, 0, 4, 4);
        assert!(e.restore_saved_selections(vec![item("a")]).is_err());
    }

    #[test]
    fn history_cost_counts_only_masks_that_are_not_shared() {
        let mut d = doc();
        select(&mut d, 0, 0, 30, 25);
        d.save_selection("a").unwrap();
        let before = d.history_bytes;
        // 名前の変更は選択範囲を共有する（重さは小さな定数だけ）
        d.rename_saved_selection(0, "b").unwrap();
        assert_eq!(d.history_bytes - before, 64);
    }

    #[test]
    fn a_snapshot_carries_the_saved_selections_and_does_not_follow_the_source() {
        let mut d = doc();
        select(&mut d, 0, 0, 8, 8);
        d.save_selection("a").unwrap();
        let snap = d.capture_snapshot().unwrap();
        assert_eq!(snap.saved_selections(), d.saved_selections());
        d.delete_saved_selection(0).unwrap();
        assert_eq!(snap.saved_selections().len(), 1, "写しは動かない");
    }

    #[test]
    fn a_batch_edit_keeps_the_saved_selections() {
        // 準備用の文書を経由する操作（結合・変形など）が、残した選択範囲を失わない
        let mut d = doc();
        select(&mut d, 0, 0, 8, 8);
        d.save_selection("a").unwrap();
        let layer = d.add_layer("L").unwrap();
        d.set_layer_name(layer, "M").unwrap();
        assert_eq!(d.saved_selections().len(), 1);
        assert!(d.undo().unwrap());
        assert_eq!(d.saved_selections().len(), 1);
    }

    #[test]
    fn resizing_the_canvas_resamples_the_saved_selections_and_undo_brings_the_old_size_back() {
        use pigmentra_core::CanvasResampling;
        let mut d = Document::with_tile_size(40, 30, 16).unwrap();
        select(&mut d, 0, 0, 20, 20);
        d.save_selection("a").unwrap();
        select(&mut d, 30, 22, 31, 23);
        d.save_selection("tiny").unwrap();
        let revision = d.revision();
        let report = d.resize_image(20, 15, CanvasResampling::Nearest).unwrap();
        assert!(d.revision() > revision);
        for s in d.saved_selections() {
            assert_eq!((s.mask.width(), s.mask.height()), (20, 15), "{}", s.name);
        }
        assert!(d.saved_selections()[0].mask.amount(5, 5) > 0);
        assert!(d.saved_selections()[0].mask.amount(15, 12) == 0);
        // 取り消すと、元の大きさの選択範囲へ戻る（作り直したものを引きずらない）
        assert!(d.undo().unwrap());
        assert_eq!(d.saved_selections().len(), 2);
        for s in d.saved_selections() {
            assert_eq!((s.mask.width(), s.mask.height()), (40, 30), "{}", s.name);
        }
        d.recall_saved_selection(0, SelectionCombine::Replace)
            .unwrap();
        // 縮小で何も残らないもの（量 1 の 1 画素を面積で平均すると 0 になる）は外し、報告に書く
        let mut e = Document::with_tile_size(40, 30, 16).unwrap();
        let mut amounts = vec![0u8; 16 * 16];
        amounts[0] = 1;
        let faint = SelectionMask::from_amount_tiles(
            40,
            30,
            16,
            [(pigmentra_core::TileCoord::new(0, 0), amounts)],
        )
        .unwrap();
        e.set_selection(Some(faint)).unwrap();
        e.save_selection("faint").unwrap();
        select(&mut e, 0, 0, 20, 20);
        e.save_selection("big").unwrap();
        let report2 = e.resize_image(10, 8, CanvasResampling::Area).unwrap();
        let _ = report;
        assert_eq!(e.saved_selections().len(), 1, "{:?}", e.saved_selections());
        assert_eq!(e.saved_selections()[0].name, "big");
        assert!(
            report2.notes.iter().any(|n| n.contains("残した選択範囲")),
            "{:?}",
            report2.notes
        );
        assert_eq!(report2.dropped_saved_selections, 1, "数も型で返す");
        assert_eq!(
            report.dropped_saved_selections, 1,
            "近傍の縮小で拾われない 1 画素（tiny）だけが外れる"
        );
        assert!(e.undo().unwrap());
        assert_eq!(e.saved_selections().len(), 2, "取り消すと戻る");
        // キャンバスだけの変更（切り落とし）でも大きさが合う
        let mut f = Document::with_tile_size(40, 30, 16).unwrap();
        select(&mut f, 2, 2, 12, 12);
        f.save_selection("a").unwrap();
        f.resize_canvas(60, 50, (5, 5)).unwrap();
        assert_eq!(
            (
                f.saved_selections()[0].mask.width(),
                f.saved_selections()[0].mask.height()
            ),
            (60, 50)
        );
        f.recall_saved_selection(0, SelectionCombine::Replace)
            .unwrap();
    }
}

mod document_smart_resample {
    use pigmentra_core::document::smart_resample::*;
    #[allow(unused_imports)]
    use pigmentra_core::{
        smart::SmartResampling,
        surface::{Growth, Tile},
        CoreError, Rgba8, Surface, TileCoord,
    };

    /// 全ての目標の画素を計算する素朴な版（タイルの飛ばし・一様の埋めを使わない）。
    fn naive(
        source: &Surface,
        w: u32,
        h: u32,
        tile: u32,
        how: SmartResampling,
        normal: bool,
    ) -> Surface {
        let mut out = Surface::new(w, h, tile);
        let xs = axis(source.width(), w, how);
        let ys = axis(source.height(), h, how);
        let mut bytes = vec![0; out.tile_bytes()];
        for ty in 0..out.tile_rows() {
            for tx in 0..out.tile_columns() {
                bytes.fill(0);
                for y in 0..tile.min(h - ty * tile) {
                    for x in 0..tile.min(w - tx * tile) {
                        let p = pixel(
                            source,
                            &xs[(tx * tile + x) as usize],
                            &ys[(ty * tile + y) as usize],
                            normal,
                        )
                        .unwrap();
                        let i = ((y * tile + x) * 4) as usize;
                        bytes[i..i + 4].copy_from_slice(&[p.r, p.g, p.b, p.a]);
                    }
                }
                out.import_tile(TileCoord { x: tx, y: ty }, &bytes, Growth::UNLIMITED)
                    .unwrap();
            }
        }
        out
    }
    /// 一様・ばらばら・無いタイルが混ざり、端のタイルは余白が 0 の元の面。
    fn sparse(w: u32, h: u32, tile: u32, seed: u32) -> Surface {
        let mut s = Surface::new(w, h, tile);
        let mut state = seed;
        let mut next = move || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 16) as u8
        };
        for ty in 0..s.tile_rows() {
            for tx in 0..s.tile_columns() {
                let kind = next() % 4;
                if kind == 0 {
                    continue;
                }
                let mut bytes = vec![0u8; s.tile_bytes()];
                let uniform = [90, 100, 110, 255];
                for y in 0..tile {
                    for x in 0..tile {
                        let inside = tx * tile + x < w && ty * tile + y < h;
                        let i = ((y * tile + x) * 4) as usize;
                        if !inside {
                            continue;
                        }
                        let p = if kind == 1 || kind == 2 {
                            uniform
                        } else {
                            [next(), next(), next(), next()]
                        };
                        bytes[i..i + 4].copy_from_slice(&p);
                    }
                }
                s.import_tile(TileCoord { x: tx, y: ty }, &bytes, Growth::UNLIMITED)
                    .unwrap();
            }
        }
        s
    }
    #[test]
    fn skipping_and_uniform_fill_never_change_the_bytes() {
        for (sw, sh, st) in [(9, 7, 2), (16, 16, 4), (13, 5, 8)] {
            for seed in 0..4 {
                let source = sparse(sw, sh, st, seed);
                for (w, h, tile) in [(9, 7, 2), (5, 3, 4), (26, 20, 8), (40, 33, 16), (3, 11, 2)] {
                    for how in [
                        SmartResampling::Nearest,
                        SmartResampling::Bilinear,
                        SmartResampling::Area,
                    ] {
                        for normal in [false, true] {
                            let fast = surface(&source, w, h, tile, how, normal, u64::MAX).unwrap();
                            let slow = naive(&source, w, h, tile, how, normal);
                            let label =
                                format!("{sw}x{sh}/{st} -> {w}x{h}/{tile} {how:?} seed {seed}");
                            assert_eq!(fast.to_canvas_bytes(), slow.to_canvas_bytes(), "{label}");
                            assert_eq!(fast.allocated_bytes(), slow.allocated_bytes(), "{label}");
                            assert_eq!(fast.tile_coords(), slow.tile_coords(), "{label}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn target_tiles_that_read_only_missing_source_tiles_stay_empty() {
        // 元は左下のタイルだけが塗られている。右上へ向かう目標のタイルは何も読まないので、持たない
        let mut source = Surface::new(8, 8, 4);
        let painted: Vec<u8> = (0..16).flat_map(|_| [7, 8, 9, 255]).collect();
        source
            .import_tile(TileCoord { x: 0, y: 0 }, &painted, Growth::UNLIMITED)
            .unwrap();
        let out = surface(
            &source,
            16,
            16,
            4,
            SmartResampling::Nearest,
            false,
            u64::MAX,
        )
        .unwrap();
        assert!(out.tile_coords().iter().all(|c| c.x < 2 && c.y < 2));
        assert!(out.tile_count() > 0);
    }
}

mod document_snapshot {
    use pigmentra_core::Channel;

    use glam::DVec2;
    #[allow(unused_imports)]
    use pigmentra_core::document::*;
    use pigmentra_core::surface::Tile;
    use pigmentra_core::CoreError;
    use pigmentra_core::TileCoord;
    use pigmentra_core::{BrushSettings, ChannelInfo, ChannelKind, ColorSpace, Rgba8};

    /// レイヤーの Color のタイルの画素の持ち主（共有しているかを `Arc` の同一性で見る）。
    fn buffer(
        doc: &Document,
        layer: LayerId,
        coord: TileCoord,
    ) -> std::sync::Arc<pigmentra_core::tile_cache::TileCell> {
        let surface = doc.layer(layer).unwrap().surface(Channel::Color).unwrap();
        match surface.tiles.get(&coord) {
            Some(Tile::Data(d)) => d.clone(),
            other => panic!("画素のタイルのはず: {other:?}"),
        }
    }
    fn dab(doc: &mut Document, layer: LayerId, x: f64, y: f64, color: Rgba8) {
        let brush = BrushSettings {
            color,
            radius: 6.0,
            ..BrushSettings::default()
        };
        let mut stroke = doc.begin_stroke(layer, &brush).unwrap();
        stroke.add_point(doc, x, y, 1.0, DVec2::ZERO).unwrap();
        doc.end_stroke(stroke).unwrap();
    }

    #[test]
    fn the_snapshot_shares_frozen_tile_buffers_and_the_source_copies_on_its_next_write() {
        let mut doc = Document::with_tile_size(64, 64, 16).unwrap();
        let layer = doc.add_layer("絵").unwrap();
        dab(&mut doc, layer, 5.0, 5.0, Rgba8::new(200, 30, 30, 255));
        dab(&mut doc, layer, 40.0, 40.0, Rgba8::new(30, 30, 200, 255));
        let snap = doc.capture_snapshot().unwrap();
        for coord in [TileCoord::new(0, 0), TileCoord::new(2, 2)] {
            assert!(
                std::sync::Arc::ptr_eq(&buffer(&doc, layer, coord), &buffer(&snap, layer, coord)),
                "{coord:?}: 画素をコピーせず共有する"
            );
        }
        let frozen = snap.composite(snap.bounds()).unwrap();
        // 元が片方のタイルへ書く: 写しの画素は動かず、書かなかったタイルは共有のまま
        dab(&mut doc, layer, 5.0, 5.0, Rgba8::new(10, 240, 10, 255));
        assert_eq!(snap.composite(snap.bounds()).unwrap(), frozen);
        assert_ne!(doc.composite(doc.bounds()).unwrap(), frozen);
        assert!(!std::sync::Arc::ptr_eq(
            &buffer(&doc, layer, TileCoord::new(0, 0)),
            &buffer(&snap, layer, TileCoord::new(0, 0))
        ));
        assert!(std::sync::Arc::ptr_eq(
            &buffer(&doc, layer, TileCoord::new(2, 2)),
            &buffer(&snap, layer, TileCoord::new(2, 2))
        ));
    }

    #[test]
    fn the_snapshot_is_refused_during_a_stroke_and_leaves_the_source_alone() {
        let mut doc = Document::with_tile_size(32, 32, 16).unwrap();
        let layer = doc.add_layer("絵").unwrap();
        let brush = BrushSettings::default();
        let mut stroke = doc.begin_stroke(layer, &brush).unwrap();
        stroke
            .add_point(&mut doc, 8.0, 8.0, 1.0, DVec2::ZERO)
            .unwrap();
        let revision = doc.revision();
        assert!(matches!(
            doc.capture_snapshot(),
            Err(CoreError::StrokeActive)
        ));
        assert_eq!(doc.revision(), revision);
        assert!(doc.has_active_stroke());
        assert!(
            doc.end_stroke(stroke).unwrap().changed,
            "ストロークは続けて終われる"
        );
        assert!(doc.capture_snapshot().is_ok());
    }

    #[test]
    fn a_snapshot_keeps_everything_about_the_document_except_the_history() {
        let mut doc = Document::with_tile_size(32, 32, 16).unwrap();
        let paint = doc.add_layer("絵").unwrap();
        dab(&mut doc, paint, 10.0, 10.0, Rgba8::new(20, 30, 40, 255));
        doc.set_layer_opacity(paint, 0.7, false).unwrap();
        doc.set_layer_clipping(paint, true).unwrap();
        doc.set_channel_opacity(paint, Channel::Color, Some(0.4), false)
            .unwrap();
        doc.add_layer_mask(paint).unwrap();
        doc.set_mask_pixel(paint, 1, 2, 200).unwrap();
        doc.set_layer_mask_density(paint, 0.3, false).unwrap();
        let fill = doc
            .add_fill_layer("塗り", &[(Channel::Color, Rgba8::new(9, 8, 7, 255))], None)
            .unwrap();
        let group = doc.group_layers(&[fill], "組").unwrap();
        doc.set_layer_locks(paint, pigmentra_core::LayerLocks::POSITION)
            .unwrap();
        let user = doc
            .add_channel(ChannelInfo {
                name: "Extra".into(),
                kind: ChannelKind::Scalar,
                color_space: ColorSpace::Linear,
                default: Rgba8::new(5, 5, 5, 255),
            })
            .unwrap();
        doc.set_selection(Some(pigmentra_core::SelectionMask::rectangle(
            &doc, 0, 0, 9, 10,
        )))
        .unwrap();
        doc.set_id_colors(
            pigmentra_core::mesh_maps::IdColorAssignments::new(
                "a".repeat(64),
                [(0, 0x123456)].into_iter().collect(),
            )
            .unwrap(),
            false,
        )
        .unwrap();
        assert!(doc.can_undo());
        let snap = doc.capture_snapshot().unwrap();
        assert_eq!((snap.id(), snap.revision()), (doc.id(), doc.revision()));
        assert_eq!(
            (snap.width(), snap.height(), snap.tile_size()),
            (32, 32, 16)
        );
        assert!(!snap.can_undo() && !snap.can_redo() && snap.history_bytes() == 0);
        assert_eq!(snap.channels(), doc.channels());
        assert_eq!(snap.channel_info(user), doc.channel_info(user));
        assert_eq!(snap.selection().unwrap(), doc.selection().unwrap());
        assert_eq!(snap.id_colors().colors(), doc.id_colors().colors());
        assert_eq!(snap.layers().len(), doc.layers().len());
        for (a, b) in snap.layers().iter().zip(doc.layers()) {
            assert_eq!(
                (
                    a.id(),
                    a.name(),
                    a.parent(),
                    a.opacity(),
                    a.locks(),
                    a.clipping()
                ),
                (
                    b.id(),
                    b.name(),
                    b.parent(),
                    b.opacity(),
                    b.locks(),
                    b.clipping()
                )
            );
        }
        assert_eq!(snap.layer(group).unwrap().name(), "組");
        let mask = snap.layer(paint).unwrap().mask().unwrap();
        assert_eq!(mask.density(), 0.3);
        assert_eq!(
            snap.composite(snap.bounds()).unwrap(),
            doc.composite(doc.bounds()).unwrap()
        );
        for channel in [Channel::Color, Channel::Roughness, user] {
            assert_eq!(
                snap.composite_channel(channel, snap.bounds()).unwrap(),
                doc.composite_channel(channel, doc.bounds()).unwrap()
            );
        }
    }

    #[test]
    fn later_edits_and_undo_of_the_source_do_not_reach_the_snapshot() {
        let mut doc = Document::with_tile_size(32, 32, 16).unwrap();
        let layer = doc.add_layer("絵").unwrap();
        dab(&mut doc, layer, 10.0, 10.0, Rgba8::new(20, 30, 40, 255));
        doc.add_layer_mask(layer).unwrap();
        doc.set_selection(Some(pigmentra_core::SelectionMask::rectangle(
            &doc, 0, 0, 9, 10,
        )))
        .unwrap();
        let snap = doc.capture_snapshot().unwrap();
        let (pixels, selection, revision) = (
            snap.composite(snap.bounds()).unwrap(),
            snap.selection().unwrap().clone(),
            snap.revision(),
        );
        // マスクの画素を直に書く口は履歴を消すので、先に書く（このあとの編集は Undo できる）
        doc.set_mask_pixel(layer, 3, 3, 90).unwrap();
        dab(&mut doc, layer, 20.0, 20.0, Rgba8::new(255, 0, 0, 255));
        doc.set_layer_name(layer, "変えた").unwrap();
        doc.clear_selection().unwrap();
        doc.remove_layer(layer).unwrap();
        assert!(doc.undo().unwrap());
        assert!(doc.undo().unwrap());
        assert_eq!(snap.composite(snap.bounds()).unwrap(), pixels);
        assert_eq!(snap.selection().unwrap(), &selection);
        assert_eq!(snap.layer(layer).unwrap().name(), "絵");
        assert_eq!(snap.revision(), revision);
        assert!(snap.revision() < doc.revision());
        assert!(!snap.can_undo());
    }

    #[test]
    fn a_snapshot_can_be_read_on_another_thread_while_the_source_keeps_painting() {
        fn assert_send<T: Send + 'static>() {}
        assert_send::<Document>();
        let mut doc = Document::with_tile_size(64, 64, 16).unwrap();
        let layer = doc.add_layer("絵").unwrap();
        dab(&mut doc, layer, 10.0, 10.0, Rgba8::new(20, 30, 40, 255));
        let snap = doc.capture_snapshot().unwrap();
        let expected = snap.composite(snap.bounds()).unwrap();
        let reader = std::thread::spawn(move || {
            (0..20).all(|_| snap.composite(snap.bounds()).unwrap() == expected)
        });
        for i in 0..20 {
            dab(
                &mut doc,
                layer,
                10.0 + i as f64,
                10.0,
                Rgba8::new(200, 0, 0, 255),
            );
        }
        assert!(reader.join().unwrap());
    }

    #[test]
    fn the_snapshot_copies_no_pixels_however_large_the_document() {
        let mut doc = Document::with_tile_size(2048, 2048, 128).unwrap();
        let layer = doc.add_layer("絵").unwrap();
        for i in 0..16 {
            dab(
                &mut doc,
                layer,
                64.0 + 128.0 * i as f64,
                64.0 + 128.0 * i as f64,
                Rgba8::new(i as u8 * 10, 90, 30, 255),
            );
        }
        let snap = doc.capture_snapshot().unwrap();
        let shared = snap
            .layer(layer)
            .unwrap()
            .surface(Channel::Color)
            .unwrap()
            .tile_coords()
            .into_iter()
            .filter(|c| std::sync::Arc::ptr_eq(&buffer(&doc, layer, *c), &buffer(&snap, layer, *c)))
            .count();
        assert_eq!(
            shared,
            snap.layer(layer)
                .unwrap()
                .surface(Channel::Color)
                .unwrap()
                .tile_count()
        );
        assert!(shared >= 16);
    }
}

mod document_cache_tests {
    //! タイルの中身をディスクへ逃がしても、文書の操作が同じバイトになること（`tile_cache`）。読めない中身は誤りになり、黙って透明に
    //! しないこと。
    //!
    //! 逃がすのはプロセスの全体の係（`tile_cache::evict_now`）なので、同じ試験の実行ファイルのほかの試験のタイルも逃がす。逃がしても
    //! 同じバイトになるのが約束なので、ほかの試験はそのまま通る（裏の書き手は動かさない: 設定は切のまま、逃がすのは試験が呼ぶ時だけ）。

    use pigmentra_core::brush::{BrushEffect, ColorMix, MixMode};
    use pigmentra_core::document::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2,
        pigmentra_core::adjust::AdjustmentSettings,
        pigmentra_core::brush::{
            Brush, BrushMappedPixel, BrushPixel, BrushSample, BrushSettings, Budgets, StencilPoint,
            StrokeState,
        },
        pigmentra_core::composite::{self, Stack},
        pigmentra_core::effects::{Anchor, AnchorPlacement, FilterEffect, FilterId, FilterTarget},
        pigmentra_core::error::CoreError,
        pigmentra_core::fill_image::Projection,
        pigmentra_core::layer::{ChannelBlend, RasterMask},
        pigmentra_core::math::require_finite,
        pigmentra_core::normal::NormalSettings,
        pigmentra_core::selection::SelectionMask,
        pigmentra_core::surface::{Growth, Surface, Tile},
        pigmentra_core::types::{
            BlendMode, Channel, ChannelInfo, ChannelKind, LayerKind, Rect, Rgba8, RowOrder,
            TileCoord,
        },
        pigmentra_core::Reason,
        std::collections::hash_map::RandomState,
        std::collections::HashMap,
        std::hash::{BuildHasher, Hasher},
    };

    use pigmentra_core::math::simd::{forced, Level};
    use pigmentra_core::tile_cache::{self, CacheSettings};

    /// 全体の係の設定を変える試験を 1 つずつ走らせる鍵。
    static CONFIGURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 全体の係にディスクを使わせる（裏の書き手は起こさない）。返した鍵を持っている間、ほかの試験は設定を変えない。
    fn use_disk() -> std::sync::MutexGuard<'static, ()> {
        let one = CONFIGURING.lock().unwrap_or_else(|e| e.into_inner());
        tile_cache::configure(&CacheSettings {
            enabled: false,
            folder: None,
            memory_limit: u64::MAX,
            disk_limit: 1 << 40,
        });
        one
    }

    /// 読んでいない中身を全部ディスクへ逃がす。
    fn evict_all() {
        tile_cache::evict_now(0);
    }

    /// 乱数の画素のレイヤー（全タイルが画素あり）。
    fn noise(d: &mut Document, id: LayerId, seed: u32) {
        let ts = d.tile_size();
        let n = (ts * ts) as usize;
        for ty in 0..d.height().div_ceil(ts) {
            for tx in 0..d.width().div_ceil(ts) {
                let mut bytes = vec![0u8; n * 4];
                for (i, p) in bytes.chunks_exact_mut(4).enumerate() {
                    let (x, y) = (tx * ts + (i as u32) % ts, ty * ts + (i as u32) / ts);
                    if x >= d.width() || y >= d.height() {
                        continue; // キャンバスの外の余白は 0
                    }
                    let v = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503) ^ seed)
                        .wrapping_mul(2246822519);
                    p.copy_from_slice(&[
                        v as u8,
                        (v >> 8) as u8,
                        (v >> 16) as u8,
                        if v >> 30 == 0 { 0 } else { (v >> 24) as u8 | 1 },
                    ]);
                }
                d.import_tile(id, Channel::Color, TileCoord::new(tx, ty), &bytes)
                    .unwrap();
            }
        }
    }

    fn stroke(d: &mut Document, id: LayerId, brush: &Brush, points: &[(f64, f64)]) {
        let mut s = d.begin_brush_stroke(id, brush).unwrap();
        for &(x, y) in points {
            s.add_point(d, x, y, 0.8, DVec2::ZERO).unwrap();
        }
        d.end_stroke(s).unwrap();
    }

    fn brush(color: Rgba8, radius: f64) -> Brush {
        let mut b = Brush::from(BrushSettings {
            radius,
            hardness: 0.6,
            spacing: 0.15,
            color,
            ..BrushSettings::default()
        });
        b.seed = 3;
        b
    }

    /// 文書の見える状態（全体の合成と、レイヤーごとの Color とマスクの全画素）。
    fn state(d: &Document) -> Vec<Vec<u8>> {
        let mut out = vec![d.composite(d.bounds()).unwrap()];
        for l in d.layers() {
            if let Some(s) = l.surface(Channel::Color) {
                out.push(s.canvas_bytes().unwrap());
            }
            if let Some(m) = l.mask() {
                out.push(m.surface().canvas_bytes().unwrap());
            }
        }
        out
    }

    /// 決まった手順の操作を順に行い、操作ごとの見える状態を返す。`evict` なら操作の前ごとに、全部の中身を逃がす（レイヤー・取り消しの写し・
    /// 保存の写しのどれも）。
    fn scenario(evict: bool) -> Vec<Vec<Vec<u8>>> {
        let spill = |d: &Document| {
            if evict {
                evict_all();
                let on_disk: usize = d
                    .layers()
                    .iter()
                    .filter_map(|l| l.surface(Channel::Color))
                    .map(Surface::evicted_tile_count)
                    .sum();
                assert!(on_disk > 0, "レイヤーのタイルがディスクにある");
            }
        };
        let mut d = Document::with_tile_size(70, 52, 16).unwrap();
        let base = d.add_layer("base").unwrap();
        let mid = d.add_layer("mid").unwrap();
        let top = d.add_layer("top").unwrap();
        noise(&mut d, base, 1);
        noise(&mut d, mid, 2);
        d.clear_history().unwrap();
        let mut states = vec![state(&d)];
        let mut step = |d: &mut Document, f: &mut dyn FnMut(&mut Document)| {
            spill(d);
            f(d);
            states.push(state(d));
        };
        // 塗る・消す・ぼかし・指先・クローン・色の混ぜ
        step(&mut d, &mut |d| {
            stroke(
                d,
                top,
                &brush(Rgba8::new(200, 40, 30, 255), 6.0),
                &[(5.0, 5.0), (40.0, 30.0), (65.0, 8.0)],
            )
        });
        step(&mut d, &mut |d| {
            let mut b = brush(Rgba8::new(0, 0, 0, 255), 5.0);
            b.base.erase = true;
            stroke(d, mid, &b, &[(10.0, 40.0), (50.0, 12.0)]);
        });
        for effect in [
            BrushEffect::Blur { radius: 2 },
            BrushEffect::Smudge { strength: 0.7 },
            BrushEffect::Clone {
                offset: DVec2::new(9.0, -4.0),
            },
        ] {
            step(&mut d, &mut |d| {
                let mut b = brush(Rgba8::new(10, 200, 90, 255), 7.0);
                b.effect = effect;
                stroke(d, mid, &b, &[(20.0, 20.0), (45.0, 35.0), (60.0, 20.0)]);
            });
        }
        step(&mut d, &mut |d| {
            let mut b = brush(Rgba8::new(30, 60, 220, 255), 6.0);
            b.mix = ColorMix {
                mode: MixMode::Mix,
                ..ColorMix::default()
            };
            stroke(d, mid, &b, &[(8.0, 10.0), (30.0, 44.0)]);
        });
        // 選択範囲の中の塗りつぶし・自動選択・マスク
        step(&mut d, &mut |d| {
            let r = SelectionMask::rectangle(d, 12, 9, 50, 41);
            d.set_selection(Some(r)).unwrap();
            d.fill(
                mid,
                Channel::Color,
                Rgba8::new(250, 250, 0, 255),
                0.5,
                None,
                false,
            )
            .unwrap();
            d.clear_selection().unwrap();
        });
        step(&mut d, &mut |d| {
            let wand = SelectionMask::magic_wand(
                d,
                Some(base),
                Channel::Color,
                30,
                20,
                90,
                false,
                u64::MAX,
            )
            .unwrap();
            d.fill(
                top,
                Channel::Color,
                Rgba8::new(0, 120, 255, 255),
                0.7,
                Some(&wand),
                false,
            )
            .unwrap();
        });
        step(&mut d, &mut |d| {
            d.add_layer_mask(mid).unwrap();
            d.fill_mask(
                mid,
                0.6,
                Some(&SelectionMask::rectangle(d, 0, 0, 33, 52)),
                false,
            )
            .unwrap();
        });
        // 取り消し・やり直し
        step(&mut d, &mut |d| {
            assert!(d.undo().unwrap());
            assert!(d.undo().unwrap());
        });
        step(&mut d, &mut |d| assert!(d.redo().unwrap()));
        // 変形・結合
        step(&mut d, &mut |d| {
            let (c, s) = (0.3f64.cos(), 0.3f64.sin());
            let t = Affine2D {
                a: c,
                b: -s,
                c: s,
                d: c,
                tx: 10.0,
                ty: -6.0,
            };
            assert!(d
                .transform_layer(top, t, Resampling::Bilinear, false)
                .unwrap());
        });
        step(&mut d, &mut |d| {
            d.merge_down(top, 255).unwrap();
        });
        step(&mut d, &mut |d| assert!(d.undo().unwrap()));
        // 保存の写しは、元が書いた後も写した時の画素
        let snapshot = d.capture_snapshot().unwrap();
        let frozen = state(&snapshot);
        step(&mut d, &mut |d| {
            stroke(
                d,
                base,
                &brush(Rgba8::new(255, 255, 255, 255), 9.0),
                &[(0.0, 0.0), (69.0, 51.0)],
            )
        });
        spill(&d);
        assert_eq!(state(&snapshot), frozen, "保存の写しは動かない");
        states.push(frozen);
        states
    }

    #[test]
    fn every_operation_gives_the_same_bytes_when_the_tiles_live_on_disk() {
        let _one = use_disk();
        let expected = scenario(false);
        for level in forced::supported() {
            let got = forced::with_level(level, || scenario(true));
            assert_eq!(got.len(), expected.len());
            for (i, (g, e)) in got.iter().zip(&expected).enumerate() {
                assert!(g == e, "{level:?}: 手順 {i} の画素が違う");
            }
        }
        assert!(forced::supported().contains(&Level::Scalar));
    }

    #[test]
    fn an_unreadable_tile_is_an_error_everywhere_and_changes_nothing() {
        let _one = use_disk();
        let mut d = Document::with_tile_size(40, 40, 16).unwrap();
        let below = d.add_layer("below").unwrap();
        let id = d.add_layer("layer").unwrap();
        noise(&mut d, below, 4);
        noise(&mut d, id, 5);
        d.clear_history().unwrap();
        let before_revision = d.revision();
        let surface = d.layer(id).unwrap().surface(Channel::Color).unwrap();
        assert!(surface.evict_tiles_now() > 0);
        surface.fail_tile_reads_for_test();
        let unreadable = Err(CoreError::TileUnreadable);
        assert_eq!(d.composite(d.bounds()).map(|_| ()), unreadable);
        assert_eq!(
            d.composite_pixel(Channel::Color, 3, 3).map(|_| ()),
            unreadable
        );
        let mut buf = vec![0u8; 16 * 16 * 4];
        assert_eq!(
            surface
                .copy_tile(TileCoord::new(0, 0), &mut buf)
                .map(|_| ()),
            unreadable
        );
        assert_eq!(surface.canvas_bytes().map(|_| ()), unreadable);
        assert!(surface.has_unreadable_tiles());
        // 書く操作は断り、何も変えない
        let mut s = d
            .begin_brush_stroke(id, &brush(Rgba8::new(1, 2, 3, 255), 4.0))
            .unwrap();
        assert_eq!(s.add_point(&mut d, 8.0, 8.0, 1.0, DVec2::ZERO), unreadable);
        assert!(!d.has_active_stroke(), "失敗したストロークは取り消す");
        assert_eq!(d.merge_down(id, 255).map(|_| ()), unreadable);
        assert_eq!(
            d.transform_layer(
                id,
                Affine2D::translation(3.0, 1.0),
                Resampling::Nearest,
                false
            )
            .map(|_| ()),
            unreadable
        );
        assert_eq!(
            d.fill(
                id,
                Channel::Color,
                Rgba8::new(9, 9, 9, 255),
                1.0,
                None,
                false
            )
            .map(|_| ()),
            unreadable
        );
        assert_eq!(
            SelectionMask::magic_wand(&d, Some(id), Channel::Color, 1, 1, 10, false, u64::MAX)
                .map(|_| ()),
            unreadable
        );
        assert_eq!(d.revision(), before_revision);
        assert_eq!(d.undo_count(), 0);
        // 読めるレイヤーは読める
        let other = d.layer(below).unwrap().surface(Channel::Color).unwrap();
        assert!(other.canvas_bytes().is_ok());
        assert!(!other.has_unreadable_tiles());
    }

    /// 選択範囲の全タイルの量（座標つき）。
    fn amounts(mask: &SelectionMask) -> Vec<(TileCoord, Vec<u8>)> {
        let n = (mask.tile_size() * mask.tile_size()) as usize;
        mask.tile_coords()
            .into_iter()
            .map(|coord| {
                let mut a = vec![0; n];
                mask.copy_tile(coord, &mut a).unwrap();
                (coord, a)
            })
            .collect()
    }

    #[test]
    fn a_selection_made_from_an_unreadable_surface_is_an_error_not_an_empty_one() {
        let _one = use_disk();
        let d = Document::with_tile_size(40, 40, 16).unwrap();
        let mask = SelectionMask::rectangle(&d, 4, 4, 30, 30);
        assert!(!amounts(&mask).is_empty());
        let surface = pigmentra_core::document::transform::selection_surface(&mask);
        // ディスクへ逃がしていても、読み戻して同じ選択範囲になる
        assert!(surface.evict_tiles_now() > 0);
        let back = pigmentra_core::document::resize::selection_from_surface(&surface).unwrap();
        assert_eq!(amounts(&back), amounts(&mask));
        // 読めないタイルは、選ばれていないことにせず誤りで返す
        assert!(surface.evict_tiles_now() > 0);
        surface.fail_tile_reads_for_test();
        assert_eq!(
            pigmentra_core::document::resize::selection_from_surface(&surface).map(|_| ()),
            Err(CoreError::TileUnreadable)
        );
    }

    #[test]
    fn the_background_writer_moves_what_exceeds_the_limit_and_the_bytes_stay_the_same() {
        let _one = use_disk();
        let mut d = Document::with_tile_size(96, 96, 16).unwrap();
        let id = d.add_layer("layer").unwrap();
        noise(&mut d, id, 9);
        d.clear_history().unwrap();
        let expected = state(&d);
        let surface = |d: &Document| {
            d.layer(id)
                .unwrap()
                .surface(Channel::Color)
                .unwrap()
                .clone()
        };
        // 入にして上限を小さくすると、裏の書き手が使っていない中身から逃がす（ほかの試験の中身も逃がすが、どれも同じバイトのまま）
        tile_cache::configure(&CacheSettings {
            enabled: true,
            folder: None,
            memory_limit: 16 * 16 * 4,
            disk_limit: 1 << 40,
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while surface(&d).evicted_tile_count() == 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "裏の書き手が逃がさない"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // 切ると逃がすのを止める（逃がした分は読むときに戻る）
        tile_cache::configure(&CacheSettings {
            enabled: false,
            folder: None,
            memory_limit: u64::MAX,
            disk_limit: 1 << 40,
        });
        assert!(state(&d) == expected, "逃がしても同じバイト");
        assert!(tile_cache::status().disk_bytes > 0);
    }
}

mod document_memo_tests {
    //! 描いている間の下の覚え（`composite::Memo`）が、描くレイヤーの外の変化で捨てられること。
    //! 描いている間はレイヤーの属性・並び・画素の編集はどれも断られるので、外の変化の道は変化の記録（`Journal::mark`）への直の印で作る
    //! （入力のマップを替える・Live Link のように、断られずに合成を変える道の代わり）。

    use pigmentra_core::document::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2,
        pigmentra_core::adjust::AdjustmentSettings,
        pigmentra_core::brush::{
            Brush, BrushMappedPixel, BrushPixel, BrushSample, BrushSettings, Budgets, StencilPoint,
            StrokeState,
        },
        pigmentra_core::composite::{self, Stack},
        pigmentra_core::effects::{Anchor, AnchorPlacement, FilterEffect, FilterId, FilterTarget},
        pigmentra_core::error::CoreError,
        pigmentra_core::fill_image::Projection,
        pigmentra_core::layer::{ChannelBlend, RasterMask},
        pigmentra_core::math::require_finite,
        pigmentra_core::normal::NormalSettings,
        pigmentra_core::selection::SelectionMask,
        pigmentra_core::surface::{Growth, Surface, Tile},
        pigmentra_core::types::{
            BlendMode, Channel, ChannelInfo, ChannelKind, LayerKind, Rect, Rgba8, RowOrder,
            TileCoord,
        },
        pigmentra_core::Reason,
        std::collections::hash_map::RandomState,
        std::collections::HashMap,
        std::hash::{BuildHasher, Hasher},
    };

    fn painted() -> (Document, LayerId, LayerId) {
        let mut d = Document::with_tile_size(48, 32, 16).unwrap();
        let below = d.add_layer("below").unwrap();
        let above = d.add_layer("above").unwrap();
        for y in 0..32 {
            for x in 0..48 {
                d.set_pixel(below, x, y, Rgba8::new(40, 90, 200, 255))
                    .unwrap();
            }
        }
        d.set_pixel(above, 3, 3, Rgba8::new(255, 0, 0, 255))
            .unwrap();
        d.clear_history().unwrap();
        (d, below, above)
    }

    fn dab(d: &mut Document, layer: LayerId) -> Stroke {
        let brush = BrushSettings {
            radius: 4.0,
            hardness: 1.0,
            color: Rgba8::new(255, 255, 0, 255),
            ..BrushSettings::default()
        };
        let mut s = d
            .begin_brush_stroke(
                layer,
                &pigmentra_core::Brush::simple(brush, pigmentra_core::PressureSwitches::NONE),
            )
            .unwrap();
        s.add_point(d, 20.0, 12.0, 1.0, DVec2::ZERO).unwrap();
        s
    }

    #[test]
    fn the_stroke_own_writes_keep_the_memory_but_any_other_mark_drops_it() {
        let (mut d, below, _above) = painted();
        let s = dab(&mut d, below);
        let _ = d.composite_channel(Channel::Color, d.bounds()).unwrap();
        let kept = d.composite_memo_stats();
        assert!(kept.tiles > 0, "手を付けたタイルを覚えた");
        // 描き続ける（自分の面への書き込みは、覚えを捨てない）
        let mut s = s;
        s.add_point(&mut d, 22.0, 13.0, 1.0, DVec2::ZERO).unwrap();
        let _ = d.composite_channel(Channel::Color, d.bounds()).unwrap();
        let after = d.composite_memo_stats();
        assert!(after.hits > kept.hits, "覚えから続けた");
        assert!(after.tiles >= kept.tiles);
        // ほかの変化（外の印）で、次の合成は覚えを作り直す
        let before = d.composite_memo_stats().built;
        d.journal.mark(Channel::Color, TileCoord::new(1, 0));
        let _ = d.composite_channel(Channel::Color, d.bounds()).unwrap();
        assert!(
            d.composite_memo_stats().built > before,
            "外の印のあとは作り直す"
        );
        d.end_stroke(s).unwrap();
        assert_eq!(d.composite_memo_stats().tiles, 0, "確定したら手放す");
    }

    #[test]
    fn cancelling_the_stroke_drops_the_memory_and_its_bytes_stay_in_the_budget() {
        let (mut d, below, _) = painted();
        d.set_stroke_budget_bytes(1 << 20).unwrap();
        let s = dab(&mut d, below);
        let _ = d.composite_channel(Channel::Color, d.bounds()).unwrap();
        let st = d.composite_memo_stats();
        assert!(st.tiles > 0);
        // 覚えのバイト数は、ストロークの予算から巻き戻し用の写しを引いた残りに収まる
        let rollback = d.active_stroke_stats().unwrap().rollback_bytes;
        assert!(st.bytes + rollback <= 1 << 20);
        d.cancel_stroke(s);
        assert_eq!(d.composite_memo_stats().tiles, 0);
    }
}

mod effects_catalog {
    use pigmentra_core::effects::catalog::*;
    use pigmentra_core::generator::Kind as G;
    #[allow(unused_imports)]
    use {
        pigmentra_core::adjust::{
            AdjustmentSettings, AdjustmentType, BalanceRange, BrightnessContrast, ColorAdjust,
            ColorBalance, Posterize, Threshold,
        },
        pigmentra_core::effects::EffectSettings,
        pigmentra_core::error::CoreError,
        pigmentra_core::filter,
        pigmentra_core::generator::{
            self, Blend, CellOutput, FractalMode, GrungePreset, NoiseBasis, NoiseSpace,
            ProceduralSpace,
        },
        pigmentra_core::ranges,
        pigmentra_core::Reason,
        std::collections::BTreeMap,
        std::sync::OnceLock,
    };

    fn given(items: &[(&str, ParamValue)]) -> BTreeMap<String, ParamValue> {
        items
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    fn num_v(v: f64) -> ParamValue {
        ParamValue::Number(v)
    }

    #[test]
    fn every_parameter_has_a_default_inside_its_own_type() {
        for kind in kinds() {
            if !kind.addable {
                assert!(
                    kind.params.is_empty(),
                    "{} は足せないので欄を持たない",
                    kind.id
                );
                assert!(
                    !kind.opaque.is_empty(),
                    "{} は足せない理由の中身を挙げる",
                    kind.id
                );
            }
            assert!(kind.stack || kind.adjustment, "{}", kind.id);
            for param in &kind.params {
                check_value(param, &param.default)
                    .unwrap_or_else(|e| panic!("{}.{} の既定が型の外: {e}", kind.id, param.name));
            }
            let names: std::collections::HashSet<_> = kind.params.iter().map(|p| p.name).collect();
            assert_eq!(
                names.len(),
                kind.params.len(),
                "{} の欄の名前が重なっている",
                kind.id
            );
        }
        let ids: std::collections::HashSet<_> = kinds().iter().map(|k| k.id).collect();
        assert_eq!(ids.len(), kinds().len());
    }

    #[test]
    fn every_addable_kind_builds_from_defaults_and_reads_back_the_same_values() {
        for kind in kinds().iter().filter(|k| k.addable) {
            let defaults: Vec<(&str, ParamValue)> = kind
                .params
                .iter()
                .map(|p| (p.name, p.default.clone()))
                .collect();
            if kind.stack {
                let s = EffectSettings::from_catalog(kind.id, &BTreeMap::new())
                    .unwrap_or_else(|e| panic!("{}: {e}", kind.id));
                assert_eq!(s.kind_id(), kind.id);
                assert_eq!(s.catalog_values(), defaults, "{}", kind.id);
                // 読んだ値をそのまま渡し直すと同じ設定
                let again = EffectSettings::from_catalog(kind.id, &given(&defaults)).unwrap();
                assert_eq!(again, s, "{}", kind.id);
                assert_eq!(
                    s.with_catalog_values(&BTreeMap::new()).unwrap(),
                    s,
                    "{}",
                    kind.id
                );
                assert_eq!(s.is_generator(), kind.generator, "{}", kind.id);
            }
            if kind.adjustment {
                let a = AdjustmentSettings::from_catalog(kind.id, &BTreeMap::new())
                    .unwrap_or_else(|e| panic!("{}: {e}", kind.id));
                assert_eq!(a.kind_id(), kind.id);
                assert_eq!(a.catalog_values(), defaults, "{}", kind.id);
                assert_eq!(
                    AdjustmentSettings::from_catalog(kind.id, &given(&defaults)).unwrap(),
                    a,
                    "{}",
                    kind.id
                );
            }
        }
    }

    #[test]
    fn defaults_are_the_settings_a_new_effect_gets() {
        assert_eq!(
            EffectSettings::from_catalog("blur", &BTreeMap::new()).unwrap(),
            EffectSettings::blur(4)
        );
        assert_eq!(
            EffectSettings::from_catalog("sharpen", &BTreeMap::new()).unwrap(),
            EffectSettings::sharpen(2, 1.0, 0)
        );
        assert_eq!(
            EffectSettings::from_catalog("edge_wear", &BTreeMap::new()).unwrap(),
            EffectSettings::generator(generator::Settings::new(G::EdgeWear))
        );
        assert_eq!(
            EffectSettings::from_catalog("grunge", &BTreeMap::new()).unwrap(),
            EffectSettings::generator(generator::Settings::new(G::Grunge))
        );
        assert_eq!(
            AdjustmentSettings::from_catalog("levels", &BTreeMap::new()).unwrap(),
            AdjustmentSettings::levels(0.0, 1.0, 1.0, 0.0, 1.0).unwrap()
        );
    }

    /// 範囲の外は欄ごとに断る（切り詰めない）。どの欄も、範囲のすぐ外の値を表が断る。そして組む道（表を通さない）でも、core の検査が
    /// 同じ値を断る（表と検査が同じ定義を使っている）。
    #[test]
    fn values_just_outside_a_range_are_refused_by_the_table_and_by_the_core_check() {
        for kind in kinds().iter().filter(|k| k.addable) {
            for param in &kind.params {
                let (lo, hi, step): (f64, f64, f64) = match &param.ty {
                    ParamType::Integer { min, max } => (*min as f64, *max as f64, 1.0),
                    ParamType::Number { min, max } => (*min, *max, 1e-3),
                    _ => continue,
                };
                // 欄の型が扱える端（i32 のシードは範囲の外が f64 でも表せる）
                for outside in [lo - step, hi + step] {
                    let err = if kind.stack {
                        EffectSettings::from_catalog(
                            kind.id,
                            &given(&[(param.name, num_v(outside))]),
                        )
                        .unwrap_err()
                    } else {
                        AdjustmentSettings::from_catalog(
                            kind.id,
                            &given(&[(param.name, num_v(outside))]),
                        )
                        .unwrap_err()
                    };
                    assert!(
                        matches!(err, ParamError::OutOfRange { name, .. } if name == param.name),
                        "{}.{} = {outside}: {err}",
                        kind.id,
                        param.name
                    );
                    // 表の検査を通さずに組むと、core の検査が断る
                    let mut bag = default_bag(kind.id);
                    bag.insert(param.name, num_v(outside));
                    let built = if kind.stack {
                        build_stack(kind.id, &bag, None).map(|_| ())
                    } else {
                        build_adjustment(kind.id, &bag).map(|_| ())
                    };
                    // シードは i32 へ丸めるので範囲の外が通る（型が範囲）。それ以外は core が断る
                    let is_seed = matches!(param.ty, ParamType::Integer { min, .. } if min == i64::from(i32::MIN));
                    // 負の値は符号なしの欄へ丸められて（0）範囲に入るので、表の検査だけが断る
                    let negative_into_unsigned = matches!(param.ty, ParamType::Integer { min, .. } if min >= 0)
                        && outside < 0.0;
                    if !is_seed && !negative_into_unsigned {
                        assert!(
                            matches!(built, Err(ParamError::Refused(_))),
                            "{}.{} = {outside} を core が断らない: {built:?}",
                            kind.id,
                            param.name
                        );
                    }
                }
                // 範囲の端そのものは、表は断らない（組み合わせの条件で断られることはある）
                for edge in [lo, hi] {
                    let r = if kind.stack {
                        EffectSettings::from_catalog(kind.id, &given(&[(param.name, num_v(edge))]))
                            .map(|_| ())
                    } else {
                        AdjustmentSettings::from_catalog(
                            kind.id,
                            &given(&[(param.name, num_v(edge))]),
                        )
                        .map(|_| ())
                    };
                    assert!(
                        matches!(r, Ok(()) | Err(ParamError::Refused(_))),
                        "{}.{} の端 {edge}: {r:?}",
                        kind.id,
                        param.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_edges_of_single_parameters_build_when_nothing_else_conflicts() {
        let blur = |r: f64| EffectSettings::from_catalog("blur", &given(&[("radius", num_v(r))]));
        assert!(blur(1.0).is_ok() && blur(256.0).is_ok());
        assert!(blur(0.0).is_err() && blur(257.0).is_err());
        assert!(matches!(
            blur(2.5),
            Err(ParamError::NotInteger { name: "radius" })
        ));
        let thr =
            |v: f64| AdjustmentSettings::from_catalog("threshold", &given(&[("level", num_v(v))]));
        assert!(thr(1.0).is_ok() && thr(255.0).is_ok() && thr(0.0).is_err());
        let post =
            |v: f64| AdjustmentSettings::from_catalog("posterize", &given(&[("levels", num_v(v))]));
        assert!(post(2.0).is_ok() && post(255.0).is_ok() && post(1.0).is_err());
        let balance = |v: f64| {
            AdjustmentSettings::from_catalog(
                "color_balance",
                &given(&[("midtones_cyan_red", num_v(v))]),
            )
        };
        assert!(balance(-100.0).is_ok() && balance(100.0).is_ok() && balance(100.5).is_err());
    }

    #[test]
    fn combinations_the_core_check_refuses_are_reported_as_refused() {
        // レベル補正は入力の幅が 1/255 以上
        let r = AdjustmentSettings::from_catalog(
            "levels",
            &given(&[("input_black", num_v(0.5)), ("input_white", num_v(0.5))]),
        );
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        let r = EffectSettings::from_catalog(
            "levels",
            &given(&[("input_black", num_v(0.5)), ("input_white", num_v(0.5))]),
        );
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        // Generator は高さが低さより 0.001 以上上
        let r = EffectSettings::from_catalog(
            "dirt",
            &given(&[("low", num_v(0.5)), ("high", num_v(0.5))]),
        );
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        // 方向は零ベクトルにできない
        let r = EffectSettings::from_catalog(
            "direction",
            &given(&[
                ("direction_x", num_v(0.0)),
                ("direction_y", num_v(0.0)),
                ("direction_z", num_v(0.0)),
            ]),
        );
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        // セルの出力は Worley だけ
        let r = EffectSettings::from_catalog(
            "procedural_noise",
            &given(&[("cell_output", ParamValue::Choice("f2".into()))]),
        );
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        let ok = EffectSettings::from_catalog(
            "procedural_noise",
            &given(&[
                ("basis", ParamValue::Choice("worley".into())),
                ("cell_output", ParamValue::Choice("f2".into())),
            ]),
        );
        assert!(ok.is_ok(), "{ok:?}");
        // アイランドごとのばらつきは最小が最大を超えられない（等しいのはアイランドによらず同じ値）
        let island = |min: f64, max: f64| {
            EffectSettings::from_catalog(
                "uv_island_variation",
                &given(&[("min", num_v(min)), ("max", num_v(max))]),
            )
        };
        let r = island(0.6, 0.4);
        assert!(matches!(r, Err(ParamError::Refused(_))), "{r:?}");
        assert!(island(0.4, 0.4).is_ok() && island(0.0, 1.0).is_ok());
        assert!(matches!(
            island(0.0, 1.5),
            Err(ParamError::OutOfRange { name: "max", .. })
        ));
    }

    #[test]
    fn wrong_names_types_and_options_are_told_apart() {
        let e = |kind: &str, items: &[(&str, ParamValue)]| {
            EffectSettings::from_catalog(kind, &given(items)).unwrap_err()
        };
        assert!(matches!(e("nope", &[]), ParamError::UnknownKind(_)));
        assert!(matches!(
            e("blur", &[("size", num_v(1.0))]),
            ParamError::UnknownParam { .. }
        ));
        assert!(matches!(
            e("blur", &[("radius", ParamValue::Bool(true))]),
            ParamError::WrongType { name: "radius", .. }
        ));
        assert!(matches!(
            e("edge_wear", &[("blend", ParamValue::Choice("xor".into()))]),
            ParamError::UnknownOption { name: "blend", .. }
        ));
        assert!(matches!(
            e("edge_wear", &[("invert", num_v(1.0))]),
            ParamError::WrongType { name: "invert", .. }
        ));
        assert!(matches!(
            e("noise", &[("amount", num_v(f64::NAN))]),
            ParamError::OutOfRange { name: "amount", .. }
        ));
        // 使い方が違う種類
        assert!(matches!(
            EffectSettings::from_catalog("hue_saturation", &BTreeMap::new()),
            Err(ParamError::WrongTarget {
                adjustment: false,
                ..
            })
        ));
        assert!(matches!(
            AdjustmentSettings::from_catalog("blur", &BTreeMap::new()),
            Err(ParamError::WrongTarget {
                adjustment: true,
                ..
            })
        ));
        // 足せない種類
        for id in [
            "gradient_map",
            "tone_curve",
            "shape_gradient",
            "id_color",
            "anchor",
        ] {
            assert!(
                matches!(
                    EffectSettings::from_catalog(id, &BTreeMap::new()),
                    Err(ParamError::NotEditable { .. })
                ),
                "{id}"
            );
        }
        assert!(matches!(
            AdjustmentSettings::from_catalog("tone_curve", &BTreeMap::new()),
            Err(ParamError::NotEditable { .. })
        ));
    }

    #[test]
    fn an_existing_effect_with_a_list_part_is_readable_and_keeps_that_part() {
        let tone = EffectSettings::from_color_adjust(
            ColorAdjust::default_for(AdjustmentType::ToneCurve).unwrap(),
        );
        assert_eq!(tone.kind_id(), "tone_curve");
        assert_eq!(tone.opaque_parts(), &["curves"]);
        assert!(tone.catalog_values().is_empty());
        assert_eq!(tone.with_catalog_values(&BTreeMap::new()).unwrap(), tone);
        assert!(matches!(
            tone.with_catalog_values(&given(&[("x", num_v(1.0))])),
            Err(ParamError::NotEditable { kind: "tone_curve" })
        ));
        let gmap = EffectSettings::from_color_adjust(
            ColorAdjust::default_for(AdjustmentType::GradientMap).unwrap(),
        );
        assert_eq!(gmap.kind_id(), "gradient_map");
        assert_eq!(gmap.opaque_parts(), &["ramp"]);
        let anchor = EffectSettings::generator(generator::Settings::new(G::Anchor));
        assert_eq!(anchor.kind_id(), "anchor");
        assert_eq!(anchor.opaque_parts(), &["anchor"]);
        // 画像の段は画像の参照（プロジェクトの画像）を持つので、値の欄では足せず、変えられない
        let mut g = generator::Settings::new(G::Image);
        g.image.image = 7;
        let image = EffectSettings::generator(g);
        assert_eq!(image.kind_id(), "image");
        assert_eq!(image.opaque_parts(), &["image", "projection", "component"]);
        assert!(image.catalog_values().is_empty());
        assert_eq!(image.with_catalog_values(&BTreeMap::new()).unwrap(), image);
        assert!(matches!(
            image.with_catalog_values(&given(&[("invert", ParamValue::Bool(true))])),
            Err(ParamError::NotEditable { kind: "image" })
        ));
        assert!(matches!(
            EffectSettings::from_catalog("image", &BTreeMap::new()),
            Err(ParamError::NotEditable { kind: "image" })
        ));
        let adjust = AdjustmentSettings::gradient_map(pigmentra_core::GradientMap::new(
            generator::Ramp::default(),
            true,
        ));
        assert_eq!(adjust.kind_id(), "gradient_map");
        assert_eq!(adjust.opaque_parts(), &["ramp"]);
    }

    #[test]
    fn changing_values_keeps_the_pinned_maps_of_a_generator() {
        let mut g = generator::Settings::new(G::EdgeWear);
        let key = "a".repeat(64);
        g.pins.insert(generator::MapKind::Curvature, key.clone());
        let existing = EffectSettings::generator(g);
        let changed = existing
            .with_catalog_values(&given(&[("low", num_v(0.1))]))
            .unwrap();
        let g = changed.generator_settings().unwrap();
        assert_eq!(g.low, 0.1);
        assert_eq!(g.pins.get(&generator::MapKind::Curvature), Some(&key));
        // 渡さなかった欄は今の値のまま
        assert_eq!(g.high, 0.3);
    }

    #[test]
    fn changing_the_grunge_preset_takes_the_presets_size_and_levels_unless_given() {
        let stain = EffectSettings::from_catalog("grunge", &BTreeMap::new()).unwrap();
        let peeling = stain
            .with_catalog_values(&given(&[("preset", ParamValue::Choice("peeling".into()))]))
            .unwrap();
        let g = peeling.generator_settings().unwrap();
        assert_eq!(g.procedural.preset, GrungePreset::Peeling);
        assert_eq!(g.procedural.scale, GrungePreset::Peeling.default_scale());
        assert_eq!((g.low, g.high), GrungePreset::Peeling.default_levels());
        // 一緒に渡した値が先
        let explicit = stain
            .with_catalog_values(&given(&[
                ("preset", ParamValue::Choice("peeling".into())),
                ("scale", num_v(0.5)),
            ]))
            .unwrap();
        assert_eq!(explicit.generator_settings().unwrap().procedural.scale, 0.5);
        // 同じプリセットなら何も変えない
        let same = peeling
            .with_catalog_values(&given(&[("preset", ParamValue::Choice("peeling".into()))]))
            .unwrap();
        assert_eq!(same, peeling);
    }

    #[test]
    fn a_kind_table_row_exists_for_every_generator_kind_and_adjustment_type() {
        for kind in [
            G::EdgeWear,
            G::Dirt,
            G::PositionGradient,
            G::Thickness,
            G::Direction,
            G::ShapeGradient,
            G::IdColor,
            G::Anchor,
            G::Noise,
            G::Grunge,
            G::Pattern,
            G::Light,
            G::MaskBuilder,
            G::Image,
            G::UvIslandVariation,
        ] {
            let id = generator_kind_id(kind);
            let row = pigmentra_core::effects::catalog::kind(id)
                .unwrap_or_else(|| panic!("{id} が表に無い"));
            assert!(row.generator && row.stack && !row.adjustment, "{id}");
            // マップを読まない（無くても値を出す）のはノイズ・グランジ・模様。画像の段は投影しだい（UV は読まない）。
            // アイランドごとのばらつきはモデル（UV アイランドの図）を読み、無ければ入力のまま通す
            assert_eq!(
                row.needs_maps,
                !kind.is_procedural() && kind != G::Pattern && kind != G::Image,
                "{id}"
            );
        }
        for t in [
            AdjustmentType::Invert,
            AdjustmentType::Levels,
            AdjustmentType::HueSaturation,
            AdjustmentType::GradientMap,
            AdjustmentType::ToneCurve,
            AdjustmentType::ColorBalance,
            AdjustmentType::BrightnessContrast,
            AdjustmentType::Threshold,
            AdjustmentType::Posterize,
        ] {
            let settings = match ColorAdjust::default_for(t) {
                Some(c) => c.into_settings(),
                None => default_adjustment(match t {
                    AdjustmentType::Invert => "invert",
                    AdjustmentType::Levels => "levels",
                    _ => "hue_saturation",
                })
                .unwrap(),
            };
            let row = pigmentra_core::effects::catalog::kind(settings.kind_id())
                .unwrap_or_else(|| panic!("{t:?} が表に無い"));
            assert!(row.adjustment, "{}", row.id);
        }
    }

    #[test]
    fn a_built_effect_can_be_added_to_a_document_and_read_back() {
        use pigmentra_core::effects::{FilterSpec, FilterTarget};
        let mut doc = pigmentra_core::Document::new(16, 16).unwrap();
        let layer = doc.add_layer("a").unwrap();
        for kind in kinds().iter().filter(|k| k.addable && k.stack) {
            let settings = EffectSettings::from_catalog(kind.id, &BTreeMap::new()).unwrap();
            let id = doc
                .add_filter(
                    layer,
                    FilterTarget::Content,
                    FilterSpec::new(settings.clone()),
                )
                .unwrap_or_else(|e| panic!("{}: {e}", kind.id));
            let (_, effect, _) = doc.find_filter(id).unwrap();
            assert_eq!(effect.settings(), &settings, "{}", kind.id);
        }
    }

    #[test]
    fn the_rust_only_kinds_are_the_ones_unity_cannot_read() {
        let rust_only: Vec<&str> = kinds()
            .iter()
            .filter(|k| k.rust_only)
            .map(|k| k.id)
            .collect();
        assert_eq!(
            rust_only,
            [
                "gradient_map",
                "tone_curve",
                "color_balance",
                "brightness_contrast",
                "threshold",
                "posterize",
                "procedural_noise",
                "grunge",
                "histogram_scan",
                "histogram_range",
                "slope_blur",
                "directional_blur",
                "warp",
                "morphology",
                "edge_detect",
                "high_pass",
                "median",
                "glow",
                "pattern",
                "light",
                "mask_builder",
                "image",
                "uv_island_variation"
            ]
        );
    }
}

mod fill_image_cancellation_tests {
    //! 専用の単一 Rayon ワーカーで取消確認の順序を固定する。製品ビルドには入らない。
    use pigmentra_core::fill_image::*;
    #[allow(unused_imports)]
    use std::sync::atomic::{AtomicBool, Ordering};

    use pigmentra_core::fill_image::cancellation_hooks::SCHEDULE;

    fn check(
        expected_checks: usize,
        trips: &[usize],
        run: impl Fn(&AtomicBool) -> Result<(), FillError> + Send + Sync,
    ) {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        pool.install(|| {
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    SCHEDULE.set(None);
                }
            }
            let _reset = Reset;
            let flag = AtomicBool::new(false);
            SCHEDULE.set(Some((0, usize::MAX)));
            assert_eq!(run(&flag), Ok(()));
            assert_eq!(
                SCHEDULE.get().unwrap().0,
                expected_checks,
                "行・段・256画素ごとの取消確認がある"
            );
            for &trip in trips {
                flag.store(false, Ordering::Relaxed);
                SCHEDULE.set(Some((0, trip)));
                assert_eq!(
                    run(&flag),
                    Err(FillError::Canceled),
                    "確認 {trip} で途中の出力を返さない"
                );
                assert_eq!(
                    SCHEDULE.get().unwrap().0,
                    trip,
                    "確認 {trip} の後の行・段へ進まない"
                );
            }
        });
    }

    #[test]
    fn cancellation_during_mip_build_stops_early_without_a_chain() {
        let pixels = vec![127; 64 * 64 * 4];
        // 入口・出口 + 6段 + 各段の32+16+8+4+2+1行。
        // 4回目は最初の段の2行目、36回目は2段目の先頭行。
        check(71, &[4, 36], |flag| {
            ImageMipChain::build(
                &pixels,
                64,
                64,
                Conversion::None,
                false,
                u64::MAX,
                Some(flag),
            )
            .map(|_| ())
        });
    }

    #[test]
    fn cancellation_during_geometry_bake_stops_early_without_maps() {
        use glam::{Vec2, Vec3};
        use pigmentra_core::geometry::{SurfaceGeometry, SurfaceTriangle, DEFAULT_WELD_TOLERANCE};
        let triangle =
            || SurfaceTriangle::new(Vec3::ZERO, Vec3::X, Vec3::Y, Vec2::ZERO, Vec2::X, Vec2::Y);
        let geometry =
            SurfaceGeometry::new(vec![triangle(), triangle()], 1, DEFAULT_WELD_TOLERANCE).unwrap();
        // 入口・出口 + 2三角形 × (三角形の入口 + 8行)。
        check(20, &[4, 12], |flag| {
            ModelMaps::from_geometry(
                &geometry,
                8,
                8,
                &pigmentra_core::geometry::MaterialSet::one(0),
                u64::MAX,
                u64::MAX,
                Some(flag),
            )
            .map(|_| ())
        });
    }

    #[test]
    fn cancellation_during_render_returns_no_partial_image() {
        let pixels = vec![127; 4 * 4 * 4];
        let image =
            ImageMipChain::build(&pixels, 4, 4, Conversion::None, false, u64::MAX, None).unwrap();
        let sampler = FillSampler::bind(FillInput {
            width: 1024,
            height: 4,
            image: Some(&image),
            ..FillInput::default()
        })
        .unwrap();
        // 入口・出口 + 4行 × (行頭 + 256画素ごとに4回)。4回目は256画素を処理した後。
        check(22, &[4, 8], |flag| {
            sampler
                .render(0, 0, 1024, 4, u64::MAX, Some(flag))
                .map(|_| ())
        });
    }

    #[test]
    fn cancellation_during_decal_values_returns_no_partial_image() {
        let sampler = FillSampler::bind(FillInput {
            width: 1024,
            height: 4,
            projection: Projection {
                mode: ProjectionMode::Decal,
                ..Projection::default()
            },
            ..FillInput::default()
        })
        .unwrap();
        let values = vec![127; 1024 * 4 * 4];
        check(22, &[4, 8], |flag| {
            sampler
                .render_decal_values(0, 0, 1024, 4, &values, u64::MAX, Some(flag))
                .map(|_| ())
        });
    }
}

mod filter_generated {
    use pigmentra_core::filter::generated::*;

    fn collect(alpha: &[u8], all: bool) -> Vec<(usize, usize)> {
        let row: Vec<u8> = alpha.iter().flat_map(|a| [7, 8, 9, *a]).collect();
        let mut v = Vec::new();
        spans(&row, all, |s, e| v.push((s, e)));
        v
    }

    #[test]
    fn spans_cover_every_opaque_pixel_and_join_short_gaps() {
        assert_eq!(collect(&[], false), vec![]);
        assert_eq!(collect(&[0; 40], false), vec![]);
        assert_eq!(collect(&[0; 40], true), vec![(0, 40)]);
        let mut a = vec![0u8; 100];
        for i in [3, 4, 10, 40, 41, 42, 99] {
            a[i] = 1;
        }
        // 4 → 10 は 5 画素の隙間でつなぐ、10 → 40 は 29 画素で分ける、42 → 99 も分ける
        assert_eq!(collect(&a, false), vec![(3, 11), (40, 43), (99, 100)]);
        assert_eq!(collect(&a, true), vec![(0, 100)]);
        // 隙間がちょうど GAP − 1 ならつなぎ、GAP なら分ける
        let mut b = vec![0u8; 40];
        b[0] = 255;
        b[GAP] = 255;
        b[2 * GAP + 1] = 255;
        assert_eq!(
            collect(&b, false),
            vec![(0, GAP + 1), (2 * GAP + 1, 2 * GAP + 2)]
        );
    }

    // ───────── 行の評価が 1 画素ずつの評価と同じバイト ─────────

    use pigmentra_core::filter::{
        evaluate, GeneratorBlend, GeneratorInput, Image, Options, Settings, Stage,
    };
    use pigmentra_core::filter::{Generated, ValueType};
    use pigmentra_core::generator::{
        self, anchor, BoundGenerator, ColorStop, GrungePreset, Kind, LuminanceCorrection, Map,
        MapKind, MapState, MixMode, NoiseSpace, OpacityStop, ProceduralSpace, Ramp, Shape,
    };
    use pigmentra_core::math::simd;
    use pigmentra_core::Rect;

    const KEY: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const W: u32 = 45;
    const H: u32 = 23;

    /// 位置・向き・スカラー・ID のマップ（値がなめらかな所と飛ぶ所、被覆 0 の画素がある）と、入力の画像（透明な画素の連なり・短い隙間がある）。
    struct Scene {
        vector: Vec<u16>,
        normal: Vec<u16>,
        scalar: Vec<u16>,
        id: Vec<u16>,
        cover: Vec<u8>,
        input: Vec<u8>,
    }
    impl Scene {
        fn new() -> Self {
            let mut state = 0x2468_ace1u32;
            let mut next = move || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state >> 8
            };
            let mut s = Scene {
                vector: vec![],
                normal: vec![],
                scalar: vec![],
                id: vec![],
                cover: vec![],
                input: vec![],
            };
            for y in 0..H {
                for x in 0..W {
                    let jump = (x * 2 + y) % 11 == 0;
                    s.vector.extend([
                        (if jump {
                            next() % 65536
                        } else {
                            x * 1400 + y * 70
                        }) as u16,
                        (if jump {
                            next() % 65536
                        } else {
                            y * 2800 + x * 30
                        }) as u16,
                        ((x * 13 + y * 7) % 50 * 1300) as u16,
                    ]);
                    s.normal.extend([
                        (28000 + (x * 900) % 12000) as u16,
                        (38000 + (y * 700) % 12000) as u16,
                        (21000 + ((x + y) * 400) % 22000) as u16,
                    ]);
                    s.scalar.push(((x * 1700 + y * 900) % 65536) as u16);
                    // ID: 3 色の帯（どれかが選ぶ色に当たる）
                    let band = [[65535u16, 0, 0], [0, 65535, 0], [4112, 8224, 12336]]
                        [(x / 7 % 3) as usize];
                    s.id.extend(band);
                    s.cover.push(u8::from(!(x * 5 + y * 3).is_multiple_of(17)));
                    // 透明: 長い連なり（行の左の 1/3 の一部）と、短い隙間
                    let alpha = if (y % 4 == 1 && x < W / 3) || (x + y) % 9 == 0 {
                        0
                    } else if (x + y) % 5 == 0 {
                        255
                    } else {
                        (next() % 256) as u8
                    };
                    s.input.extend([
                        (next() % 256) as u8,
                        (next() % 256) as u8,
                        (next() % 256) as u8,
                        alpha,
                    ]);
                }
            }
            // 全部透明な行を 1 つ
            for x in 0..W as usize {
                s.input[(3 * W as usize + x) * 4 + 3] = 0;
            }
            s
        }
        fn map<'a>(&'a self, kind: MapKind, data: &'a [u16]) -> Map<'a> {
            Map {
                kind,
                width: W,
                height: H,
                data,
                coverage: &self.cover,
                bounds_min: [-1., -2., -3.],
                bounds_max: [2., 3., 1.],
                condition_key: KEY,
                state: MapState::Current,
            }
        }
        fn maps(&self) -> Vec<Map<'_>> {
            vec![
                self.map(MapKind::Position, &self.vector),
                self.map(MapKind::WorldNormal, &self.normal),
                self.map(MapKind::BentNormal, &self.normal),
                self.map(MapKind::Curvature, &self.scalar),
                self.map(MapKind::AmbientOcclusion, &self.scalar),
                self.map(MapKind::Thickness, &self.scalar),
                self.map(MapKind::Id, &self.id),
            ]
        }
    }

    /// Anchor の読み先（値の無い画素がある）。
    struct AnchorValues;
    impl anchor::ValueSource for AnchorValues {
        fn dimensions(&self) -> (u32, u32) {
            (W, H)
        }
        fn value(&self, x: u32, y: u32) -> Option<f64> {
            (!(x + 2 * y).is_multiple_of(7)).then(|| f64::from((x * 3 + y * 5) % 31) / 30.)
        }
    }

    fn ramp(mode: MixMode) -> Ramp {
        let stop = |position, rgb: [u8; 3], midpoint| ColorStop {
            position,
            color: pigmentra_core::Rgba8::new(rgb[0], rgb[1], rgb[2], 255),
            midpoint,
        };
        Ramp::new(
            vec![
                stop(0.05, [200, 30, 10], 0.3),
                stop(0.5, [20, 220, 60], 0.7),
                stop(0.95, [10, 40, 250], 0.5),
            ],
            vec![
                OpacityStop {
                    position: 0.,
                    opacity: 0.9,
                    midpoint: 0.4,
                },
                OpacityStop {
                    position: 1.,
                    opacity: 0.2,
                    midpoint: 0.5,
                },
            ],
            None,
        )
        .unwrap()
        .with_mixing(mode, LuminanceCorrection::Medium)
    }

    /// 全部の種類（重ねるノイズ・ランプの有無と混色・形・空間を変えて）。
    fn all_settings() -> Vec<(String, generator::Settings)> {
        use generator::Settings;
        let mut all = Vec::new();
        for (label, amount, space) in [
            ("none", 0., NoiseSpace::Model),
            ("model", 0.6, NoiseSpace::Model),
            ("uv", 0.6, NoiseSpace::Uv),
        ] {
            let mut s = Settings::new(Kind::EdgeWear);
            s.noise_amount = amount;
            s.noise_space = space;
            s.noise_scale = 0.08;
            all.push((format!("edge-{label}"), s));
        }
        let mut dirt = Settings::new(Kind::Dirt);
        dirt.balance = 0.3;
        all.push(("dirt".into(), dirt));
        let mut position = Settings::new(Kind::PositionGradient);
        position.axis = 0;
        position.invert = true;
        all.push(("position".into(), position));
        all.push(("thickness".into(), Settings::new(Kind::Thickness)));
        let mut direction = Settings::new(Kind::Direction);
        direction.use_bent_normal = true;
        direction.direction = [0.3, -0.7, 0.2];
        all.push(("direction".into(), direction));
        for (label, ramp) in [
            ("plain", None),
            ("standard", Some(ramp(MixMode::Standard))),
            ("linear", Some(ramp(MixMode::Linear))),
            ("perceptual", Some(ramp(MixMode::Perceptual))),
        ] {
            let mut s = Settings::new(Kind::ShapeGradient);
            s.ramp = ramp;
            s.volume.shape = Shape::Sphere;
            s.volume.rotation = [10., 20., 30.];
            s.noise_amount = 0.3;
            all.push((format!("shape-{label}"), s));
        }
        let mut id = Settings::new(Kind::IdColor);
        id.id_colors = vec![0xff0000, 0x102030];
        all.push(("id".into(), id));
        all.push(("anchor".into(), Settings::new(Kind::Anchor)));
        let mut noise = Settings::new(Kind::Noise);
        noise.procedural.seed = 3;
        noise.procedural.scale = 0.1;
        all.push(("noise".into(), noise));
        let mut grunge = Settings::grunge(GrungePreset::Cracks);
        grunge.procedural.space = ProceduralSpace::Triplanar;
        all.push(("grunge".into(), grunge));
        all
    }

    fn filter_blend(b: generator::Blend) -> GeneratorBlend {
        use generator::Blend as B;
        match b {
            B::Multiply => GeneratorBlend::Multiply,
            B::Replace => GeneratorBlend::Replace,
            B::Screen => GeneratorBlend::Screen,
            B::Max => GeneratorBlend::Max,
            B::Min => GeneratorBlend::Min,
            B::Add => GeneratorBlend::Add,
            B::Subtract => GeneratorBlend::Subtract,
        }
    }

    /// 段の番号で引く束縛済みの Generator。`rows` が偽なら `sample` だけ（既定の `sample_row` = 1 画素ずつ）。
    struct Bound<'a> {
        bound: Vec<BoundGenerator<'a>>,
        scalar: bool,
        rows: bool,
    }
    impl GeneratorInput for Bound<'_> {
        fn sample(&self, slot: u32, x: u32, y: u32) -> Option<Generated> {
            self.bound[slot as usize].sample(x, y, self.scalar)
        }
        fn sample_row(&self, slot: u32, x0: u32, y: u32, out: &mut [Option<Generated>]) {
            if self.rows {
                self.bound[slot as usize].sample_row(x0, y, self.scalar, out);
            } else {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = self.sample(slot, x0 + i as u32, y);
                }
            }
        }
    }

    /// 前の評価器の Generator の段（画素ごとに `sample` を呼び、透明な画素は読まない）をそのまま書いた参照。点の段だけのスタック用。
    fn per_pixel(
        input: &[u8],
        value_type: ValueType,
        stack: &[Stage],
        generators: &dyn GeneratorInput,
    ) -> Vec<u8> {
        let mask = value_type == ValueType::Mask;
        let mut out = input.to_vec();
        for (i, p) in out.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % W, i as u32 / W);
            if mask {
                let hide = p[3];
                p.copy_from_slice(&[hide, hide, hide, 255]);
            }
            for s in stack {
                let Settings::Generator { slot, blend } = s.settings else {
                    unreachable!()
                };
                if p[3] == 0 && !mask {
                    continue;
                }
                let Some(g) = generators.sample(slot, x, y) else {
                    continue;
                };
                pigmentra_core::filter::pixels::generate(p, g, blend, s.strength, mask);
            }
            if mask {
                let hide = p[0];
                p.copy_from_slice(&[0, 0, 0, hide]);
            }
        }
        out
    }

    /// フィルターのスタックの Generator の段（行ごとに `sample_row` で読む）が、前の評価器（画素ごとに `sample`）と同じバイト。全部の種類・
    /// ランプの有無と混色・色・スカラー・マスク・強さで、この CPU が持つ道（スカラーを含む全部）で回す。段は 2 つ重ね（2 つ目は別の種類で
    /// 強さ 0.43）、ブロックを小さくして行の途中から始まる評価・全部透明な行・透明な画素の長い連なりと短い隙間も通る。
    #[test]
    fn row_sampling_gives_the_same_bytes_as_pixel_sampling() {
        let scene = Scene::new();
        let maps = scene.maps();
        let image = Image::new(&scene.input, W, H).unwrap();
        let anchor_values = AnchorValues;
        let all = all_settings();
        let mut compared = 0;
        for (i, (name, first)) in all.iter().enumerate() {
            let (_, second) = &all[(i + 5) % all.len()];
            fn bind<'a>(
                s: &'a generator::Settings,
                maps: &'a [Map<'a>],
                anchor: &'a dyn anchor::ValueSource,
            ) -> BoundGenerator<'a> {
                let frame = Some(generator::ModelFrame::default());
                BoundGenerator::bind(s, maps, frame, (W, H), Ok(anchor)).unwrap()
            }
            let stack = [
                Stage::new(Settings::Generator {
                    slot: 0,
                    blend: filter_blend(first.blend),
                }),
                Stage {
                    strength: 0.43,
                    ..Stage::new(Settings::Generator {
                        slot: 1,
                        blend: GeneratorBlend::Screen,
                    })
                },
            ];
            for value_type in [ValueType::Color, ValueType::Scalar, ValueType::Mask] {
                let input = |rows| Bound {
                    bound: vec![
                        bind(first, &maps, &anchor_values),
                        bind(second, &maps, &anchor_values),
                    ],
                    scalar: value_type != ValueType::Color,
                    rows,
                };
                let reference = per_pixel(&scene.input, value_type, &stack, &input(false));
                for rows in [false, true] {
                    let input = input(rows);
                    for level in simd::forced::supported() {
                        let got = simd::forced::with_level(level, || {
                            evaluate(
                                &image,
                                value_type,
                                &stack,
                                Rect::new(0, 0, W, H),
                                &Options {
                                    block_size: 16,
                                    generators: Some(&input),
                                    ..Options::default()
                                },
                            )
                            .unwrap()
                        });
                        assert!(
                            got == reference,
                            "{name} {value_type:?} {level:?} 行 {rows}: 画素ごとの評価と違う"
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert!(compared >= all_settings().len() * 3 * 2, "{compared}");
    }
}

mod filter {
    //! 公開の口からは確かめられない内部の決まり: 近傍の段の取消の確認の置き場所と、同時に動かすブロック数の式。
    use pigmentra_core::filter::*;
    use std::cell::Cell;
    #[allow(unused_imports)]
    use {
        pigmentra_core::Reason,
        pigmentra_core::{
            math::{clamp01, to_byte, UNIT},
            ranges, BrightnessContrast, ColorBalance, GradientMap, Posterize, Rect, Rgba8,
            Threshold, ToneCurves,
        },
        rayon::prelude::*,
        std::{
            fmt,
            sync::atomic::{AtomicBool, Ordering},
        },
    };

    const W: u32 = 20;
    const H: u32 = 30;

    /// 画像全体を 1 つのブロックとして `neighborhood` を呼ぶ。`trip` 回目の確認で取り消し、確認の回数を返す。
    fn run(settings: Settings, trip: Option<usize>) -> (Result<Vec<u8>, Error>, usize) {
        let area = Rect::new(0, 0, W, H);
        let mut buf = Vec::new();
        for i in 0..W * H {
            buf.extend_from_slice(&[
                (i * 7) as u8,
                (i * 13) as u8,
                (i * 29) as u8,
                255 - (i % 5) as u8 * 20,
            ]);
        }
        let calls = Cell::new(0usize);
        let check = || {
            calls.set(calls.get() + 1);
            if trip == Some(calls.get()) {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        };
        let stage = Stage::new(settings);
        let result = pixels::neighborhood(&buf, area, area, W, H, &stage, ValueType::Color, &check);
        (result, calls.get())
    }

    #[test]
    fn blur_and_sharpen_check_every_row_of_every_pass_and_stop_at_any_check() {
        for settings in [
            Settings::GaussianBlur { radius: 1 },
            Settings::GaussianBlur { radius: 6 },
            Settings::GaussianBlur { radius: 7 },
            Settings::Sharpen {
                radius: 4,
                amount: 1.5,
                threshold: 3,
            },
        ] {
            let radius = settings.halo();
            let passes = [radius.div_ceil(3), (radius + 1) / 3, radius / 3]
                .iter()
                .filter(|&&r| r > 0)
                .count();
            let (done, total) = run(settings.clone(), None);
            assert!(done.is_ok());
            // 箱ぼかしの 1 回ごとに、横の全行と縦の全行を 1 行ずつ確認し、最後に出力の全行を確認する。
            // 縦パス・横パス・出力のどれかの確認を消すと、この下限を割る。
            let rows = (H as usize) * (2 * passes + 1);
            assert!(total >= rows, "{settings:?}: {total} < {rows}");
            for n in 1..=total {
                let (result, calls) = run(settings.clone(), Some(n));
                assert_eq!(result, Err(Error::Cancelled), "{settings:?} {n}");
                assert_eq!(calls, n, "取り消した確認より先へ進んだ: {settings:?} {n}");
            }
        }
    }

    #[test]
    fn worker_count_follows_free_budget_and_pool_size() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        pool.install(|| {
            assert_eq!(worker_count(0, 100), 1);
            assert_eq!(worker_count(99, 100), 1);
            assert_eq!(worker_count(100, 100), 1);
            assert_eq!(worker_count(250, 100), 2);
            assert_eq!(worker_count(399, 100), 3);
            assert_eq!(worker_count(10_000, 100), 4);
            assert_eq!(worker_count(10_000, 0), 4);
        });
    }

    /// 0.5.0 の近傍の段（スロープぼかし・方向のぼかし・ゆがみ・モルフォロジー・エッジ検出・ハイパス・メディアン・グロー）。
    fn spatial_kinds() -> Vec<(Settings, ValueType)> {
        vec![
            (
                Settings::SlopeBlur {
                    intensity: 3.5,
                    samples: 4,
                    mode: SlopeMode::Blur,
                    scale: 6.0,
                    seed: 2,
                },
                ValueType::Color,
            ),
            (
                Settings::SlopeBlur {
                    intensity: 3.0,
                    samples: 3,
                    mode: SlopeMode::Min,
                    scale: 5.0,
                    seed: 7,
                },
                ValueType::Color,
            ),
            (
                Settings::DirectionalBlur {
                    angle: 30.0,
                    distance: 4.0,
                },
                ValueType::Color,
            ),
            (
                Settings::Warp {
                    intensity: 5.0,
                    scale: 4.0,
                    seed: 1,
                },
                ValueType::Color,
            ),
            (
                Settings::Morphology {
                    mode: MorphologyMode::Dilate,
                    radius: 3,
                },
                ValueType::Scalar,
            ),
            (
                Settings::EdgeDetect {
                    width: 2,
                    threshold: 0.05,
                },
                ValueType::Scalar,
            ),
            (Settings::HighPass { radius: 4 }, ValueType::Color),
            (Settings::Median { radius: 2 }, ValueType::Color),
            (
                Settings::Glow {
                    threshold: 0.4,
                    radius: 4,
                    intensity: 1.5,
                },
                ValueType::Color,
            ),
        ]
    }

    #[test]
    fn spatial_stages_check_every_row_and_stop_at_any_check() {
        for (settings, ty) in spatial_kinds() {
            let area = Rect::new(0, 0, W, H);
            let mut buf = Vec::new();
            for i in 0..W * H {
                buf.extend_from_slice(&[(i * 7) as u8, (i * 13) as u8, (i * 29) as u8, 255]);
            }
            let stage = Stage::new(settings.clone());
            let calls = Cell::new(0usize);
            let trip = Cell::new(None::<usize>);
            let check = || {
                calls.set(calls.get() + 1);
                if trip.get() == Some(calls.get()) {
                    Err(Error::Cancelled)
                } else {
                    Ok(())
                }
            };
            assert!(pixels::neighborhood(&buf, area, area, W, H, &stage, ty, &check).is_ok());
            let total = calls.get();
            // 出力の行ごとに 1 回は確かめる
            assert!(total >= H as usize, "{settings:?}: {total}");
            for n in [1, total / 2, total] {
                calls.set(0);
                trip.set(Some(n));
                let result = pixels::neighborhood(&buf, area, area, W, H, &stage, ty, &check);
                assert_eq!(result, Err(Error::Cancelled), "{settings:?} {n}");
                assert_eq!(
                    calls.get(),
                    n,
                    "取り消した確認より先へ進んだ: {settings:?} {n}"
                );
            }
        }
    }

    #[test]
    fn new_stages_give_the_same_bytes_on_every_simd_path() {
        use pigmentra_core::math::simd::forced;
        let (w, h) = (41u32, 37u32);
        let mut data = Vec::new();
        for i in 0..w * h {
            data.extend_from_slice(&[
                (i * 7) as u8,
                (i * 13 + 5) as u8,
                (i * 29) as u8,
                if i % 6 == 0 { 0 } else { (i * 11) as u8 },
            ]);
        }
        let src = Image::new(&data, w, h).unwrap();
        // 値の表の 2 種（ヒストグラムスキャン・レンジ）も、表を引く行の道が SIMD なので同じ形で確かめる
        let point = [
            (
                Settings::HistogramScan {
                    position: 0.4,
                    contrast: 0.7,
                },
                ValueType::Mask,
            ),
            (
                Settings::HistogramRange {
                    range: 0.3,
                    position: 0.65,
                },
                ValueType::Scalar,
            ),
        ];
        for (settings, ty) in spatial_kinds().into_iter().chain(point) {
            // 前後に SIMD の道を持つ段（レベル補正・ぼかし）を挟む
            let mut stage = Stage::new(settings.clone());
            stage.strength = 0.6;
            let stack = [
                Stage::new(Settings::Levels {
                    input_black: 0.1,
                    input_white: 0.9,
                    gamma: 1.3,
                    output_black: 0.0,
                    output_white: 1.0,
                }),
                stage,
                Stage::new(Settings::GaussianBlur { radius: 2 }),
            ];
            let run = || {
                evaluate(
                    &src,
                    ty,
                    &stack,
                    Rect::new(0, 0, w, h),
                    &Options {
                        block_size: 16,
                        ..Options::default()
                    },
                )
                .unwrap()
            };
            let expected = forced::with_level(pigmentra_core::math::simd::Level::Scalar, run);
            for level in forced::supported() {
                assert!(
                    forced::with_level(level, run) == expected,
                    "{settings:?}: {level:?}"
                );
            }
        }
    }

    #[test]
    fn coarse_spatial_stages_stay_in_range_or_drop_out() {
        let edges = [
            Settings::SlopeBlur {
                intensity: 64.0,
                samples: 1,
                mode: SlopeMode::Max,
                scale: 1.0,
                seed: 0,
            },
            Settings::Warp {
                intensity: 0.5,
                scale: 1.0,
                seed: 3,
            },
            Settings::DirectionalBlur {
                angle: 360.0,
                distance: 256.0,
            },
            Settings::Morphology {
                mode: MorphologyMode::Erode,
                radius: 1,
            },
            Settings::EdgeDetect {
                width: 1,
                threshold: 1.0,
            },
            Settings::HighPass { radius: 1 },
            Settings::Median { radius: 16 },
            Settings::Glow {
                threshold: 0.0,
                radius: 1,
                intensity: 4.0,
            },
        ];
        for s in edges {
            for stride in [1, 2, 3, 8, 64] {
                match s.coarse(stride) {
                    Some(c) => {
                        assert!(c.validate_values().is_ok(), "{s:?} /{stride}: {c:?}");
                        assert!(c.halo() <= s.halo(), "{s:?} /{stride}");
                    }
                    // 半径が 0 に丸まった段は外す（半径 1 の段だけ）
                    None => assert!(stride > 2, "{s:?} /{stride}"),
                }
            }
            assert_eq!(s.coarse(1), Some(s.clone()));
        }
    }

    #[test]
    fn morphology_working_bytes_include_the_row_buffer_and_span_table() {
        // 1 ブロック = 画像全体（halo は画像の外へは広がらない）。入力・出力とも 64 × 64、段の数は 7
        let (size, radius) = (64u32, 8u32);
        let stages = [Stage::new(Settings::Morphology {
            mode: MorphologyMode::Dilate,
            radius,
        })];
        let pixels = u64::from(size) * u64::from(size);
        let before = pixels * (4 + 3 * 7) + pixels * 4;
        let after = block_working_bytes(&stages, size, size, size).unwrap();
        // 行のバッファ（幅 × 3）と区間の表（(半径 + 1) × (3 + 2 × 段) × 区間 1 つ）の分が足されている
        let spans =
            u64::from(radius + 1) * (3 + 2 * 7) * std::mem::size_of::<spatial::Run>() as u64;
        assert_eq!(after, before + u64::from(size) * 3 + spans);

        let mut buf = Vec::new();
        for i in 0..size * size {
            buf.extend_from_slice(&[(i * 7) as u8, (i * 13) as u8, (i * 29) as u8, 255]);
        }
        let source = Image::new(&buf, size, size).unwrap();
        let region = Rect::new(0, 0, size, size);
        let output = pixels * 4;
        let run = |budget| {
            let options = Options {
                working_budget: budget,
                block_size: size,
                ..Options::default()
            };
            evaluate(&source, ValueType::Scalar, &stages, region, &options)
        };
        // 前の見積りの予算では断り、新しい見積りの予算では通る（1 バイト足りなければ断る）
        assert_eq!(
            run(before + output).unwrap_err(),
            Error::Budget {
                needed: after + output,
                budget: before + output
            }
        );
        assert!(run(after + output).is_ok());
        assert!(matches!(run(after + output - 1), Err(Error::Budget { .. })));
    }
}

mod filter_rows {
    //! フィルターの行の核が、画素ごとの式（元の実装そのままの写し）と同じバイトを出すことの試験。道ごと（スカラー・SSE4.1・AVX2・NEON）に比べる。
    #![allow(clippy::needless_range_loop)]

    use crate::math_simd::Rng;
    use pigmentra_core::filter::pixels::{box_blur_scalar, mix};
    use pigmentra_core::filter::rows::*;
    use pigmentra_core::math::simd::forced;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neon;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2, Sse41};
    #[allow(unused_imports)]
    use {
        pigmentra_core::filter::pixels::{hash, lerp, Check},
        pigmentra_core::filter::{area, zeros, Error, Settings, ValueType},
        pigmentra_core::math::simd::{self, to_byte, Lanes, Level},
        pigmentra_core::Rect,
    };

    /// この CPU が持つ道（スカラーを含む）。
    fn levels() -> Vec<Level> {
        forced::supported()
    }

    /// SIMD の道だけ。
    fn simd_levels() -> Vec<Level> {
        forced::supported()
            .into_iter()
            .filter(|l| *l != Level::Scalar)
            .collect()
    }

    fn bytes(rng: &mut Rng, n: usize) -> Vec<u8> {
        (0..n).map(|_| rng.byte()).collect()
    }

    const LENGTHS: [usize; 11] = [0, 1, 2, 3, 4, 5, 7, 8, 9, 31, 100];
    const STRENGTHS: [f64; 6] = [1.0, 0.999, 0.7, 0.5, 1.0 / 255.0, 1e-9];

    // ───────── 強さの混ぜ・表・ノイズ ─────────

    #[test]
    fn lerp_rows_match_the_scalar_lerp() {
        let mut rng = Rng(51);
        for &n in &LENGTHS {
            for &t in &STRENGTHS {
                let base = bytes(&mut rng, n * 4);
                let target = bytes(&mut rng, n * 4);
                let mut want = base.clone();
                for i in 0..n {
                    for c in 0..3 {
                        want[i * 4 + c] = lerp(base[i * 4 + c], target[i * 4 + c], t);
                    }
                }
                for level in levels() {
                    let mut row = base.clone();
                    lerp_rows_at(level, &mut row, &target, t);
                    assert_eq!(row, want, "{level:?} n={n} t={t}");
                }
            }
        }
    }

    #[test]
    fn lut_rows_match_the_scalar_lerp() {
        let mut rng = Rng(52);
        let mut lut = [0u8; 256];
        for l in &mut lut {
            *l = rng.byte();
        }
        lut[0] = 255;
        lut[255] = 0;
        for &n in &LENGTHS {
            for &t in &STRENGTHS {
                let base = bytes(&mut rng, n * 4);
                let mut want = base.clone();
                for i in 0..n {
                    for c in 0..3 {
                        let v = base[i * 4 + c];
                        want[i * 4 + c] = lerp(v, lut[v as usize], t);
                    }
                }
                for level in levels() {
                    let mut row = base.clone();
                    lut_row_at(level, &mut row, &lut, t);
                    assert_eq!(row, want, "{level:?} n={n} t={t}");
                }
            }
        }
    }

    /// 元の `point` のノイズの式の写し（独立の基準）。
    fn old_noise(p: &mut [u8], x: u32, y: u32, amount: f64, seed: i32, mono: bool, t: f64) {
        let h = hash(hash(hash(seed as u32) ^ x) ^ y);
        for (c, v) in p[..3].iter_mut().enumerate() {
            let u =
                f64::from(hash(h ^ if mono { 0 } else { c as u32 }) >> 8) / 16777215.0 * 2.0 - 1.0;
            let n = (f64::from(*v) + amount * 127.5 * u + 0.5)
                .floor()
                .clamp(0.0, 255.0) as u8;
            *v = lerp(*v, n, t);
        }
    }

    #[test]
    fn noise_rows_match_the_original_formula() {
        let mut rng = Rng(53);
        for &n in &LENGTHS {
            for &t in &STRENGTHS {
                for (amount, seed, mono) in [
                    (0.47, -39, true),
                    (0.83, 39, false),
                    (1.0, 0, false),
                    (0.0, 7, true),
                    (0.02, i32::MIN, false),
                ] {
                    let base = bytes(&mut rng, n * 4);
                    let (x0, y) = (rng.next() as u32 % 5000, rng.next() as u32 % 5000);
                    let mut want = base.clone();
                    for i in 0..n {
                        old_noise(&mut want[i * 4..], x0 + i as u32, y, amount, seed, mono, t);
                    }
                    for level in levels() {
                        let mut row = base.clone();
                        noise_row_at(level, &mut row, x0, y, seed, amount, mono, t);
                        assert_eq!(row, want, "{level:?} n={n} t={t} {amount} {seed} {mono}");
                    }
                }
            }
        }
    }

    // ───────── ぼかし・シャープの最後の 1 行 ─────────

    /// 乗算済みの u16 × 4 の乱数（アルファの端・割り切れる値・丸めの境を多めに）。
    fn premultiplied(rng: &mut Rng, n: usize) -> Vec<u16> {
        let mut q = Vec::with_capacity(n * 4);
        for _ in 0..n {
            let a8 = u32::from(rng.byte());
            let qa = match rng.next() % 9 {
                0 => 0,
                1 => 1,
                2 => 127,
                3 => 128,
                4 => 65025,
                5 => a8 * 255,
                6 => (rng.next() % 65026) as u32,
                _ => a8 * 255 + (rng.next() % 3) as u32,
            };
            for _ in 0..3 {
                let v = match rng.next() % 6 {
                    0 => 0,
                    1 => qa,
                    2 => 65025,
                    3 => (qa * u32::from(rng.byte())) / 255,
                    _ => (rng.next() % 65026) as u32,
                };
                q.push(v.min(65535) as u16);
            }
            q.push(qa as u16);
        }
        q
    }

    #[test]
    fn blur_finish_rows_match_the_original_formula() {
        let mut rng = Rng(54);
        for &n in &LENGTHS {
            for &t in &STRENGTHS {
                let input: Vec<u8> = {
                    let mut v = bytes(&mut rng, n * 4);
                    for p in v.chunks_exact_mut(4) {
                        p[3] = match rng.next() & 3 {
                            0 => 0,
                            1 => 255,
                            _ => p[3],
                        };
                    }
                    v
                };
                let q = premultiplied(&mut rng, n);
                // 元の実装: 逆乗算 → mix
                let mut want = vec![0u8; n * 4];
                for i in 0..n {
                    let inp: [u8; 4] = input[i * 4..i * 4 + 4].try_into().unwrap();
                    let qa = u32::from(q[i * 4 + 3]);
                    let mut f = inp;
                    let a = ((qa + 127) / 255) as u8;
                    if a == 0 {
                        f[3] = 0;
                    } else {
                        for c in 0..3 {
                            f[c] = ((2 * u32::from(q[i * 4 + c]) * 255 + qa) / (2 * qa)).min(255)
                                as u8;
                        }
                        f[3] = a;
                    }
                    want[i * 4..i * 4 + 4].copy_from_slice(&mix(inp, f, t, false));
                }
                let settings = Settings::GaussianBlur { radius: 3 };
                for level in levels() {
                    for ty in [ValueType::Color, ValueType::Scalar, ValueType::Mask] {
                        let mut out = vec![0u8; n * 4];
                        assert!(finish_row_at(level, &settings, ty, t, &input, &q, &mut out));
                        assert_eq!(out, want, "{level:?} n={n} t={t}");
                    }
                }
            }
        }
    }

    #[test]
    fn tangent_normal_blur_is_left_to_the_pixel_path() {
        let settings = Settings::GaussianBlur { radius: 3 };
        for level in levels() {
            let mut out = vec![0u8; 16];
            assert!(!finish_row_at(
                level,
                &settings,
                ValueType::TangentNormal,
                1.0,
                &[0; 16],
                &[0; 16],
                &mut out
            ));
        }
    }

    #[test]
    fn sharpen_finish_rows_match_the_original_formula() {
        let mut rng = Rng(55);
        for &n in &LENGTHS {
            for &t in &STRENGTHS {
                for (amount, threshold) in
                    [(1.7, 12u32), (0.0, 0), (5.0, 255), (3.3, 1), (0.5, 100)]
                {
                    let input: Vec<u8> = {
                        let mut v = bytes(&mut rng, n * 4);
                        for p in v.chunks_exact_mut(4) {
                            p[3] = match rng.next() & 3 {
                                0 => 0,
                                1 => 255,
                                _ => p[3],
                            };
                        }
                        v
                    };
                    let q = premultiplied(&mut rng, n);
                    let mut want = vec![0u8; n * 4];
                    for i in 0..n {
                        let inp: [u8; 4] = input[i * 4..i * 4 + 4].try_into().unwrap();
                        let qa = u32::from(q[i * 4 + 3]);
                        let mut f = inp;
                        if inp[3] != 0 && qa != 0 {
                            for c in 0..3 {
                                let diff = f64::from(inp[c])
                                    - f64::from(q[i * 4 + c]) * 255.0 / f64::from(qa);
                                if diff.abs() >= f64::from(threshold) {
                                    f[c] = (f64::from(inp[c]) + amount * diff + 0.5)
                                        .floor()
                                        .clamp(0.0, 255.0)
                                        as u8;
                                }
                            }
                        }
                        for c in 0..3 {
                            f[c] = lerp(inp[c], f[c], t);
                        }
                        want[i * 4..i * 4 + 4].copy_from_slice(&f);
                    }
                    let settings = Settings::Sharpen {
                        radius: 3,
                        amount,
                        threshold,
                    };
                    for level in levels() {
                        let mut out = vec![0u8; n * 4];
                        assert!(finish_row_at(
                            level,
                            &settings,
                            ValueType::Color,
                            t,
                            &input,
                            &q,
                            &mut out
                        ));
                        assert_eq!(out, want, "{level:?} n={n} t={t} {amount} {threshold}");
                    }
                }
            }
        }
    }

    // ───────── 箱ぼかし ─────────

    /// 割り算の置き換え（合計 + r) / (2r + 1) = floor((合計 + r + 0.5) × (1 / (2r + 1)))` が、元の実装の `(合計 + r) × inv >> 40` と、
    /// 取りうる合計（0〜(2r+1)×65535）のすべて（半径 1〜16）・商の端の前後（それ以外の半径）で同じ値。
    #[test]
    fn the_average_by_multiplication_is_the_integer_quotient() {
        for r in 1..=256u32 {
            let d = u64::from(2 * r) + 1;
            let inv = ((1u64 << 40) + u64::from(2 * r)) / d;
            let rcp = 1.0 / (f64::from(2 * r) + 1.0);
            let bias = f64::from(r) + 0.5;
            let check = |sum: u32| {
                let old = ((u64::from(sum + r) * inv) >> 40) as u32;
                let new = ((f64::from(sum) + bias) * rcp).floor() as u32;
                assert_eq!(old, new, "r={r} sum={sum}");
                assert_eq!(old, (sum + r) / (2 * r + 1), "r={r} sum={sum}（整数の商）");
            };
            let max = (2 * r + 1) * 65535;
            if r <= 16 {
                for sum in 0..=max {
                    check(sum);
                }
            } else {
                let step = 1 + r as usize % 7;
                for k in (0..=65535u32).step_by(step) {
                    for dx in [0u32, 1, 2, d as u32 - 2, d as u32 - 1] {
                        let base = k * (2 * r + 1);
                        // 商が k になる合計の両端
                        for sum in [(base + dx).saturating_sub(r), base + dx + (2 * r) / 2] {
                            if sum <= max {
                                check(sum);
                            }
                        }
                    }
                }
                check(max);
                check(max - 1);
                check(0);
            }
        }
    }

    fn grow(r: Rect, m: u32, w: u32, h: u32) -> Rect {
        let x = r.x.saturating_sub(m);
        let y = r.y.saturating_sub(m);
        Rect::new(
            x,
            y,
            (r.x + r.width).saturating_add(m).min(w) - x,
            (r.y + r.height).saturating_add(m).min(h) - y,
        )
    }

    #[test]
    fn box_blur_matches_the_scalar_implementation() {
        let mut rng = Rng(56);
        let ok: Check<'_> = &|| Ok(());
        for round in 0..120 {
            let w = 1 + (rng.next() % 37) as u32;
            let h = 1 + (rng.next() % 29) as u32;
            let r = match round % 6 {
                0 => 1,
                1 => 2,
                2 => 3,
                3 => 8,
                4 => 1 + (rng.next() % 40) as u32,
                _ => 256,
            };
            let bx = (rng.next() % u64::from(w)) as u32;
            let by = (rng.next() % u64::from(h)) as u32;
            let b = Rect::new(
                bx,
                by,
                1 + (rng.next() % u64::from(w - bx)) as u32,
                1 + (rng.next() % u64::from(h - by)) as u32,
            );
            let a = grow(b, r, w, h);
            let src: Vec<u16> = (0..area(a) * 4)
                .map(|_| match rng.next() % 8 {
                    0 => 0,
                    1 => 65025,
                    2 => 65535,
                    _ => (rng.next() % 65026) as u16,
                })
                .collect();
            let want = box_blur_scalar(&src, a, b, r, w, h, ok).unwrap();
            for level in simd_levels() {
                let got = box_blur_at(level, &src, a, b, r, w, h, ok)
                    .expect("SIMD の道がある")
                    .unwrap();
                assert_eq!(got, want, "{level:?} {w}x{h} r={r} a={a:?} b={b:?}");
            }
            assert!(box_blur_at(Level::Scalar, &src, a, b, r, w, h, ok).is_none());
        }
    }

    #[test]
    fn box_blur_stops_on_cancel() {
        let (w, h) = (20u32, 20u32);
        let b = Rect::new(0, 0, w, h);
        let src = vec![1000u16; (w * h * 4) as usize];
        let cancel: Check<'_> = &|| Err(Error::Cancelled);
        for level in simd_levels() {
            let got = box_blur_at(level, &src, b, b, 2, w, h, cancel).unwrap();
            assert!(matches!(got, Err(Error::Cancelled)));
        }
    }

    #[test]
    fn premultiply_matches_the_scalar() {
        let mut rng = Rng(57);
        for &n in &LENGTHS {
            let src: Vec<u8> = {
                let mut v = bytes(&mut rng, n * 4);
                for p in v.chunks_exact_mut(4) {
                    p[3] = match rng.next() & 3 {
                        0 => 0,
                        1 => 255,
                        _ => p[3],
                    };
                }
                v
            };
            let mut want = vec![0u16; n * 4];
            for i in 0..n {
                let a = u16::from(src[i * 4 + 3]);
                for c in 0..3 {
                    want[i * 4 + c] = u16::from(src[i * 4 + c]) * a;
                }
                want[i * 4 + 3] = a * 255;
            }
            for level in levels() {
                let mut out = vec![0xFFFFu16; n * 4 + 2];
                premultiply_at(level, &src, &mut out[..n * 4]);
                assert_eq!(&out[..n * 4], &want[..], "{level:?} n={n}");
                assert_eq!(&out[n * 4..], &[0xFFFF; 2], "{level:?}");
            }
        }
    }
}

mod filter_seams {
    use pigmentra_core::filter::seams::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::filter::*, pigmentra_core::geometry::seam_band::BandEntry,
        pigmentra_core::geometry::SeamBand, pigmentra_core::math::UNIT,
    };

    fn blur(radius: u32) -> Stage {
        Stage::new(Settings::GaussianBlur { radius })
    }

    #[test]
    fn fill_stays_under_the_peak() {
        // 読み終えた後の姿（fills・saved を足したもの）は、`remote_values` の間の姿を超えない
        const { assert!(AFTER_BYTES <= TEXEL_BYTES) };
        // 見積りの単位は型の大きさから: 項目 24 + 4 点 × (鍵 16 + 並び 16 + 値 4)
        assert_eq!(TEXEL_BYTES, 24 + 4 * (16 + 16 + 4));
    }

    #[test]
    fn the_estimate_follows_the_band_texels_and_the_stack() {
        let (block, w, h) = (256, 4096, 4096);
        let one = [blur(8)];
        // 帯のテクセルが分からなければ、入力の画素ぜんぶが帯のテクセルになる最悪
        let worst = seam_working_bytes(&one, block, w, h, u64::MAX);
        let input = u64::from(block + 16) * u64::from(block + 16);
        assert!(worst >= input * TEXEL_BYTES, "{worst}");
        // 実際の数が小さければ、その数で見積もる（入力より多くは数えない）
        let few = seam_working_bytes(&one, block, w, h, 1000);
        assert!(few < worst);
        assert_eq!(
            seam_working_bytes(&one, block, w, h, input * 10),
            worst,
            "入力の画素より多い数は頭打ち"
        );
        // 点の段・無効な段・強さ 0 の段は足さない
        assert_eq!(
            seam_working_bytes(&[Stage::new(Settings::Invert)], block, w, h, u64::MAX),
            0
        );
        // 近傍の段が増えれば、段の分が増える
        let two = [blur(8), blur(8)];
        assert!(seam_working_bytes(&two, block, w, h, u64::MAX) > worst);
        // 画像より大きな矩形は数えない（小さな画像）
        let tiny = seam_working_bytes(&one, block, 32, 32, u64::MAX);
        assert!(tiny <= 32 * 32 * (TEXEL_BYTES + 32), "{tiny}");
    }
}

mod generator_evaluate_rows {
    use pigmentra_core::generator::anchor;
    use pigmentra_core::generator::Blend;
    use pigmentra_core::generator::Image;
    use pigmentra_core::generator::Kind;
    use pigmentra_core::generator::Map;
    use pigmentra_core::generator::MapKind;
    use pigmentra_core::generator::MapState;
    use pigmentra_core::generator::NoiseSpace;
    use pigmentra_core::generator::Settings;
    use pigmentra_core::generator::{ColorStop, MixMode, OpacityStop, ProceduralSpace, Ramp};
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neon;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2, Sse41};
    use pigmentra_core::Rect;
    use pigmentra_core::Rgba8;
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::evaluate::*,
        pigmentra_core::generator::mixing::MixLanes,
        pigmentra_core::generator::shape::{self, BOX, PLANE, SPHERE},
        pigmentra_core::math::simd::Lanes,
        pigmentra_core::math::simd::{self, Level},
    };

    const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const W: u32 = 37;
    const H: u32 = 21;

    /// 位置・向き・曲率の合成のマップ（値がなめらかに動く所と飛ぶ所があり、被覆 0 の画素もある）と、入力の画像。
    struct Scene {
        position: Vec<u16>,
        normal: Vec<u16>,
        curvature: Vec<u16>,
        cover: Vec<u8>,
        input: Vec<u8>,
    }
    impl Scene {
        fn new() -> Self {
            let (mut position, mut normal, mut curvature, mut cover, mut input) =
                (vec![], vec![], vec![], vec![], vec![]);
            let mut state = 0x1234_5678u32;
            let mut next = move || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state >> 8
            };
            for y in 0..H {
                for x in 0..W {
                    let jump = (x + y) % 9 == 0;
                    position.extend([
                        (if jump {
                            next() % 65536
                        } else {
                            x * 1700 + y * 90
                        }) as u16,
                        (if jump {
                            next() % 65536
                        } else {
                            y * 2900 + x * 40
                        }) as u16,
                        ((x * 11 + y * 17) % 60 * 1000) as u16,
                    ]);
                    normal.extend([
                        (30000 + (x * 700) % 9000) as u16,
                        (40000 + (y * 500) % 9000) as u16,
                        (20000 + ((x + y) * 300) % 20000) as u16,
                    ]);
                    curvature.push(((x * 1900 + y * 300) % 65536) as u16);
                    cover.push(u8::from((x * 3 + y * 5) % 13 != 0));
                    input.extend([
                        (next() % 256) as u8,
                        (next() % 256) as u8,
                        (next() % 256) as u8,
                        match (x + 2 * y) % 11 {
                            0 => 0,
                            1 => 255,
                            _ => (next() % 256) as u8,
                        },
                    ]);
                }
            }
            Self {
                position,
                normal,
                curvature,
                cover,
                input,
            }
        }
        fn maps(&self) -> Vec<Map<'_>> {
            let map = |kind, data| Map {
                kind,
                width: W,
                height: H,
                data,
                coverage: &self.cover,
                bounds_min: [-1., -2., -3.],
                bounds_max: [2., 3., 1.],
                condition_key: KEY,
                state: MapState::Current,
            };
            vec![
                map(MapKind::Position, &self.position),
                map(MapKind::WorldNormal, &self.normal),
                map(MapKind::Curvature, &self.curvature),
            ]
        }
    }

    fn two_stop_ramp(mode: MixMode) -> Ramp {
        let stop = |position, rgb: [u8; 3], midpoint| ColorStop {
            position,
            color: Rgba8::new(rgb[0], rgb[1], rgb[2], 255),
            midpoint,
        };
        Ramp::new(
            vec![
                stop(0.05, [200, 30, 10], 0.3),
                stop(0.5, [20, 220, 60], 0.7),
                stop(0.95, [10, 40, 250], 0.5),
            ],
            vec![
                OpacityStop {
                    position: 0.,
                    opacity: 0.9,
                    midpoint: 0.4,
                },
                OpacityStop {
                    position: 1.,
                    opacity: 0.2,
                    midpoint: 0.5,
                },
            ],
            None,
        )
        .unwrap()
        .with_mixing(mode, pigmentra_core::generator::LuminanceCorrection::High)
    }

    fn settings() -> Vec<(String, Settings)> {
        let mut all = Vec::new();
        for (label, amount, space) in [
            ("none", 0., NoiseSpace::Model),
            ("model", 0.6, NoiseSpace::Model),
            ("uv", 0.6, NoiseSpace::Uv),
        ] {
            let mut s = Settings::new(Kind::EdgeWear);
            s.noise_amount = amount;
            s.noise_space = space;
            s.noise_scale = 0.08;
            s.softness = 0.4;
            all.push((format!("edge-{label}"), s));
        }
        let mut direction = Settings::new(Kind::Direction);
        direction.invert = true;
        all.push(("direction".into(), direction));
        for (label, ramp) in [
            ("plain", None),
            ("standard", Some(two_stop_ramp(MixMode::Standard))),
            ("perceptual", Some(two_stop_ramp(MixMode::Perceptual))),
        ] {
            let mut s = Settings::new(Kind::ShapeGradient);
            s.ramp = ramp;
            s.volume.rotation = [10., 20., 30.];
            s.noise_amount = 0.3;
            all.push((format!("shape-{label}"), s));
        }
        let mut noise = Settings::new(Kind::Noise);
        noise.procedural.seed = 3;
        noise.procedural.scale = 0.1;
        all.push(("noise".into(), noise));
        let mut grunge = Settings::grunge(pigmentra_core::generator::GrungePreset::Cracks);
        grunge.procedural.bleed = 0.4;
        grunge.procedural.space = ProceduralSpace::Triplanar;
        all.push(("grunge".into(), grunge));
        all
    }

    /// AVX2・SSE4.1・NEON・スカラーのどの道でも、全部のブレンド・対象・強さ・種類・ランプで `evaluate` のバイトが同じ。
    #[test]
    fn every_simd_level_gives_the_same_bytes() {
        let scene = Scene::new();
        let maps = scene.maps();
        let image = Image::new(&scene.input, W, H).unwrap();
        let blends = [
            Blend::Multiply,
            Blend::Replace,
            Blend::Screen,
            Blend::Max,
            Blend::Min,
            Blend::Add,
            Blend::Subtract,
        ];
        // この CPU が持つ道（x86_64 は最大 3 つ、aarch64 は NEON とスカラー。ほかの CPU はスカラーだけで、スカラーどうしを比べるので違いは出ない）
        let levels = simd::forced::supported();
        assert!(levels.contains(&Level::Scalar), "{levels:?}");
        let (mut cases, mut compared) = (0, 0);
        for (name, base) in settings() {
            for (i, blend) in blends.into_iter().enumerate() {
                for target in [Target::Color, Target::Scalar, Target::Mask] {
                    for strength in [1., 0.43] {
                        let mut s = base.clone();
                        s.blend = blend;
                        let bound = BoundGenerator::bind(
                            &s,
                            &maps,
                            Some(pigmentra_core::generator::ModelFrame::default()),
                            (W, H),
                            Err(anchor::Issue::NotChosen),
                        )
                        .unwrap();
                        let run = |level| {
                            simd::forced::with_level(level, || {
                                evaluate(
                                    &image,
                                    &bound,
                                    Rect::new(0, 0, W, H),
                                    target,
                                    strength,
                                    &Options::default(),
                                )
                                .unwrap()
                                .pixels
                            })
                        };
                        cases += 1;
                        let reference = run(Level::Scalar);
                        for &level in &levels {
                            assert!(
                                run(level) == reference,
                                "{name} {blend:?} {target:?} 強さ {strength} {level:?} がスカラーと違う（{i}）"
                            );
                            compared += 1;
                        }
                    }
                }
            }
        }
        // 組み合わせの数は道の数によらない。比べた回数は、組み合わせ × この CPU の道の数（決め打ちの数と比べない）
        assert!(cases > 300, "{cases}");
        assert_eq!(compared, cases * levels.len());
    }
}

mod generator_evaluate {
    use pigmentra_core::generator::evaluate::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::*,
        pigmentra_core::Reason,
        pigmentra_core::{
            math::{clamp01, to_byte, UNIT},
            Rect,
        },
        rayon::prelude::*,
        std::sync::atomic::{AtomicBool, Ordering},
        std::sync::Arc,
    };

    #[test]
    fn zeroed_gives_zeros_and_refuses_what_cannot_be_allocated() {
        assert!(zeroed(0).unwrap().is_empty());
        for size in [1, 7, 4096, 5_000_003, 40 << 20] {
            let v = zeroed(size).unwrap();
            assert_eq!((v.len(), v.capacity()), (size, size));
            assert!(v.iter().all(|b| *b == 0), "{size}");
        }
        // 書き込めて、解放しても壊れない
        let mut v = zeroed(1 << 20).unwrap();
        v.iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
        assert_eq!(v[255], 255);
        drop(v);
        assert_eq!(zeroed(usize::MAX), Err(Error::Allocation));
        assert_eq!(zeroed(isize::MAX as usize), Err(Error::Allocation));
    }
}

mod generator_kinds050 {
    use pigmentra_core::generator::kinds050::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::noisefn::{cell_hash, sin_cos_deg},
        pigmentra_core::generator::{unit, Error, MapKind},
        pigmentra_core::math::clamp01,
        pigmentra_core::ranges,
        pigmentra_core::Reason,
    };

    #[test]
    fn stripes_dots_grid_checker_and_border_follow_their_shapes() {
        let p = |shape, width| Pattern {
            shape,
            scale: 4.,
            width,
            ..Pattern::default()
        };
        // 縞: 1 つの繰り返し（u の 0.25）の真ん中が 1、端が 0
        let stripes = p(PatternShape::Stripes, 0.5);
        assert_eq!(stripes.value(0.125, 0.3), 1.);
        assert_eq!(stripes.value(0.01, 0.3), 0.);
        assert_eq!(stripes.value(0.25 + 0.125, 0.9), 1.);
        // 水玉: 升の真ん中が 1、角が 0
        let dots = p(PatternShape::Dots, 0.6);
        assert_eq!(dots.value(0.125, 0.125), 1.);
        assert_eq!(dots.value(0.01, 0.01), 0.);
        // 格子: 升の境が 1、真ん中が 0
        let grid = p(PatternShape::Grid, 0.2);
        assert_eq!(grid.value(0.25, 0.1), 1.);
        assert_eq!(grid.value(0.125, 0.125), 0.);
        // 市松: 隣の升は反対
        let checker = p(PatternShape::Checker, 0.5);
        assert_ne!(checker.value(0.125, 0.125), checker.value(0.375, 0.125));
        assert_eq!(checker.value(0.125, 0.125), checker.value(0.375, 0.375));
        // 縁: UV の縁から幅の半分まで 1
        let border = p(PatternShape::Border, 0.2);
        assert_eq!(border.value(0.05, 0.5), 1.);
        assert_eq!(border.value(0.5, 0.95), 1.);
        assert_eq!(border.value(0.5, 0.5), 0.);
        // ぼかしは 0〜1 の間をなめらかに
        let soft = Pattern {
            softness: 1.,
            ..stripes
        };
        let v = soft.value(0.0625, 0.3);
        assert!(v > 0. && v < 1., "{v}");
        // ずれ・回転
        let shifted = Pattern {
            offset: [0.5, 0.],
            ..stripes
        };
        assert_eq!(shifted.value(0.01, 0.3), 1.);
        let turned = Pattern {
            angle: 90.,
            ..stripes
        };
        assert_eq!(turned.value(0.3, 0.125), stripes.value(0.125, 0.3));
    }

    #[test]
    fn light_is_the_wrapped_lambert_with_ambient() {
        let up = Light {
            azimuth: 0.,
            elevation: 90.,
            softness: 0.,
            ambient: 0.,
        };
        let d = up.direction();
        assert!((d[1] - 1.).abs() < 1e-12);
        let n = |x: f64, y: f64, z: f64| [x, y, z].map(|v| (v * 0.5 + 0.5) * 65535.);
        assert!((up.value(n(0., 1., 0.), d).unwrap() - 1.).abs() < 1e-4);
        assert_eq!(up.value(n(0., -1., 0.), d), Some(0.));
        assert!(up.value(n(1., 0., 0.), d).unwrap() < 1e-4);
        let soft = Light {
            softness: 1.,
            ambient: 0.25,
            ..up
        };
        // 横向きは回り込みで半分、底上げで 0.25 + 0.75 × 0.5
        assert!((soft.value(n(1., 0., 0.), d).unwrap() - 0.625).abs() < 1e-4);
        assert_eq!(soft.value([32767.5; 3], d), None);
    }

    #[test]
    fn the_new_kinds_give_the_same_bytes_on_every_simd_path() {
        use pigmentra_core::generator::{
            evaluate, BoundGenerator, Image, Kind, Options, Settings, Target,
        };
        use pigmentra_core::math::simd::forced;
        let (w, h) = (23u32, 17u32);
        let mut source = Vec::new();
        for i in 0..w * h {
            source.extend_from_slice(&[(i * 5) as u8, (i * 9) as u8, (i * 2) as u8, (i * 7) as u8]);
        }
        let image = Image::new(&source, w, h).unwrap();
        let mut s = Settings::new(Kind::Pattern);
        s.pattern.shape = PatternShape::Dots;
        s.pattern.softness = 0.3;
        s.low = 0.1;
        s.invert = true;
        let b = BoundGenerator::bind(
            &s,
            &[],
            None,
            (w, h),
            Err(pigmentra_core::generator::anchor::Issue::NotChosen),
        )
        .unwrap();
        for target in [Target::Color, Target::Scalar, Target::Mask] {
            let run = || {
                evaluate(
                    &image,
                    &b,
                    pigmentra_core::Rect::new(0, 0, w, h),
                    target,
                    0.7,
                    &Options::default(),
                )
                .unwrap()
                .pixels
            };
            let expected = forced::with_level(pigmentra_core::math::simd::Level::Scalar, run);
            for level in forced::supported() {
                assert!(
                    forced::with_level(level, run) == expected,
                    "{target:?} {level:?}"
                );
            }
        }
    }

    #[test]
    fn mask_builder_levels_weights_and_combines() {
        let mut m = MaskBuilder::default();
        // 既定は曲率だけ、値のまま
        assert_eq!(m.used(), vec![MapKind::Curvature]);
        assert_eq!(m.value(|_| Some(0.3)), Some(0.3));
        m.inputs[1] = MaskInput {
            weight: 0.5,
            level: 0.5,
            contrast: 1.,
            invert: true,
        };
        let read = |k: MapKind| match k {
            MapKind::Curvature => Some(0.8),
            MapKind::AmbientOcclusion => Some(0.9),
            _ => None,
        };
        // AO 0.9 は 2 値で 1、反転して 0。掛ける: 0.8 × (1 − 0.5 + 0) = 0.4
        assert!((m.value(read).unwrap() - 0.4).abs() < 1e-12);
        m.combine = MaskCombine::Max;
        assert!((m.value(read).unwrap() - 0.8).abs() < 1e-12);
        m.combine = MaskCombine::Add;
        assert!((m.value(read).unwrap() - 0.8).abs() < 1e-12);
        // 被覆の無い画素は None、重み 0 のマップは読まない
        m.inputs[2].weight = 0.;
        assert_eq!(m.value(|k| (k != MapKind::Curvature).then_some(0.5)), None);
    }
}

mod generator_mixing {
    use pigmentra_core::generator::mixing::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::math::clamp01,
        pigmentra_core::math::simd::{self, Lanes},
        pigmentra_core::Rgba8,
    };

    fn c(r: u8, g: u8, b: u8) -> StopColor {
        StopColor::new(Rgba8::new(r, g, b, 255))
    }
    fn mix(
        a: StopColor,
        b: StopColor,
        t: f64,
        mode: MixMode,
        correction: LuminanceCorrection,
    ) -> [f64; 3] {
        pigmentra_core::generator::mixing::mix(&a, &b, t, mode, correction)
    }

    #[test]
    fn oklab_round_trips_and_has_the_known_anchors() {
        for rgb in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.2, 0.5, 0.8],
        ] {
            let back = oklab_to_linear(linear_to_oklab(rgb));
            for i in 0..3 {
                assert!((back[i] - rgb[i]).abs() < 1e-6, "{rgb:?} {back:?}");
            }
        }
        // 白は L = 1・a = b = 0、黒は 0
        let white = linear_to_oklab([1.0, 1.0, 1.0]);
        assert!((white[0] - 1.0).abs() < 1e-4 && white[1].abs() < 1e-4 && white[2].abs() < 1e-4);
        assert!(linear_to_oklab([0.0; 3]).iter().all(|v| v.abs() < 1e-9));
        // 赤は Oklab の公開の値（L 0.628、a 0.2249、b 0.1258）
        let red = linear_to_oklab([1.0, 0.0, 0.0]);
        assert!((red[0] - 0.6280).abs() < 1e-3, "{red:?}");
        assert!((red[1] - 0.2249).abs() < 1e-3, "{red:?}");
        assert!((red[2] - 0.1258).abs() < 1e-3, "{red:?}");
    }

    #[test]
    fn every_mode_returns_the_end_colours_exactly() {
        let (a, b) = (c(12, 200, 99), c(250, 3, 180));
        for mode in MixMode::ALL {
            for correction in LuminanceCorrection::ALL {
                assert_eq!(mix(a, b, 0.0, mode, correction), [12.0, 200.0, 99.0]);
                assert_eq!(mix(a, b, 1.0, mode, correction), [250.0, 3.0, 180.0]);
            }
        }
    }

    #[test]
    fn standard_is_the_old_straight_srgb_interpolation() {
        let m = mix(
            c(0, 100, 255),
            c(100, 200, 55),
            0.25,
            MixMode::Standard,
            LuminanceCorrection::High,
        );
        assert_eq!(m, [25.0, 125.0, 205.0]);
    }

    #[test]
    fn linear_light_mixing_is_brighter_than_srgb_mixing_for_black_and_white() {
        let m = mix(
            c(0, 0, 0),
            c(255, 255, 255),
            0.5,
            MixMode::Linear,
            LuminanceCorrection::None,
        );
        // 線形の 0.5 は sRGB で約 188
        assert!((m[0] - 188.0).abs() < 1.0, "{m:?}");
        assert!(m[0] > 127.5);
    }

    #[test]
    fn perceptual_mixing_keeps_a_grey_ramp_grey_and_lighter_correction_lightens_complements() {
        // 灰色どうしは a = b = 0 のまま（色が付かない）
        let g = mix(
            c(20, 20, 20),
            c(230, 230, 230),
            0.5,
            MixMode::Perceptual,
            LuminanceCorrection::None,
        );
        assert!(
            (g[0] - g[1]).abs() < 0.5 && (g[1] - g[2]).abs() < 0.5,
            "{g:?}"
        );
        // 補色どうし（青と黄）の真ん中は、補正が強いほど明るい
        let (blue, yellow) = (c(20, 40, 220), c(250, 230, 30));
        let lum = |m: [f64; 3]| 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
        let mut last = -1.0;
        for level in LuminanceCorrection::ALL {
            let m = mix(blue, yellow, 0.5, MixMode::Perceptual, level);
            let l = lum(m);
            assert!(l >= last, "{level:?}: {l} < {last}");
            last = l;
        }
        let none = lum(mix(
            blue,
            yellow,
            0.5,
            MixMode::Perceptual,
            LuminanceCorrection::None,
        ));
        let max = lum(mix(
            blue,
            yellow,
            0.5,
            MixMode::Perceptual,
            LuminanceCorrection::Max,
        ));
        assert!(max > none + 5.0, "{none} {max}");
        // 同じ色相どうし（彩度が落ちない）では、補正しても変わらない
        let (dark, light) = (c(40, 0, 0), c(255, 120, 120));
        let a = mix(
            dark,
            light,
            0.5,
            MixMode::Perceptual,
            LuminanceCorrection::None,
        );
        let b = mix(
            dark,
            light,
            0.5,
            MixMode::Perceptual,
            LuminanceCorrection::Max,
        );
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 12.0), "{a:?} {b:?}");
    }

    #[test]
    fn out_of_gamut_results_are_clamped_to_the_byte_range() {
        for t in [0.1, 0.3, 0.5, 0.7, 0.9] {
            for mode in MixMode::ALL {
                let m = mix(
                    c(0, 255, 255),
                    c(255, 0, 255),
                    t,
                    mode,
                    LuminanceCorrection::Max,
                );
                assert!(
                    m.iter().all(|v| (0.0..=255.0).contains(v)),
                    "{mode:?} {t}: {m:?}"
                );
            }
        }
    }

    #[test]
    fn saved_indices_round_trip_and_unknown_ones_are_refused() {
        for mode in MixMode::ALL {
            assert_eq!(MixMode::from_index(i64::from(mode.index())), Some(mode));
        }
        assert_eq!(MixMode::from_index(3), None);
        assert_eq!(MixMode::from_index(-1), None);
        for level in LuminanceCorrection::ALL {
            assert_eq!(
                LuminanceCorrection::from_index(i64::from(level.index())),
                Some(level)
            );
        }
        assert_eq!(LuminanceCorrection::from_index(5), None);
        assert_eq!(LuminanceCorrection::default(), LuminanceCorrection::High);
    }

    /// 0.4.x の式（OS の `powf`・`cbrt`・`hypot` を使う）。今の式との差を測る参照。
    mod libm {
        use pigmentra_core::generator::{LuminanceCorrection, MixMode};
        use pigmentra_core::math::clamp01;
        fn to_linear(byte: f64) -> f64 {
            let c = byte / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        fn to_srgb(linear: f64) -> f64 {
            let c = clamp01(linear);
            let v = if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            v * 255.0
        }
        fn linear_to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
            let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
            let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
            let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
            [
                0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
                1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
                0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
            ]
        }
        fn oklab_to_linear([lightness, a, b]: [f64; 3]) -> [f64; 3] {
            let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
            let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
            let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
            [
                4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
                -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
                -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
            ]
        }
        pub fn mix(
            ca: [f64; 3],
            cb: [f64; 3],
            t: f64,
            mode: MixMode,
            correction: LuminanceCorrection,
        ) -> [f64; 3] {
            if t <= 0.0 {
                return ca;
            }
            if t >= 1.0 {
                return cb;
            }
            match mode {
                MixMode::Standard => std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * t),
                MixMode::Linear => {
                    let (la, lb) = (ca.map(to_linear), cb.map(to_linear));
                    std::array::from_fn(|i| to_srgb(la[i] + (lb[i] - la[i]) * t))
                }
                MixMode::Perceptual => {
                    let oa = linear_to_oklab(ca.map(to_linear));
                    let ob = linear_to_oklab(cb.map(to_linear));
                    let mut m: [f64; 3] = std::array::from_fn(|i| oa[i] + (ob[i] - oa[i]) * t);
                    let k = correction.strength();
                    if k > 0.0 {
                        let chroma = |o: [f64; 3]| o[1].hypot(o[2]);
                        let lost = (1.0 - t) * chroma(oa) + t * chroma(ob) - chroma(m);
                        m[0] = (m[0] + k * lost.max(0.0)).min(1.0);
                    }
                    oklab_to_linear(m).map(to_srgb)
                }
            }
        }
    }

    /// 今の式（+ − × ÷ sqrt だけ）と 0.4.x の式（OS の数学の関数）の、丸めた 8 bit の値の差。分岐点の色の組 × 重みを密に。
    #[test]
    fn libm_free_formulas_match_the_previous_bytes() {
        let round = |v: f64| (v + 0.5).floor() as i32;
        let mut state = 0x1357_9bdfu64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as u32
        };
        let mut pairs: Vec<(Rgba8, Rgba8)> = Vec::new();
        let edge = [0u8, 1, 2, 10, 11, 127, 128, 254, 255];
        for &p in &edge {
            for &q in &edge {
                pairs.push((
                    Rgba8::new(p, q, 255 - p, 255),
                    Rgba8::new(q, 255 - q, p, 255),
                ));
            }
        }
        for _ in 0..3000 {
            let mut c = || Rgba8::new(next() as u8, next() as u8, next() as u8, 255);
            pairs.push((c(), c()));
        }
        let (mut values, mut differ, mut worst) = (0u64, 0u64, 0);
        for (a, b) in &pairs {
            let (sa, sb) = (StopColor::new(*a), StopColor::new(*b));
            for mode in [MixMode::Linear, MixMode::Perceptual] {
                for correction in [
                    LuminanceCorrection::None,
                    LuminanceCorrection::High,
                    LuminanceCorrection::Max,
                ] {
                    for k in 0..=512 {
                        let t = f64::from(k) / 512.0;
                        let now =
                            pigmentra_core::generator::mixing::mix(&sa, &sb, t, mode, correction);
                        let before = libm::mix(sa.srgb, sb.srgb, t, mode, correction);
                        for i in 0..3 {
                            let d = (round(now[i]) - round(before[i])).abs();
                            values += 1;
                            if d > 0 {
                                differ += 1;
                                worst = worst.max(d);
                            }
                        }
                    }
                }
            }
        }
        println!("値 {values}・違う値 {differ}・最大の差 {worst} 段");
        // この機械（glibc）では違う値は 0。OS の数学の関数が違えば、参照の側が丸めの境で 1 段ずれることがある
        assert!(worst <= 1, "最大の差 {worst}");
        assert!(differ * 100_000 <= values, "違う値 {differ} / {values}");
    }

    /// sRGB → 線形の光の表は式の値（OS の `powf` と 1 ULP 以内。glibc ではビットまで同じ）。
    #[test]
    fn srgb_table_is_the_formula() {
        for b in 0..=255u8 {
            let c = f64::from(b) / 255.0;
            let want = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
            let got = to_linear(b);
            assert!(
                (got.to_bits() as i64 - want.to_bits() as i64).abs() <= 1,
                "{b}: {got} {want}"
            );
        }
        assert_eq!(to_linear(0), 0.0);
        assert_eq!(to_linear(255), 1.0);
    }

    /// 立方根は OS の `cbrt` と 2 ULP 以内（どちらも正しく丸めた値から 1 ULP 以内）、0 は 0、寄せる段の境（1/8・1・8 の冪）でも同じ。
    #[test]
    fn cube_root_is_within_two_ulps_of_libm() {
        let mut xs: Vec<f64> = (0..=200_000)
            .map(|i| f64::from(i) / 200_000.0 * 1.02)
            .collect();
        xs.extend((-30..=3).map(|e| 8f64.powi(e)));
        xs.extend((-30..=3).map(|e| 8f64.powi(e) * 0.999_999_9));
        xs.extend([1e-300, 1e-12, 0.003_130_8, 0.04045]);
        for x in xs {
            let (got, want) = (cbrt(x), x.cbrt());
            assert!(
                (got.to_bits() as i64 - want.to_bits() as i64).abs() <= 2,
                "{x}: {got} {want}"
            );
        }
        assert_eq!(cbrt(0.0), 0.0);
    }

    /// `to_srgb` のレーンの式は、画素ごとの式と同じビット（0 と 1 の外・冪と直線の境の前後・密な掃引を、この CPU が持つ全部の道で）。
    #[test]
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn srgb_lanes_equal_the_scalar_formula_on_every_simd_level() {
        unsafe fn check<V: Lanes>() {
            let edge = 0.003_130_8f64;
            let mut xs: Vec<f64> = (0..=100_000).map(|i| f64::from(i) / 100_000.0).collect();
            xs.extend([
                -1.0,
                -0.0,
                0.0,
                1.0,
                1.5,
                f64::MIN_POSITIVE,
                edge,
                f64::from_bits(edge.to_bits() + 1),
                f64::from_bits(edge.to_bits() - 1),
                0.125,
                0.015_625,
                1.0 - f64::EPSILON,
            ]);
            while !xs.len().is_multiple_of(V::N) {
                xs.push(0.5);
            }
            for chunk in xs.chunks(V::N) {
                let mut got = [0.0; 4];
                V::store_f64(&mut got, to_srgb_lanes::<V>(V::load_f64(chunk)));
                for (g, x) in got.iter().zip(chunk) {
                    assert_eq!(g.to_bits(), to_srgb(*x).to_bits(), "{x}");
                }
            }
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }
}

mod generator_noise {
    use pigmentra_core::generator::noise::*;
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Lanes;

    /// 引き直しの無い素直な式（格子の値を使い回さない）。
    fn plain(p: [f64; 3], seed: u32) -> f64 {
        let (fx, fy, fz) = (p[0].floor(), p[1].floor(), p[2].floor());
        let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
        let (u, v, w) = (fade(p[0] - fx), fade(p[1] - fy), fade(p[2] - fz));
        let hx0 = hash(seed ^ ix as u32);
        let hx1 = hash(seed ^ ix.wrapping_add(1) as u32);
        let c00 = lerp(lattice(hx0, iy, iz), lattice(hx1, iy, iz), u);
        let c10 = lerp(lattice(hx0, iy + 1, iz), lattice(hx1, iy + 1, iz), u);
        let c01 = lerp(lattice(hx0, iy, iz + 1), lattice(hx1, iy, iz + 1), u);
        let c11 = lerp(
            lattice(hx0, iy + 1, iz + 1),
            lattice(hx1, iy + 1, iz + 1),
            u,
        );
        lerp(lerp(c00, c10, v), lerp(c01, c11, v), w)
    }
    fn plain_fractal(mut p: [f64; 3], seeds: [u32; 4]) -> f64 {
        let (mut sum, mut weight, mut total) = (0., 1., 0.);
        for seed in seeds {
            sum += weight * plain(p, seed);
            total += weight;
            p = p.map(|v| v * 2.);
            weight *= 0.5;
        }
        sum / total
    }

    /// 同じ格子に入る画素・別の格子に入る画素・z が整数（補間の重み 0）の画素の混ざった並びで、使い回しの有無によらず同じビットになる。
    #[test]
    fn cached_noise_equals_the_plain_formula_bit_for_bit() {
        let seeds = seeds(19381);
        let mut cache = Cache::new();
        let mut state = 7u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f64 / (1u32 << 24) as f64
        };
        let mut checked = 0;
        // 隣り合う画素（ほとんど同じ格子）と、とびとびの画素（ほとんど別の格子）、z が 0 の面（UV の空間）
        for case in 0..3 {
            for i in 0..4000 {
                let t = i as f64;
                let p = match case {
                    0 => [t * 0.013 - 8., 5.3 + t * 0.002, -1.7 + t * 0.0007],
                    1 => [next() * 40. - 20., next() * 40. - 20., next() * 40. - 20.],
                    _ => [t * 0.021, 3.0 + (i / 500) as f64 * 0.37, 0.],
                };
                assert_eq!(
                    fractal(p, seeds, &mut cache).to_bits(),
                    plain_fractal(p, seeds).to_bits(),
                    "{p:?}"
                );
                assert_eq!(
                    fractal_pixel(p, seeds).to_bits(),
                    plain_fractal(p, seeds).to_bits(),
                    "{p:?}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 12000);
    }

    /// z の重みが 0 の画素のあとに、同じ格子で重みが 0 でない画素が来ても、z + 1 の側を引き直して同じ値になる。
    #[test]
    fn a_cell_filled_without_the_upper_corners_is_completed_when_needed() {
        let seeds = seeds(5);
        let mut cache = Cache::new();
        for z in [0., 0.5, 0., 0.25, 0.0001] {
            let p = [3.3, 4.4, z];
            assert_eq!(
                fractal(p, seeds, &mut cache).to_bits(),
                plain_fractal(p, seeds).to_bits(),
                "{p:?}"
            );
        }
    }

    /// SIMD の道（AVX2・SSE4.1・NEON）の N 画素ぶんの値は、1 画素の式とビットまで同じ。同じ格子に入る組・またぐ組・z が整数の組・負の座標・
    /// 大きな座標を通る。
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn lane_noise_equals_the_plain_formula_on_every_simd_level() {
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: Lanes>() {
            let mut state = 0x9e37_79b9u32;
            let mut next = move || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f64 / (1u32 << 24) as f64
            };
            for seed in [0u32, 19381, 0xdead_beef] {
                let seeds = seeds(seed as i32);
                let mut cache = Cache::new();
                for case in 0..5 {
                    for i in 0..1200 {
                        let t = i as f64;
                        let mut at = [[0.; 4]; 3];
                        for k in 0..V::N {
                            let t = t * V::N as f64 + k as f64;
                            let x = match case {
                                0 => t * 0.0011 - 3.,
                                1 => next() * 60. - 30.,
                                2 => t * 0.013,
                                3 => -50. + t * 0.0021,
                                _ => (t * 0.07).floor() * 0.5 + (k as f64) * 1e-9,
                            };
                            let y = match case {
                                0 => 5.3 + t * 0.0004,
                                1 => next() * 60. - 30.,
                                2 => 3.0 + (i / 400) as f64 * 0.37,
                                3 => 7.7,
                                _ => 2.5,
                            };
                            let z = match case {
                                0 => -1.7 + t * 0.0001,
                                1 => next() * 60. - 30.,
                                2 | 4 => 0.,
                                _ => 1.25,
                            };
                            for (axis, v) in [x, y, z].into_iter().enumerate() {
                                at[axis][k] = v;
                            }
                        }
                        let p = [
                            V::load_f64(&at[0]),
                            V::load_f64(&at[1]),
                            V::load_f64(&at[2]),
                        ];
                        let mut got = [0.; 4];
                        V::store_f64(&mut got, fractal_lanes::<V>(p, seeds, &mut cache));
                        for k in 0..V::N {
                            let want = plain_fractal([at[0][k], at[1][k], at[2][k]], seeds);
                            assert_eq!(
                                got[k].to_bits(),
                                want.to_bits(),
                                "case {case} lane {k} {:?}",
                                [at[0][k], at[1][k], at[2][k]]
                            );
                        }
                    }
                }
            }
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }
}

mod generator_noisefn {
    use pigmentra_core::generator::noise::hash;
    use pigmentra_core::generator::noisefn::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::noise::{fade_lanes, lerp_lanes},
        pigmentra_core::math::simd::{self, Lanes},
    };

    /// 使い回しの無い素直な式（格子の値を使い回さない。この最適化の前の実装そのまま）。
    mod plain {
        use super::*;
        #[inline]
        fn corner(seed: u32, x: i32, y: i32, z: i32, per: [i32; 2]) -> u32 {
            cell_hash(seed, wrap(x, per[0]), wrap(y, per[1]), z)
        }
        pub fn value3(p: [f64; 3], seed: u32, per: [i32; 2]) -> f64 {
            let (fx, fy, fz) = (p[0].floor(), p[1].floor(), p[2].floor());
            let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
            let (u, v, w) = (fade(p[0] - fx), fade(p[1] - fy), fade(p[2] - fz));
            let c = |dx, dy, dz| unit24(corner(seed, ix + dx, iy + dy, iz + dz, per));
            let x00 = lerp(c(0, 0, 0), c(1, 0, 0), u);
            let x10 = lerp(c(0, 1, 0), c(1, 1, 0), u);
            let x01 = lerp(c(0, 0, 1), c(1, 0, 1), u);
            let x11 = lerp(c(0, 1, 1), c(1, 1, 1), u);
            lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
        }
        fn grad(h: u32, x: f64, y: f64, z: f64) -> f64 {
            match (h >> 20) & 15 {
                0 | 12 => x + y,
                1 | 13 => y - x,
                2 => x - y,
                3 => -x - y,
                4 => x + z,
                5 => z - x,
                6 => x - z,
                7 => -x - z,
                8 => y + z,
                9 => z - y,
                10 => y - z,
                11 => -y - z,
                14 => z - y,
                _ => -y - z,
            }
        }
        pub fn perlin3(p: [f64; 3], seed: u32, per: [i32; 2]) -> f64 {
            let (fx, fy, fz) = (p[0].floor(), p[1].floor(), p[2].floor());
            let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
            let (x, y, z) = (p[0] - fx, p[1] - fy, p[2] - fz);
            let (u, v, w) = (fade(x), fade(y), fade(z));
            let g = |dx: i32, dy: i32, dz: i32| {
                grad(
                    corner(seed, ix + dx, iy + dy, iz + dz, per),
                    x - dx as f64,
                    y - dy as f64,
                    z - dz as f64,
                )
            };
            let x00 = lerp(g(0, 0, 0), g(1, 0, 0), u);
            let x10 = lerp(g(0, 1, 0), g(1, 1, 0), u);
            let x01 = lerp(g(0, 0, 1), g(1, 0, 1), u);
            let x11 = lerp(g(0, 1, 1), g(1, 1, 1), u);
            let n = lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
            (0.5 + 0.5 * n * PERLIN_SPREAD).clamp(0., 1.)
        }
        pub fn worley3(p: [f64; 3], seed: u32, per: [i32; 2]) -> Cells {
            let (fx, fy, fz) = (p[0].floor(), p[1].floor(), p[2].floor());
            let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
            let (mut d1, mut d2) = (f64::MAX, f64::MAX);
            let mut id = 0;
            let mut point = [0.; 3];
            for dz in -1..=1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                        let h = corner(seed, cx, cy, cz, per);
                        let q = [
                            cx as f64 + unit24(h),
                            cy as f64 + unit24(hash(h ^ 0x68bc_21eb)),
                            cz as f64 + unit24(hash(h ^ 0x02e5_be93)),
                        ];
                        let (a, b, c) = (q[0] - p[0], q[1] - p[1], q[2] - p[2]);
                        let d = a * a + b * b + c * c;
                        if d < d1 {
                            d2 = d1;
                            d1 = d;
                            id = h;
                            point = q;
                        } else if d < d2 {
                            d2 = d;
                        }
                    }
                }
            }
            Cells {
                f1: d1.sqrt(),
                f2: d2.sqrt(),
                id,
                point,
            }
        }
    }

    #[test]
    fn value2_gradient_is_the_z0_value_noise_and_its_slope() {
        for (i, seed) in [0u32, 7, 0xdead_beef].into_iter().enumerate() {
            for k in 0..200 {
                let x = -13.7 + k as f64 * 0.173 + i as f64;
                let y = 5.1 - k as f64 * 0.091;
                let (n, g) = value2_gradient(x, y, seed);
                assert_eq!(
                    n.to_bits(),
                    plain::value3([x, y, 0.], seed, [0, 0]).to_bits()
                );
                // 勾配は差分と合う
                let e = 1e-6;
                let nx = (plain::value3([x + e, y, 0.], seed, [0, 0])
                    - plain::value3([x - e, y, 0.], seed, [0, 0]))
                    / (2. * e);
                let ny = (plain::value3([x, y + e, 0.], seed, [0, 0])
                    - plain::value3([x, y - e, 0.], seed, [0, 0]))
                    / (2. * e);
                assert!(
                    (g[0] - nx).abs() < 1e-5 && (g[1] - ny).abs() < 1e-5,
                    "{x} {y}"
                );
            }
        }
    }

    #[test]
    fn sin_cos_matches_the_library_closely() {
        let mut worst: f64 = 0.;
        for i in -3600..=3600 {
            let deg = i as f64 * 0.1;
            let (s, c) = sin_cos_deg(deg);
            let (rs, rc) = (deg.to_radians()).sin_cos();
            worst = worst.max((s - rs).abs()).max((c - rc).abs());
        }
        assert!(worst < 1e-13, "{worst}");
        assert_eq!(sin_cos_deg(0.), (0., 1.));
        assert_eq!(sin_cos_deg(90.).0, 1.);
    }
    #[test]
    fn periodic_noise_tiles() {
        let per = [5, 3];
        for seed in [1u32, 77] {
            for i in 0..20 {
                let p = [i as f64 * 0.37 + 0.11, i as f64 * 0.21 + 0.4, 0.];
                let q = [p[0] + 5., p[1] + 3., 0.];
                // 小数部は足し算の丸めで 1 ULP ずれ得るので、ビットでなく近さで比べる
                let (mut va, mut vb) = (ValueCell::EMPTY, ValueCell::EMPTY);
                assert!(
                    (value3(p, seed, per, &mut va) - value3(q, seed, per, &mut vb)).abs() < 1e-9
                );
                let (mut pa, mut pb) = (PerlinCell::EMPTY, PerlinCell::EMPTY);
                assert!(
                    (perlin3(p, seed, per, &mut pa) - perlin3(q, seed, per, &mut pb)).abs() < 1e-9
                );
                let (mut wa, mut wb) = (WorleyCell::EMPTY, WorleyCell::EMPTY);
                let (a, b) = (
                    worley3(p, seed, per, &mut wa),
                    worley3(q, seed, per, &mut wb),
                );
                assert!((a.f1 - b.f1).abs() < 1e-9 && (a.f2 - b.f2).abs() < 1e-9);
            }
        }
    }
    #[test]
    fn ranges_are_unit() {
        let (mut va, mut pa, mut wa) = (ValueCell::EMPTY, PerlinCell::EMPTY, WorleyCell::EMPTY);
        for i in 0..2000 {
            let p = [i as f64 * 0.173, i as f64 * 0.311 - 40., i as f64 * 0.093];
            for v in [
                value3(p, 9, [0, 0], &mut va),
                perlin3(p, 9, [0, 0], &mut pa),
            ] {
                assert!((0. ..=1.).contains(&v), "{v}");
            }
            let c = worley3(p, 9, [0, 0], &mut wa);
            assert!(c.f1 <= c.f2 && c.f1 >= 0.);
        }
    }

    /// 同じ格子に入る画素の並び（使い回しが効く）・とびとびの画素（引き直す）・UV の周期つき・負の座標で、使い回しの有無によらず
    /// 素直な式と同じビットになる。
    #[test]
    fn cached_primitives_equal_the_plain_formulas_bit_for_bit() {
        let mut state = 0x2545_f491u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f64 / (1u32 << 24) as f64
        };
        let mut checked = 0;
        for per in [[0, 0], [7, 5], [64, 1]] {
            for seed in [0u32, 0xdead_beef, 12345] {
                let (mut va, mut pa, mut wa) =
                    (ValueCell::EMPTY, PerlinCell::EMPTY, WorleyCell::EMPTY);
                for case in 0..3 {
                    for i in 0..1500 {
                        let t = i as f64;
                        let p = match case {
                            0 => [t * 0.013 - 8., 5.3 + t * 0.002, -1.7 + t * 0.0007],
                            1 => [next() * 40. - 20., next() * 40. - 20., next() * 40. - 20.],
                            _ => [t * 0.021, 3.0 + (i / 500) as f64 * 0.37, 0.25],
                        };
                        assert_eq!(
                            value3(p, seed, per, &mut va).to_bits(),
                            plain::value3(p, seed, per).to_bits(),
                            "value {p:?} {per:?}"
                        );
                        assert_eq!(
                            perlin3(p, seed, per, &mut pa).to_bits(),
                            plain::perlin3(p, seed, per).to_bits(),
                            "perlin {p:?} {per:?}"
                        );
                        let (a, b) = (worley3(p, seed, per, &mut wa), plain::worley3(p, seed, per));
                        assert_eq!(a.f1.to_bits(), b.f1.to_bits(), "worley f1 {p:?} {per:?}");
                        assert_eq!(a.f2.to_bits(), b.f2.to_bits(), "worley f2 {p:?} {per:?}");
                        assert_eq!(a.id, b.id, "worley id {p:?} {per:?}");
                        assert_eq!(
                            a.point.map(f64::to_bits),
                            b.point.map(f64::to_bits),
                            "worley point {p:?} {per:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 3 * 3 * 3 * 1500);
    }

    /// SIMD の道（AVX2・SSE4.1・NEON）の N 画素ぶんの値・Worley の ID と点・sin/cos・ハッシュの [0, 1) は、1 画素の式とビットまで同じ。
    /// 同じ格子に入る組・またぐ組・UV の周期つき・負の座標を通る。
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn lane_primitives_equal_the_plain_formulas_on_every_simd_level() {
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: Lanes>() {
            let mut state = 0x1357_9bdfu32;
            let mut next = move || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f64 / (1u32 << 24) as f64
            };
            for per in [[0, 0], [7, 5]] {
                for seed in [0u32, 0xdead_beef] {
                    let (mut va, mut pa, mut wa) =
                        (ValueCell::EMPTY, PerlinCell::EMPTY, WorleyCell::EMPTY);
                    for case in 0..4 {
                        for i in 0..800 {
                            let mut at = [[0.; 4]; 3];
                            for k in 0..V::N {
                                let t = (i * V::N + k) as f64;
                                let x = match case {
                                    0 => t * 0.0013 - 3.,
                                    1 => next() * 40. - 20.,
                                    2 => t * 0.017,
                                    _ => -30. + t * 0.0031,
                                };
                                let y = match case {
                                    0 => 5.3 + t * 0.0005,
                                    1 => next() * 40. - 20.,
                                    2 => 3. + (i / 300) as f64 * 0.41,
                                    _ => 7.7,
                                };
                                let z = match case {
                                    0 => -1.7 + t * 0.0001,
                                    1 => next() * 40. - 20.,
                                    _ => 0.25,
                                };
                                for (axis, v) in [x, y, z].into_iter().enumerate() {
                                    at[axis][k] = v;
                                }
                            }
                            let p = [
                                V::load_f64(&at[0]),
                                V::load_f64(&at[1]),
                                V::load_f64(&at[2]),
                            ];
                            let mut got = [[0.; 4]; 8];
                            V::store_f64(&mut got[0], value3_lanes::<V>(p, seed, per, &mut va));
                            V::store_f64(&mut got[1], perlin3_lanes::<V>(p, seed, per, &mut pa));
                            let c = worley3_lanes::<V>(p, seed, per, &mut wa);
                            V::store_f64(&mut got[2], c.f1);
                            V::store_f64(&mut got[3], c.f2);
                            V::store_f64(&mut got[4], c.id);
                            V::store_f64(&mut got[5], c.point[0]);
                            V::store_f64(&mut got[6], c.point[1]);
                            V::store_f64(&mut got[7], c.point[2]);
                            for k in 0..V::N {
                                let q = [at[0][k], at[1][k], at[2][k]];
                                let w = plain::worley3(q, seed, per);
                                let want = [
                                    plain::value3(q, seed, per),
                                    plain::perlin3(q, seed, per),
                                    w.f1,
                                    w.f2,
                                    f64::from(w.id),
                                    w.point[0],
                                    w.point[1],
                                    w.point[2],
                                ];
                                for (which, (g, e)) in got.iter().zip(want).enumerate() {
                                    assert_eq!(
                                        g[k].to_bits(),
                                        e.to_bits(),
                                        "case {case} lane {k} 種類 {which} {q:?} {per:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
            // sin・cos と unit24 は値の並びを直接比べる（度は −400〜800、ハッシュは 32 ビットの全域から）
            let mut degs = Vec::new();
            for i in 0..4000 {
                degs.push(-400. + i as f64 * 0.3);
                degs.push(next() * 180.);
            }
            degs.extend([0., 90., 180., 270., 360., -90., 45.5, 719.99]);
            for chunk in degs.chunks(V::N) {
                if chunk.len() < V::N {
                    continue;
                }
                let (s, c) = sin_cos_deg_lanes::<V>(V::load_f64(chunk));
                let (mut ss, mut cc) = ([0.; 4], [0.; 4]);
                V::store_f64(&mut ss, s);
                V::store_f64(&mut cc, c);
                for k in 0..V::N {
                    let (ws, wc) = sin_cos_deg(chunk[k]);
                    assert_eq!(ss[k].to_bits(), ws.to_bits(), "sin {}", chunk[k]);
                    assert_eq!(cc[k].to_bits(), wc.to_bits(), "cos {}", chunk[k]);
                }
            }
            for i in 0..5000u32 {
                let hs: Vec<u32> = (0..V::N)
                    .map(|k| match i % 3 {
                        0 => hash(i * 7 + k as u32),
                        1 => u32::MAX - i * 13 - k as u32,
                        _ => (i << 8) + k as u32,
                    })
                    .collect();
                let lanes: Vec<f64> = hs.iter().map(|h| f64::from(*h)).collect();
                let mut got = [0.; 4];
                V::store_f64(&mut got, unit24_lanes::<V>(V::load_f64(&lanes)));
                for k in 0..V::N {
                    assert_eq!(
                        got[k].to_bits(),
                        unit24(hs[k]).to_bits(),
                        "unit24 {}",
                        hs[k]
                    );
                }
            }
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }

    /// 27 点の探索を 3 つの範囲に割って畳んでも、1 本の列で走査した結果と同じ（同じ距離が走査の順で先の点に勝つ・2 番目が重なる場合を含む）。
    /// 座標を粗い格子の上に置いて、同じ距離・同じ最寄りを大量に作る。
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn partitioned_nearest_search_equals_the_sequential_scan_including_ties() {
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: Lanes>() {
            let mut state = 0x7777_1234u32;
            let mut next = move |n: u32| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) % n
            };
            let mut ties = 0;
            for _ in 0..4000 {
                let coarse = 2 + next(4);
                let grid = |v: u32| f64::from(v) / f64::from(coarse);
                let mut points = [Point { q: [0.; 3], h: 0 }; 27];
                for (k, pt) in points.iter_mut().enumerate() {
                    pt.q = [
                        grid(next(coarse * 3)) - 1.,
                        grid(next(coarse * 3)) - 1.,
                        grid(next(coarse * 3)) - 1.,
                    ];
                    pt.h = k as u32;
                }
                let mut at = [[0.; 4]; 3];
                for k in 0..V::N {
                    for axis in 0..3 {
                        at[axis][k] = grid(next(coarse * 2));
                    }
                }
                let p = [
                    V::load_f64(&at[0]),
                    V::load_f64(&at[1]),
                    V::load_f64(&at[2]),
                ];
                let (d1, d2, winner) = nearest_lanes::<V>(&points, p);
                let (only1, only2) = nearest_distances_lanes::<V>(&points, p);
                let (mut a, mut b, mut w) = ([0.; 4], [0.; 4], [0.; 4]);
                let (mut c, mut e) = ([0.; 4], [0.; 4]);
                V::store_f64(&mut a, d1);
                V::store_f64(&mut b, d2);
                V::store_f64(&mut w, winner);
                V::store_f64(&mut c, only1);
                V::store_f64(&mut e, only2);
                for k in 0..V::N {
                    // 元の走査（1 本の列）
                    let (mut e1, mut e2, mut ew) = (f64::MAX, f64::MAX, 0usize);
                    let mut same = 0;
                    for (j, pt) in points.iter().enumerate() {
                        let (x, y, z) =
                            (pt.q[0] - at[0][k], pt.q[1] - at[1][k], pt.q[2] - at[2][k]);
                        let d = x * x + y * y + z * z;
                        if d == e1 {
                            same += 1;
                        }
                        if d < e1 {
                            e2 = e1;
                            e1 = d;
                            ew = j;
                        } else if d < e2 {
                            e2 = d;
                        }
                    }
                    ties += same;
                    assert_eq!(a[k].to_bits(), e1.to_bits(), "最寄り");
                    assert_eq!(b[k].to_bits(), e2.to_bits(), "2 番目");
                    assert_eq!(c[k].to_bits(), e1.to_bits(), "最寄り（距離だけ）");
                    assert_eq!(e[k].to_bits(), e2.to_bits(), "2 番目（距離だけ）");
                    assert_eq!(w[k] as usize, ew, "勝者");
                }
            }
            assert!(ties > 500, "同じ距離の場合が足りない: {ties}");
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }
}

mod generator_procedural {
    use pigmentra_core::generator::procedural::*;
    use pigmentra_core::generator::Settings;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neon;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2, Sse41};
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::noisefn::{
            perlin3_lanes, value3_lanes, worley3_lanes, worley_distances_lanes, CellsLanes,
        },
        pigmentra_core::generator::{
            grunge,
            noisefn::{
                cell_hash, perlin3, sin_cos_deg, unit24, value3, worley3, Cells, PerlinCell,
                ValueCell, WorleyCell, MAX_OCTAVES,
            },
            unit, Error, Inactive, Kind, Map, MapKind, MapState,
        },
        pigmentra_core::math::simd::{self, Lanes},
        pigmentra_core::Reason,
    };

    fn every_setting() -> Vec<(String, Settings)> {
        let mut v = Vec::new();
        for basis in [NoiseBasis::Value, NoiseBasis::Perlin, NoiseBasis::Worley] {
            for fractal in [
                FractalMode::Fbm,
                FractalMode::Ridged,
                FractalMode::Turbulence,
            ] {
                for cell in [CellOutput::F1, CellOutput::F2, CellOutput::F2MinusF1] {
                    let mut s = Settings::new(Kind::Noise);
                    s.procedural.basis = basis;
                    s.procedural.fractal = fractal;
                    s.procedural.cell_output = cell;
                    s.procedural.seed = 7;
                    v.push((format!("noise-{basis:?}-{fractal:?}-{cell:?}"), s));
                }
            }
        }
        for preset in GrungePreset::ALL {
            let mut s = Settings::grunge(preset);
            s.procedural.seed = 7;
            v.push((format!("grunge-{}", preset.id()), s));
        }
        v
    }

    /// 格子の覚えを使わずに（呼ぶたびに空の領域で）式を評価する。
    fn recipe(plan: &Plan, b: [f64; 3]) -> f64 {
        let mut scratch = plan.scratch();
        plan.recipe(b, &mut scratch.sets[0])
    }

    fn uv_plan(s: &Settings, dimensions: (u32, u32)) -> Plan {
        let mut s = s.clone();
        s.procedural.space = ProceduralSpace::Uv;
        let plan = Plan::new(&s, &[None; 10], dimensions).unwrap();
        assert!(plan.is_uv() && plan.fallback.is_none());
        plan
    }

    /// UV の模様は周期が `counts`（長い辺に 1/scale 個）で、x にも y にも 1 周期ずらすと同じ値になる（継ぎ目が出ない）。
    /// 画素の差の平均で見ると、細かい模様では巻き忘れが「もともと大きい差」に埋もれるので、式の値そのものを比べる。
    #[test]
    fn every_recipe_is_periodic_over_the_uv_counts_for_every_basis_and_preset() {
        let mut state = 0x2545_f491u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f64 / (1u32 << 24) as f64
        };
        for (name, base) in every_setting() {
            // 比べる相手: 半周期ずらすと、どこかでは大きく違う値になる（式が定数や、周期より短い繰り返しではない）
            let mut most_different = 0f64;
            for scale in [0.07, 0.1, 0.25, 0.5] {
                for bleed in [0., 0.5] {
                    for dimensions in [(64u32, 64u32), (96, 40), (40, 96)] {
                        let mut s = base.clone();
                        s.procedural.scale = scale;
                        s.procedural.bleed = bleed;
                        let plan = uv_plan(&s, dimensions);
                        let (nx, ny) = (plan.counts[0] as f64, plan.counts[1] as f64);
                        for _ in 0..40 {
                            let b = [next() * nx, next() * ny, 0.];
                            let here = recipe(&plan, b);
                            let across_x = recipe(&plan, [b[0] + nx, b[1], 0.]);
                            let across_y = recipe(&plan, [b[0], b[1] + ny, 0.]);
                            let across_both = recipe(&plan, [b[0] + nx, b[1] + ny, 0.]);
                            for (what, v) in [("x", across_x), ("y", across_y), ("xy", across_both)]
                            {
                                // 足し算の丸めで小数部が 1 ULP ずれ得るので、ビットでなく近さで比べる
                                assert!(
                                    (here - v).abs() < 1e-6,
                                    "{name} scale {scale} bleed {bleed} {dimensions:?}: {what} に 1 周期ずらすと {here} が {v} になる（{b:?}）"
                                );
                            }
                            for half in [[nx * 0.5, 0.], [0., ny * 0.5]] {
                                let moved = recipe(&plan, [b[0] + half[0], b[1] + half[1], 0.]);
                                most_different = most_different.max((here - moved).abs());
                            }
                        }
                    }
                }
            }
            assert!(
                most_different > 0.2,
                "{name}: 半周期ずらしても変わらない（{most_different}）"
            );
        }
    }

    /// 隣の画素へ進めながら格子の覚えを使い回した値は、画素ごとに空の領域で評価した値とビットまで同じ（覚えが違う格子の値を返さない）。
    /// 位置・向き・UV の座標が、同じ格子に居続ける・隣の格子へ越える・飛ぶ、のどれもを通る。
    #[test]
    fn reusing_the_cells_along_a_scanline_never_changes_a_value() {
        const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let data = [0u16; 16 * 16 * 3];
        let cover = [1u8; 16 * 16];
        let map = |kind| Map {
            kind,
            width: 16,
            height: 16,
            data: &data,
            coverage: &cover,
            bounds_min: [-1., -2., -3.],
            bounds_max: [2., 3., 1.],
            condition_key: KEY,
            state: MapState::Current,
        };
        let (position, normal) = (map(MapKind::Position), map(MapKind::WorldNormal));
        let mut maps: [Option<&Map<'_>>; 10] = [None; 10];
        maps[MapKind::Position as usize] = Some(&position);
        maps[MapKind::WorldNormal as usize] = Some(&normal);
        let mut checked = 0;
        let settings = every_setting();
        for (name, base) in &settings {
            for space in [
                ProceduralSpace::Position,
                ProceduralSpace::Triplanar,
                ProceduralSpace::Uv,
            ] {
                for bleed in [0., 0.4] {
                    let mut s = base.clone();
                    s.procedural.space = space;
                    s.procedural.bleed = bleed;
                    s.procedural.rotation = [13., -27., 41.];
                    s.procedural.scale = 0.03;
                    let plan = Plan::new(&s, &maps, (16, 16)).unwrap();
                    let mut shared = plan.scratch();
                    for i in 0..400u32 {
                        let t = i as f64;
                        // 3 つの区間: ゆっくり進む（同じ格子が続く）・速く進む（毎画素ちがう格子）・向きが回って重みが入れ替わる
                        let (pos, n) = match i / 100 {
                            0 => (
                                [10000. + 9. * t, 20000. + 3. * t, 30000. + t],
                                [0.2, 0.9, 0.3],
                            ),
                            1 => (
                                [5000. + 631. * t, 40000. - 377. * t, 700. * t],
                                [0.9, 0.1, 0.2],
                            ),
                            _ => (
                                [30000. + t, 31000. + 2. * t, 32000. + 3. * t],
                                [(t * 0.07).cos(), (t * 0.05).sin(), 0.3 + (t * 0.03).sin()],
                            ),
                        };
                        let n = n.map(|v: f64| (v * 0.5 + 0.5) * 65535.);
                        let (x, y) = (i % 16, i / 16 % 16);
                        let mut fresh = plan.scratch();
                        let a = plan.value(x, y, (16, 16), Some(pos), Some(n), &mut shared);
                        let b = plan.value(x, y, (16, 16), Some(pos), Some(n), &mut fresh);
                        assert_eq!(
                            a.map(f64::to_bits),
                            b.map(f64::to_bits),
                            "{name} {space:?} bleed {bleed} i {i}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, settings.len() * 3 * 2 * 400);
    }

    /// SIMD の道（AVX2・SSE4.1・NEON）の N 画素ぶんの値は、1 画素ずつ（`Plan::value`）の値とビットまで同じ。全部のノイズの種類・プリセット・空間・
    /// にじみ・回転で、位置・向き・UV の座標が同じ格子に居続ける・隣の格子へ越える・飛ぶ、のどれもを通り、向きの定まらない画素
    /// （`None`）の組は、1 つでも `None` があれば組全体が `None` になる。
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn lane_values_equal_single_pixel_values_on_every_simd_level() {
        const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        #[inline(never)]
        unsafe fn value_lanes<V: GenLanes>(
            plan: &Plan,
            x: u32,
            y: u32,
            position: [V::F; 3],
            normal: [V::F; 3],
            scratch: &mut PlanScratch,
        ) -> Option<V::F> {
            plan.value_lanes::<V>(x, y, (16, 16), position, normal, scratch)
        }
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: GenLanes>() {
            let data = [0u16; 16 * 16 * 3];
            let cover = [1u8; 16 * 16];
            let map = |kind| Map {
                kind,
                width: 16,
                height: 16,
                data: &data,
                coverage: &cover,
                bounds_min: [-1., -2., -3.],
                bounds_max: [2., 3., 1.],
                condition_key: KEY,
                state: MapState::Current,
            };
            let (position, normal) = (map(MapKind::Position), map(MapKind::WorldNormal));
            let mut maps: [Option<&Map<'_>>; 10] = [None; 10];
            maps[MapKind::Position as usize] = Some(&position);
            maps[MapKind::WorldNormal as usize] = Some(&normal);
            let mut lanes_used = 0;
            for (name, base) in every_setting() {
                for space in [
                    ProceduralSpace::Position,
                    ProceduralSpace::Triplanar,
                    ProceduralSpace::Uv,
                ] {
                    for bleed in [0., 0.4] {
                        let mut s = base.clone();
                        s.procedural.space = space;
                        s.procedural.bleed = bleed;
                        s.procedural.rotation = [13., -27., 41.];
                        s.procedural.scale = 0.03;
                        let plan = Plan::new(&s, &maps, (16, 16)).unwrap();
                        let mut shared = plan.scratch();
                        for i in 0..150u32 {
                            let mut pos = [[0.; 4]; 3];
                            let mut nrm = [[0.; 4]; 3];
                            for k in 0..V::N {
                                let t = (i * V::N as u32 + k as u32) as f64;
                                let (p, n) = match i / 50 {
                                    0 => (
                                        [10000. + 9. * t, 20000. + 3. * t, 30000. + t],
                                        [0.2, 0.9, 0.3],
                                    ),
                                    1 => (
                                        [5000. + 631. * t, 40000. - 377. * t, 700. * t],
                                        [0.9, 0.1, 0.2],
                                    ),
                                    _ => (
                                        [30000. + t, 31000. + 2. * t, 32000. + 3. * t],
                                        [
                                            (t * 0.07).cos(),
                                            (t * 0.05).sin(),
                                            0.3 + (t * 0.03).sin(),
                                        ],
                                    ),
                                };
                                for axis in 0..3 {
                                    pos[axis][k] = p[axis];
                                    nrm[axis][k] = (n[axis] * 0.5 + 0.5) * 65535.;
                                }
                            }
                            let x = i % 8 * 2;
                            let y = i / 8 % 16;
                            let lanes = |a: &[[f64; 4]; 3]| {
                                [V::load_f64(&a[0]), V::load_f64(&a[1]), V::load_f64(&a[2])]
                            };
                            let got = value_lanes::<V>(
                                &plan,
                                x,
                                y,
                                lanes(&pos),
                                lanes(&nrm),
                                &mut shared,
                            );
                            let mut want = [None; 4];
                            for k in 0..V::N {
                                let mut fresh = plan.scratch();
                                want[k] = plan.value(
                                    x + k as u32,
                                    y,
                                    (16, 16),
                                    Some([pos[0][k], pos[1][k], pos[2][k]]),
                                    Some([nrm[0][k], nrm[1][k], nrm[2][k]]),
                                    &mut fresh,
                                );
                            }
                            match got {
                                Some(v) => {
                                    let mut out = [0.; 4];
                                    V::store_f64(&mut out, v);
                                    for k in 0..V::N {
                                        assert_eq!(
                                            Some(out[k].to_bits()),
                                            want[k].map(f64::to_bits),
                                            "{name} {space:?} bleed {bleed} i {i} lane {k}"
                                        );
                                    }
                                    lanes_used += 1;
                                }
                                None => assert!(
                                    want[..V::N].iter().any(Option::is_none),
                                    "{name} {space:?}: 組が None なのに、どの画素も値を持つ"
                                ),
                            }
                        }
                    }
                }
            }
            assert!(lanes_used > 1000, "{lanes_used}");
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }

    /// 位置の空間の回転は、R = Rz · Ry · Rx。z まわりに 90 度で x と y が入れ替わる（x' = −y、y' = x）。360 度は 0 度と同じ。
    #[test]
    fn rotation_by_90_degrees_around_z_swaps_x_and_y() {
        let plan = |rotation: [f64; 3]| {
            let mut s = Settings::new(Kind::Noise);
            s.procedural.rotation = rotation;
            let mut plan = uv_plan(&s, (32, 32));
            // UV の計画は位置の単位を持たない（0）ので、回転だけを見られるように 1 にする
            plan.unit = [1.; 3];
            plan
        };
        let samples = [[0.3, -1.2, 2.5], [4.0, 0.5, -0.75], [-2.0, 3.0, 1.0]];
        let (turned, back, same) = (
            plan([0., 0., 90.]),
            plan([0., 0., 360.]),
            plan([0., 0., 0.]),
        );
        for p in samples {
            let r = turned.rotated(p);
            for (got, want) in r.iter().zip([-p[1], p[0], p[2]]) {
                assert!((got - want).abs() < 1e-12, "{p:?} → {r:?}");
            }
            for (got, want) in back.rotated(p).iter().zip(same.rotated(p)) {
                assert!((got - want).abs() < 1e-12, "{p:?}");
            }
        }
    }
}

mod geometry_camera {
    use pigmentra_core::geometry::camera::*;
    #[allow(unused_imports)]
    use {
        glam::{Mat4, Quat, Vec2, Vec3, Vec4},
        pigmentra_core::geometry::unity::{Bounds, Ray},
    };

    #[test]
    fn rotation_matches_unity_euler_order() {
        // Unity: Quaternion.Euler(0, 90, 0) * forward = right、Euler(90, 0, 0) * forward = down
        let mut c = OrbitCamera {
            yaw: 90.0,
            pitch: 0.0,
            ..OrbitCamera::default()
        };
        assert!((c.rotation() * Vec3::Z - Vec3::X).length() < 1e-6);
        c.yaw = 0.0;
        c.pitch = 90.0;
        assert!((c.rotation() * Vec3::Z - Vec3::NEG_Y).length() < 1e-6);
    }

    #[test]
    fn center_ray_hits_target_and_projects_back() {
        let c = OrbitCamera {
            target: Vec3::new(1.0, 2.0, 3.0),
            ..OrbitCamera::default()
        };
        let v = c.view(400.0, 300.0);
        let r = v.ray(Vec2::new(200.0, 150.0));
        let to_target = (c.target - r.origin()).normalize();
        // 近い面の距離（0.01）に対して座標（約 3）の f32 の丸め（約 2.4e-7）が効くので、向きは 1e-4 まで合えばよい
        // （向きによって 1e-5 前後で出入りするため、どの既定の向きでも通る幅にしておく）
        let error = (to_target - r.direction()).length();
        assert!(error < 1e-4, "{error}");
        let p = v.to_screen(c.target).unwrap();
        assert!((p - Vec2::new(200.0, 150.0)).length() < 1e-3);
        // 画面の右の点は右へ、上の点は上へ
        let right = v
            .to_screen(c.target + c.rotation() * Vec3::X * 0.1)
            .unwrap();
        let up = v
            .to_screen(c.target + c.rotation() * Vec3::Y * 0.1)
            .unwrap();
        assert!(right.x > 200.0 && (right.y - 150.0).abs() < 1e-3);
        assert!(up.y < 150.0 && (up.x - 200.0).abs() < 1e-3);
        // 画面のどの点のレイも、写すと同じ点へ戻る
        for s in [Vec2::new(10.0, 20.0), Vec2::new(390.0, 290.0)] {
            let r = v.ray(s);
            let back = v.to_screen(r.point(2.0)).unwrap();
            // f32 の丸めで向きによって 0.01 画素前後ぶれる。画素の 1/20 に収まれば戻っている
            assert!((back - s).length() < 5e-2, "{s} → {back}");
        }
    }

    #[test]
    fn radius_on_screen_matches_projection() {
        let c = OrbitCamera::default();
        let v = c.view(500.0, 500.0);
        let px = v.world_radius_to_screen(c.target, 0.1);
        let edge = v
            .to_screen(c.target + c.rotation() * Vec3::X * 0.1)
            .unwrap();
        assert!((px - (edge.x - 250.0)).abs() < 0.05, "{px} {edge}");
    }

    #[test]
    fn orbit_about_keeps_an_off_center_point_fixed_even_at_pitch_limit() {
        let mut c = OrbitCamera::default();
        let pivot = c.target + c.rotation() * Vec3::new(0.3, -0.2, -0.5);
        let screen = c.view(640.0, 480.0).to_screen(pivot).unwrap();
        let distance = c.position().distance(pivot);
        for (dx, dy) in [(30.0, 10.0), (-20.0, 400.0), (10.0, -800.0)] {
            c.orbit_about(pivot, dx, dy);
            assert!((c.view(640.0, 480.0).to_screen(pivot).unwrap() - screen).length() < 0.002);
            assert!((c.position().distance(pivot) - distance).abs() < 0.00001);
        }
    }

    #[test]
    fn depth_pan_tracks_the_pointer_in_screen_points() {
        let mut c = OrbitCamera::default();
        let p = c.target + c.rotation() * Vec3::new(0.2, 0.1, -1.0);
        let before = c.view(640.0, 480.0).to_screen(p).unwrap();
        let depth = (p - c.position()).dot(c.rotation() * Vec3::Z);
        c.pan_at_depth(43.0, -21.0, 480.0, depth);
        let after = c.view(640.0, 480.0).to_screen(p).unwrap();
        assert!((after - before - Vec2::new(43.0, -21.0)).length() < 0.002);
    }

    #[test]
    fn zoom_towards_keeps_the_point_fixed_including_distance_limits() {
        let mut c = OrbitCamera::default();
        let p = c.target + c.rotation() * Vec3::new(0.4, -0.2, -0.5);
        let before = c.view(640.0, 480.0).to_screen(p).unwrap();
        for notches in [1.0, -2.0, 100.0, 1.0, -100.0, -1.0] {
            c.zoom_towards(p, notches);
            assert!((c.view(640.0, 480.0).to_screen(p).unwrap() - before).length() < 0.03);
            assert!((c.model_radius * 0.05..=c.model_radius * 100.0).contains(&c.distance));
        }
    }

    #[test]
    fn frame_bounds_fits_both_wide_and_narrow_views_without_changing_orientation() {
        let b = Bounds::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(2.0, 1.0, 3.0));
        for (w, h) in [(800.0, 300.0), (120.0, 600.0)] {
            let mut c = OrbitCamera::default();
            let original = c;
            c.frame_bounds(&b, w, h);
            assert_eq!(
                (c.yaw, c.pitch, c.model_radius),
                (original.yaw, original.pitch, original.model_radius)
            );
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    for z in [-1.0, 1.0] {
                        let p = c
                            .view(w, h)
                            .to_screen(b.center + b.extents * Vec3::new(x, y, z))
                            .unwrap();
                        assert!(p.x > 0.0 && p.x < w && p.y > 0.0 && p.y < h, "{p}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_default_view_looks_at_the_model_from_the_front() {
        // モデルは +Z を向く（Unity の約束）。開いた直後・モデルを替えたとき・全体を表示する位置は同じ向きで、前（+Z 側）にある
        let b = Bounds::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(2.0, 4.0, 1.0));
        let framed = OrbitCamera::framing(&b);
        let default = OrbitCamera::default();
        assert_eq!((framed.yaw, framed.pitch), (DEFAULT_YAW, DEFAULT_PITCH));
        assert_eq!((default.yaw, default.pitch), (framed.yaw, framed.pitch));
        let offset = framed.position() - framed.target;
        assert!(offset.z > 0.0, "カメラはモデルの前（+Z 側）: {offset}");
        // 前から見ていても、背中から見ていたときと同じ 25°の斜め・10°の見下ろし
        let azimuth = offset.x.atan2(offset.z).to_degrees();
        assert!((azimuth - 25.0).abs() < 1e-3, "{azimuth}");
        let elevation = (offset.y / offset.length()).asin().to_degrees();
        assert!((elevation - 10.0).abs() < 1e-3, "{elevation}");
        // 前を向く面（+Z の法線）がこちらを向き、モデルの前の面の中心が後ろの面の中心より近い
        let view = framed.view(400.0, 300.0);
        assert!(view.forward.dot(Vec3::Z) < -0.85, "{}", view.forward);
        let front = b.center + Vec3::Z * b.extents.z;
        let back = b.center - Vec3::Z * b.extents.z;
        assert!(front.distance(framed.position()) < back.distance(framed.position()));
        // 注視点は画面の中央、全体が入る
        assert!((view.to_screen(b.center).unwrap() - Vec2::new(200.0, 150.0)).length() < 1e-2);
        for x in [-1.0, 1.0] {
            for y in [-1.0, 1.0] {
                for z in [-1.0, 1.0] {
                    let p = view
                        .to_screen(b.center + b.extents * Vec3::new(x, y, z))
                        .unwrap();
                    assert!(p.x > 0.0 && p.x < 400.0 && p.y > 0.0 && p.y < 300.0, "{p}");
                }
            }
        }
    }

    #[test]
    fn the_axis_views_look_at_the_target_from_the_side_they_are_named_for() {
        for (view, side) in [
            (AxisView::Front, Vec3::Z),
            (AxisView::Back, Vec3::NEG_Z),
            (AxisView::Right, Vec3::X),
            (AxisView::Left, Vec3::NEG_X),
            (AxisView::Top, Vec3::Y),
            (AxisView::Bottom, Vec3::NEG_Y),
        ] {
            let (yaw, pitch) = view.orientation();
            let c = OrbitCamera {
                yaw,
                pitch,
                ..OrbitCamera::default()
            };
            let offset = (c.position() - c.target).normalize();
            assert!((offset - side).length() < 1e-5, "{view:?}: {offset}");
        }
    }

    #[test]
    fn rays_projection_pan_and_pivoting_still_work_at_pitch_90_and_minus_90() {
        for view in [AxisView::Top, AxisView::Bottom] {
            let (yaw, pitch) = view.orientation();
            let mut c = OrbitCamera {
                target: Vec3::new(1.0, 2.0, 3.0),
                yaw,
                pitch,
                ..OrbitCamera::default()
            };
            let v = c.view(400.0, 300.0);
            assert!(v
                .view_projection()
                .to_cols_array()
                .iter()
                .all(|x| x.is_finite()));
            // 見ている向きは真下（上から）・真上（下から）
            let down = if pitch > 0.0 { Vec3::NEG_Y } else { Vec3::Y };
            assert!(
                (v.forward - down).length() < 1e-6,
                "{view:?}: {}",
                v.forward
            );
            // 画面の中心のレイは注視点へ向かう
            let r = v.ray(Vec2::new(200.0, 150.0));
            assert!(((c.target - r.origin()).normalize() - r.direction()).length() < 1e-3);
            let p = v.to_screen(c.target).unwrap();
            assert!((p - Vec2::new(200.0, 150.0)).length() < 1e-2);
            // 画面のどの点のレイも、写すと同じ点へ戻る
            for s in [
                Vec2::new(10.0, 20.0),
                Vec2::new(390.0, 290.0),
                Vec2::new(200.0, 40.0),
            ] {
                let back = v.to_screen(v.ray(s).point(2.0)).unwrap();
                assert!((back - s).length() < 5e-2, "{view:?}: {s} → {back}");
            }
            // 画面の右・上へ向く物は、画面の右・上に写る
            let right = v
                .to_screen(c.target + c.rotation() * Vec3::X * 0.1)
                .unwrap();
            let up = v
                .to_screen(c.target + c.rotation() * Vec3::Y * 0.1)
                .unwrap();
            assert!(right.x > 200.0 && (right.y - 150.0).abs() < 1e-2);
            assert!(up.y < 150.0 && (up.x - 200.0).abs() < 1e-2);
            // ブラシの大きさの式は、向きによらず同じ距離で同じ値
            let near = OrbitCamera::default().view(400.0, 300.0);
            let at_default = near.world_radius_to_screen(OrbitCamera::default().target, 0.1);
            let at_axis = OrbitCamera {
                yaw,
                pitch,
                ..OrbitCamera::default()
            }
            .view(400.0, 300.0)
            .world_radius_to_screen(Vec3::ZERO, 0.1);
            assert!(
                (at_default - at_axis).abs() < 1e-3,
                "{at_default} {at_axis}"
            );
            // パン: 右へドラッグすると注視点は画面の左へ
            let before = c.target;
            c.pan(10.0, 0.0, 300.0);
            assert!((c.target - before).dot(c.rotation() * Vec3::X) < 0.0);
            // 注視点以外の点のまわりの置き直しは、その点の画面上の位置を保つ
            let mut c = OrbitCamera {
                yaw,
                pitch,
                ..OrbitCamera::default()
            };
            let pivot = c.target + c.rotation() * Vec3::new(0.3, -0.2, -0.5);
            let screen = c.view(640.0, 480.0).to_screen(pivot).unwrap();
            c.set_orientation_about(pivot, yaw + 40.0, pitch - 20.0);
            let moved = c.view(640.0, 480.0).to_screen(pivot).unwrap();
            assert!(
                (moved - screen).length() < 2e-3,
                "{view:?}: {screen} → {moved}"
            );
        }
    }

    #[test]
    fn setting_the_orientation_about_a_pivot_reaches_pitch_90_and_keeps_the_pivot_in_place() {
        let mut c = OrbitCamera::default();
        let pivot = c.target + c.rotation() * Vec3::new(0.3, -0.2, -0.5);
        let screen = c.view(640.0, 480.0).to_screen(pivot).unwrap();
        let distance = c.position().distance(pivot);
        c.set_orientation_about(pivot, 180.0, 90.0);
        assert_eq!((c.yaw, c.pitch), (180.0, 90.0));
        let moved = c.view(640.0, 480.0).to_screen(pivot).unwrap();
        assert!((moved - screen).length() < 2e-3, "{screen} → {moved}");
        assert!((c.position().distance(pivot) - distance).abs() < 1e-5);
        // 90° を越える値は 90° に止める
        c.set_orientation_about(pivot, 10.0, 200.0);
        assert_eq!(c.pitch, 90.0);
        c.set_orientation_about(pivot, 10.0, -200.0);
        assert_eq!(c.pitch, -90.0);
        // 回す（orbit）は、±90° にいるときはそのまま（はねない）。89° の内側からは今までどおり ±89° で止まる
        c.orbit(0.0, -1000.0);
        assert_eq!(c.pitch, -90.0);
        c.pitch = 0.0;
        c.orbit(0.0, -1000.0);
        assert_eq!(c.pitch, -89.0);
    }

    #[test]
    fn orbiting_from_straight_up_or_down_does_not_jump_to_the_89_degree_limit() {
        for pitch in [90.0f32, -90.0] {
            let mut c = OrbitCamera {
                yaw: 180.0,
                pitch,
                ..OrbitCamera::default()
            };
            // 動かさない・さらに向こうへ回すだけでは、pitch は変わらない
            c.orbit(10.0, 0.0);
            assert_eq!(c.pitch, pitch);
            c.orbit(0.0, 30.0 * pitch.signum());
            assert_eq!(c.pitch, pitch);
            assert!((c.yaw - (180.0 + 10.0 * ORBIT_DEGREES_PER_POINT)).abs() < 1e-5);
            // 戻す向きには、なめらかに離れる（1° はねない）
            c.orbit(0.0, -10.0 * pitch.signum());
            assert!(
                (c.pitch - (pitch - 3.5 * pitch.signum())).abs() < 1e-4,
                "{}",
                c.pitch
            );
            // 89° の内側から始めれば、今までどおり ±89° で止まる
            c.orbit(0.0, 1000.0 * pitch.signum());
            assert_eq!(c.pitch, 89.0 * pitch.signum());
        }
        // 90° を越える値は 90° までに止める（範囲を広げすぎない）
        assert_eq!(orbited(0.0, 120.0, 0.0, 100.0).1, 90.0);
    }

    #[test]
    fn orbiting_by_points_matches_the_free_orbit() {
        let mut c = OrbitCamera::default();
        let (yaw, pitch) = orbited(c.yaw, c.pitch, 30.0, -20.0);
        c.orbit(30.0, -20.0);
        assert_eq!((c.yaw, c.pitch), (yaw, pitch));
        assert!((yaw - (DEFAULT_YAW + 30.0 * ORBIT_DEGREES_PER_POINT)).abs() < 1e-5);
    }

    #[test]
    fn flying_moves_the_target_and_the_camera_together_without_changing_the_distance() {
        let mut c = OrbitCamera::default();
        let before = (c.position(), c.target, c.distance);
        c.fly(Vec3::new(0.0, 0.0, 0.5));
        let forward = c.rotation() * Vec3::Z;
        assert!((c.target - before.1 - forward * 0.5).length() < 1e-6);
        assert!((c.position() - before.0 - forward * 0.5).length() < 1e-6);
        assert_eq!(c.distance, before.2);
        // 右・上はカメラの右・上
        let (right, up) = (c.rotation() * Vec3::X, c.rotation() * Vec3::Y);
        let at = c.target;
        c.fly(Vec3::new(0.25, -0.5, 0.0));
        assert!((c.target - at - right * 0.25 + up * 0.5).length() < 1e-6);
        // 向きは変わらない
        assert_eq!((c.yaw, c.pitch), (DEFAULT_YAW, DEFAULT_PITCH));
    }

    #[test]
    fn navigation_limits() {
        let b = Bounds::new(Vec3::ZERO, Vec3::ONE);
        let mut c = OrbitCamera::framing(&b);
        c.orbit(0.0, 1000.0);
        assert_eq!(c.pitch, 89.0);
        for _ in 0..100 {
            c.zoom(10.0);
        }
        assert!((c.distance - c.model_radius * 0.05).abs() < 1e-6);
        let before = c.target;
        c.pan(10.0, 0.0, 500.0);
        assert!(
            (c.target - before).dot(c.rotation() * Vec3::X) < 0.0,
            "右へドラッグすると注視点は左へ"
        );
    }

    /// 正投影を入れる前の透視の式（同じ値・同じビットを返すことを確かめる元）。
    fn old_perspective(v: &CameraView, s: Vec2, p: Vec3) -> (Mat4, Ray, f32) {
        let up = v.rotation * Vec3::Y;
        let view = glam::camera::lh::view::look_to_mat4(v.position, v.forward, up);
        let proj = glam::camera::lh::proj::directx::perspective(
            FIELD_OF_VIEW.to_radians(),
            v.aspect(),
            v.near,
            v.far,
        );
        let vx = s.x / v.width * 2.0 - 1.0;
        let vy = 1.0 - s.y / v.height * 2.0;
        let t = (FIELD_OF_VIEW * 0.5).to_radians().tan();
        let local = Vec3::new(vx * t * v.aspect(), vy * t, 1.0) * v.near;
        let origin = v.position + v.rotation * local;
        let depth = (p - v.position).dot(v.forward);
        let radius = if depth <= v.near {
            0.0
        } else {
            0.1 * v.height / (2.0 * depth * t)
        };
        (proj * view, Ray::new(origin, origin - v.position), radius)
    }

    #[test]
    fn the_perspective_results_are_bit_for_bit_the_same_as_before() {
        for (yaw, pitch, distance) in [
            (DEFAULT_YAW, DEFAULT_PITCH, 3.0),
            (0.0, 90.0, 0.2),
            (-73.0, -41.0, 40.0),
        ] {
            let c = OrbitCamera {
                target: Vec3::new(0.3, -1.2, 2.0),
                yaw,
                pitch,
                distance,
                ..OrbitCamera::default()
            };
            let v = c.view(640.0, 360.0);
            assert_eq!(v.projection, Projection::Perspective);
            for (s, p) in [
                (Vec2::new(10.0, 20.0), c.target),
                (
                    Vec2::new(600.0, 300.0),
                    c.target + Vec3::new(0.4, 0.2, -0.3),
                ),
            ] {
                let (m, ray, radius) = old_perspective(&v, s, p);
                assert_eq!(v.view_projection().to_cols_array(), m.to_cols_array());
                assert_eq!(v.ray(s), ray);
                assert_eq!(v.world_radius_to_screen(p, 0.1).to_bits(), radius.to_bits());
                // 見る人への向き・視線・奥行きの点は、各所が書いていた式と同じ
                assert_eq!(v.to_viewer(p), v.position - p);
                let sight = v.sight(p);
                assert_eq!((sight.origin, sight.to), (v.position, p - v.position));
                assert_eq!(
                    sight.distance.to_bits(),
                    (p - v.position).length().to_bits()
                );
                let r = v.ray(s);
                assert_eq!(
                    v.point_at_depth(s, c.distance),
                    v.position + r.direction() * (c.distance / r.direction().dot(v.forward))
                );
                assert_eq!(v.viewer(), Viewer::Point(v.position));
            }
        }
    }

    fn ortho(yaw: f32, pitch: f32) -> OrbitCamera {
        let mut c = OrbitCamera {
            target: Vec3::new(1.0, 2.0, 3.0),
            yaw,
            pitch,
            ..OrbitCamera::default()
        };
        c.set_orthographic(true);
        c
    }

    #[test]
    fn orthographic_rays_are_parallel_and_project_back_to_the_same_point() {
        for (yaw, pitch) in [
            (DEFAULT_YAW, DEFAULT_PITCH),
            (0.0, 0.0),
            (180.0, 90.0),
            (180.0, -90.0),
        ] {
            let c = ortho(yaw, pitch);
            let v = c.view(400.0, 300.0);
            assert!(v.is_orthographic());
            assert!(v
                .view_projection()
                .to_cols_array()
                .iter()
                .all(|x| x.is_finite()));
            // 画面の真ん中のレイは注視点を通る
            let r = v.ray(Vec2::new(200.0, 150.0));
            let off = (c.target - r.origin())
                - r.direction() * (c.target - r.origin()).dot(r.direction());
            assert!(off.length() < 1e-4, "{off}");
            for s in [
                Vec2::new(10.0, 20.0),
                Vec2::new(390.0, 290.0),
                Vec2::new(200.0, 40.0),
            ] {
                let r = v.ray(s);
                assert!((r.direction() - v.forward).length() < 1e-6);
                // 始めは近い面の上
                assert!((v.depth(r.origin()) - v.near).abs() < 1e-4);
                // 近い面のすぐ奥から（近い面の上ちょうどは、丸めで手前に出ると写さない）
                for t in [0.001, 1.0, 5.0] {
                    let back = v.to_screen(r.point(t)).unwrap();
                    assert!((back - s).length() < 2e-2, "{s} → {back}");
                }
            }
            // 画面の右・上へ向く物は、画面の右・上に写る
            let right = v
                .to_screen(c.target + c.rotation() * Vec3::X * 0.1)
                .unwrap();
            let up = v
                .to_screen(c.target + c.rotation() * Vec3::Y * 0.1)
                .unwrap();
            assert!(right.x > 200.0 && (right.y - 150.0).abs() < 1e-2);
            assert!(up.y < 150.0 && (up.x - 200.0).abs() < 1e-2);
        }
    }

    #[test]
    fn the_orthographic_radius_on_screen_does_not_depend_on_depth() {
        let c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let v = c.view(500.0, 400.0);
        let height = c.height_at_target();
        let forward = c.rotation() * Vec3::Z;
        for depth in [-0.5f32, 0.0, 0.7, 2.0] {
            let p = c.target + forward * depth;
            let px = v.world_radius_to_screen(p, 0.1);
            assert!((px - 0.1 * 400.0 / height).abs() < 1e-4, "{depth}: {px}");
            let edge = v.to_screen(p + c.rotation() * Vec3::X * 0.1).unwrap();
            let center = v.to_screen(p).unwrap();
            assert!(
                (px - (edge.x - center.x)).abs() < 0.05,
                "{px} {edge} {center}"
            );
        }
        // 近い面より手前は 0（透視と同じ決まり）
        assert_eq!(
            v.world_radius_to_screen(v.position + forward * (v.near - 0.1), 0.1),
            0.0
        );
    }

    #[test]
    fn switching_the_projection_keeps_the_size_at_the_target() {
        let mut c = OrbitCamera::default();
        let persp = c.view(640.0, 480.0).world_radius_to_screen(c.target, 0.2);
        c.set_orthographic(true);
        assert_eq!(
            c.projection,
            Projection::Orthographic {
                height: visible_height(c.distance)
            }
        );
        let ortho = c.view(640.0, 480.0).world_radius_to_screen(c.target, 0.2);
        assert!((persp - ortho).abs() < 1e-3, "{persp} {ortho}");
        // 同じ投影へは何もしない
        let before = c;
        c.set_orthographic(true);
        assert_eq!(c, before);
        // 正投影で寄ってから透視へ戻すと、その大きさに見える距離へ
        c.zoom(3.0);
        let zoomed = c.view(640.0, 480.0).world_radius_to_screen(c.target, 0.2);
        c.set_orthographic(false);
        assert!(!c.is_orthographic());
        let back = c.view(640.0, 480.0).world_radius_to_screen(c.target, 0.2);
        assert!((zoomed - back).abs() < 1e-2 * zoomed, "{zoomed} {back}");
        // 戻す距離は寄る・引く範囲に収める
        let mut far = OrbitCamera {
            projection: Projection::Orthographic { height: 1e9 },
            ..OrbitCamera::default()
        };
        far.set_orthographic(false);
        assert_eq!(far.distance, far.model_radius * 100.0);
    }

    #[test]
    fn switching_about_a_pivot_keeps_its_place_and_size_on_screen() {
        for offset in [Vec3::new(0.3, -0.2, -0.6), Vec3::new(-0.4, 0.1, 0.8)] {
            let mut c = OrbitCamera::default();
            let pivot = c.target + c.rotation() * offset;
            let probe = pivot + c.rotation() * Vec3::X * 0.05;
            let at = |c: &OrbitCamera| {
                let v = c.view(640.0, 480.0);
                (v.to_screen(pivot).unwrap(), v.to_screen(probe).unwrap())
            };
            let before = at(&c);
            c.set_orthographic_about(true, pivot);
            let ortho = at(&c);
            assert!((ortho.0 - before.0).length() < 1e-2, "{before:?} {ortho:?}");
            assert!((ortho.1 - before.1).length() < 1e-2, "{before:?} {ortho:?}");
            // 正投影で寄ってから戻しても、その点の所と大きさは正投影のまま
            c.zoom_towards(pivot, 1.5);
            let zoomed = at(&c);
            let target = c.target;
            c.set_orthographic_about(false, pivot);
            let back = at(&c);
            assert!((back.0 - zoomed.0).length() < 2e-2, "{zoomed:?} {back:?}");
            assert!((back.1 - zoomed.1).length() < 2e-2, "{zoomed:?} {back:?}");
            assert_eq!(c.target, target, "注視点は動かさない");
        }
        // カメラの後ろの点は、注視点で（set_orthographic と同じ）
        let mut a = OrbitCamera::default();
        let mut b = a;
        a.set_orthographic_about(true, a.position() - a.rotation() * Vec3::Z);
        b.set_orthographic(true);
        assert_eq!(a, b);
    }

    #[test]
    fn orthographic_zoom_and_pan_change_the_height_and_not_the_camera_depth() {
        let mut c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let (position, distance) = (c.position(), c.distance);
        let h = c.height_at_target();
        c.zoom(1.0);
        assert!((c.height_at_target() - h * (-0.18f32).exp()).abs() < 1e-5);
        assert_eq!(
            (c.position(), c.distance),
            (position, distance),
            "カメラは動かない"
        );
        for _ in 0..200 {
            c.zoom(10.0);
        }
        assert!((c.height_at_target() - visible_height(c.model_radius * 0.05)).abs() < 1e-5);
        for _ in 0..200 {
            c.zoom(-10.0);
        }
        assert!((c.height_at_target() - visible_height(c.model_radius * 100.0)).abs() < 1e-2);
        // パン: 指についてくる（奥行きによらない）
        let mut c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let forward = c.rotation() * Vec3::Z;
        let p = c.target + c.rotation() * Vec3::new(0.2, 0.1, 0.0) + forward * 1.5;
        let before = c.view(640.0, 480.0).to_screen(p).unwrap();
        c.pan(43.0, -21.0, 480.0);
        let after = c.view(640.0, 480.0).to_screen(p).unwrap();
        assert!((after - before - Vec2::new(43.0, -21.0)).length() < 0.002);
        let mut d = c;
        d.pan_at_depth(10.0, 5.0, 480.0, 123.0);
        c.pan(10.0, 5.0, 480.0);
        assert_eq!(c, d, "正投影は奥行きによらない");
        // ポインタへの拡縮: 点の画面の位置を保ち、注視点の奥行きは変えない
        let mut c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let p = c.target + c.rotation() * Vec3::new(0.4, -0.2, -0.5);
        let before = c.view(640.0, 480.0).to_screen(p).unwrap();
        let depth = c.target.dot(forward);
        for notches in [1.0, -2.0, 100.0, 1.0, -100.0, -1.0] {
            c.zoom_towards(p, notches);
            assert!((c.view(640.0, 480.0).to_screen(p).unwrap() - before).length() < 0.03);
            assert!((c.target.dot(forward) - depth).abs() < 1e-4);
        }
    }

    #[test]
    fn orthographic_zoom_outside_the_range_only_limits_the_way_it_moves() {
        // 透視でいちばん寄った所から、注視点より手前の点のまわりで正投影へ: 高さは拡縮の下限より小さい
        let mut c = OrbitCamera {
            distance: 0.05,
            model_radius: 1.0,
            ..OrbitCamera::default()
        };
        let pivot = c.target - c.rotation() * Vec3::Z * 0.03;
        c.set_orthographic_about(true, pivot);
        let h = c.height_at_target();
        assert!(h < visible_height(0.05), "{h}");
        // 1 目盛り寄っても引いた絵にならない（今の高さのまま）、引けば普通に引く
        c.zoom(1.0);
        assert_eq!(c.height_at_target(), h);
        c.zoom(-1.0);
        assert!((c.height_at_target() - h * 0.18f32.exp()).abs() < 1e-6);
        // 上限の側も同じ
        let mut c = OrbitCamera {
            projection: Projection::Orthographic {
                height: visible_height(150.0),
            },
            ..OrbitCamera::default()
        };
        c.zoom(-1.0);
        assert_eq!(c.height_at_target(), visible_height(150.0));
        c.zoom(1.0);
        assert!((c.height_at_target() - visible_height(150.0) * (-0.18f32).exp()).abs() < 1e-2);
        // 前後の移動（右を押している間の W/S）も同じ制限
        c.fly(Vec3::new(0.0, 0.0, -1000.0));
        assert!(c.height_at_target() <= visible_height(150.0) + 1e-2);
    }

    #[test]
    fn flying_forward_in_orthographic_zooms_instead_of_moving_the_camera() {
        let mut c = OrbitCamera {
            target: Vec3::new(1.0, 2.0, 3.0),
            ..OrbitCamera::default()
        };
        c.set_orthographic(true);
        let (position, h) = (c.position(), c.height_at_target());
        c.fly(Vec3::new(0.0, 0.0, 0.3));
        assert_eq!(c.position(), position, "前後ではカメラは動かない");
        assert!((c.height_at_target() - h * (-0.3 / c.distance).exp()).abs() < 1e-5);
        c.fly(Vec3::new(0.0, 0.0, -0.3));
        assert!((c.height_at_target() - h).abs() < 1e-5);
        // 左右・上下は今までどおり一緒に動く
        let (right, up) = (c.rotation() * Vec3::X, c.rotation() * Vec3::Y);
        c.fly(Vec3::new(0.25, -0.5, 0.0));
        assert!((c.position() - position - right * 0.25 + up * 0.5).length() < 1e-5);
    }

    #[test]
    fn orthographic_does_not_place_points_in_front_of_the_near_plane() {
        let c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let v = c.view(400.0, 300.0);
        let f = v.forward;
        assert!(v.to_screen(v.position + f * (v.near + 0.01)).is_some());
        assert!(v.to_screen(v.position + f * (v.near - 0.01)).is_none());
        assert!(v.to_screen(v.position - f * 5.0).is_none());
    }

    #[test]
    fn the_orthographic_volume_keeps_the_model_even_with_the_camera_inside_it() {
        // 透視で寄ったまま（カメラが半径の内側）切り替える
        let mut c = OrbitCamera {
            distance: 0.05,
            model_radius: 1.0,
            ..OrbitCamera::default()
        };
        c.set_orthographic(true);
        let v = c.view(400.0, 400.0);
        let forward = c.rotation() * Vec3::Z;
        assert!(v.near < 0.0, "近い面はカメラの後ろ: {}", v.near);
        for offset in [-1.9f32, -1.0, 0.0, 1.0, 1.9] {
            let p = c.target + forward * offset;
            let clip = v.view_projection() * p.extend(1.0);
            let z = clip.z / clip.w;
            assert!((0.0..=1.0).contains(&z), "{offset}: {z}");
        }
        // 離れていれば透視と同じ近い面
        let far = ortho(DEFAULT_YAW, DEFAULT_PITCH).view(400.0, 400.0);
        let persp = OrbitCamera {
            target: Vec3::new(1.0, 2.0, 3.0),
            ..OrbitCamera::default()
        }
        .view(400.0, 400.0);
        assert_eq!((far.near, far.far), (persp.near, persp.far));
    }

    #[test]
    fn orthographic_sight_and_viewer_are_parallel_to_the_view() {
        let c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
        let v = c.view(400.0, 300.0);
        let p = c.target + Vec3::new(0.3, -0.2, 0.1);
        assert_eq!(v.to_viewer(p), -v.forward);
        let sight = v.sight(p);
        assert!((sight.origin + sight.to - p).length() < 1e-5);
        assert!((sight.to.normalize() - v.forward).length() < 1e-5);
        assert!((sight.distance - (v.depth(p) - v.near)).abs() < 1e-5);
        assert!((sight.ray().direction() - v.forward).length() < 1e-6);
        // 見る人（ダブ）の視線も同じ
        let Viewer::Parallel { forward, near } = v.viewer() else {
            panic!("平行")
        };
        assert_eq!(forward, v.forward);
        let s = v.viewer().sight(p);
        assert!((s.distance - sight.distance).abs() < 1e-4);
        assert!((near - (v.position.dot(v.forward) + v.near)).abs() < 1e-6);
        // 画面の点の、注視点と同じ奥行きの点
        let at = v.point_at_depth(Vec2::new(120.0, 80.0), c.distance);
        assert!((v.depth(at) - c.distance).abs() < 1e-4);
        assert!((v.to_screen(at).unwrap() - Vec2::new(120.0, 80.0)).length() < 1e-2);
    }

    #[test]
    fn framing_the_bounds_in_orthographic_keeps_the_projection_and_fits() {
        let b = Bounds::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(2.0, 1.0, 3.0));
        for (w, h) in [(800.0, 300.0), (120.0, 600.0)] {
            let mut c = ortho(DEFAULT_YAW, DEFAULT_PITCH);
            c.frame_bounds(&b, w, h);
            assert!(c.is_orthographic());
            assert_eq!(c.height_at_target(), visible_height(c.distance));
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    for z in [-1.0, 1.0] {
                        let p = c
                            .view(w, h)
                            .to_screen(b.center + b.extents * Vec3::new(x, y, z))
                            .unwrap();
                        assert!(p.x > 0.0 && p.x < w && p.y > 0.0 && p.y < h, "{p}");
                    }
                }
            }
        }
        // 開いた直後・全体を表示は透視
        assert_eq!(OrbitCamera::framing(&b).projection, Projection::Perspective);
    }

    #[test]
    fn only_orientations_on_an_axis_are_aligned() {
        for view in AxisView::ALL {
            let (yaw, pitch) = view.orientation();
            assert_eq!(aligned_axis_view(yaw, pitch), Some(view));
            assert_eq!(aligned_axis_view(yaw + 720.0, pitch), Some(view));
            // 少しでも回せば外れる
            assert_eq!(aligned_axis_view(yaw + 1.0, pitch.clamp(-89.0, 89.0)), None);
            // 側はカメラのいる側
            let c = OrbitCamera {
                yaw,
                pitch,
                ..OrbitCamera::default()
            };
            assert!(((c.position() - c.target).normalize() - view.side()).length() < 1e-5);
        }
        assert_eq!(aligned_axis_view(DEFAULT_YAW, DEFAULT_PITCH), None);
    }

    #[test]
    fn a_flick_from_a_side_view_goes_90_degrees_the_way_the_free_orbit_would_turn() {
        use pigmentra_core::geometry::camera::Flick::{Down, Left, Right, Up};
        // 横へ: yaw を 90° 動かした隣（右は yaw が増える向き）
        assert_eq!(flicked_orientation(180.0, 0.0, Right), (270.0, 0.0));
        assert_eq!(flicked_orientation(180.0, 0.0, Left), (90.0, 0.0));
        assert_eq!(flicked_orientation(-90.0, 0.0, Right), (0.0, 0.0));
        assert_eq!(flicked_orientation(0.0, 0.0, Left), (-90.0, 0.0));
        // 自由な回転で 90° 分動かした向きと同じ（右・左は dx、下・上は dy の向き）
        let degrees = 90.0 / ORBIT_DEGREES_PER_POINT;
        for view in [
            AxisView::Front,
            AxisView::Back,
            AxisView::Right,
            AxisView::Left,
        ] {
            let (yaw, pitch) = view.orientation();
            let (free_yaw, _) = orbited(yaw, pitch, degrees, 0.0);
            assert!((flicked_orientation(yaw, pitch, Right).0 - free_yaw).abs() < 1e-3);
            let (free_yaw, _) = orbited(yaw, pitch, -degrees, 0.0);
            assert!((flicked_orientation(yaw, pitch, Left).0 - free_yaw).abs() < 1e-3);
            // 下は pitch が増える向き（上の視点）、上は下の視点。画面の向きは今の yaw のまま
            assert_eq!(flicked_orientation(yaw, pitch, Down), (yaw, 90.0));
            assert_eq!(flicked_orientation(yaw, pitch, Up), (yaw, -90.0));
        }
        // 隣の視点（カメラのいる側）
        let side = |(yaw, pitch): (f32, f32)| aligned_axis_view(yaw, pitch);
        assert_eq!(
            side(flicked_orientation(180.0, 0.0, Right)),
            Some(AxisView::Right)
        );
        assert_eq!(
            side(flicked_orientation(180.0, 0.0, Left)),
            Some(AxisView::Left)
        );
        assert_eq!(
            side(flicked_orientation(180.0, 0.0, Down)),
            Some(AxisView::Top)
        );
        assert_eq!(
            side(flicked_orientation(180.0, 0.0, Up)),
            Some(AxisView::Bottom)
        );
    }

    #[test]
    fn a_flick_from_the_top_or_bottom_turns_to_a_side_view_with_the_screen_kept_upright() {
        use pigmentra_core::geometry::camera::Flick::{Down, Left, Right, Up};
        let side = |(yaw, pitch): (f32, f32)| aligned_axis_view(yaw, pitch);
        // 正面から下へ回した上の視点（画面の向きは正面のまま）: 上へなら正面へ戻り、さらに下へなら背面へ回り込む
        let top = flicked_orientation(180.0, 0.0, Down);
        assert_eq!(top, (180.0, 90.0));
        assert_eq!(flicked_orientation(top.0, top.1, Up), (180.0, 0.0));
        assert_eq!(
            side(flicked_orientation(top.0, top.1, Down)),
            Some(AxisView::Back)
        );
        assert_eq!(flicked_orientation(top.0, top.1, Down).1, 0.0);
        // 横は、画面の向きの右・左にある横の視点
        assert_eq!(flicked_orientation(top.0, top.1, Right), (270.0, 0.0));
        assert_eq!(flicked_orientation(top.0, top.1, Left), (90.0, 0.0));
        // 下の視点は上下が逆
        let bottom = flicked_orientation(180.0, 0.0, Up);
        assert_eq!(bottom, (180.0, -90.0));
        assert_eq!(flicked_orientation(bottom.0, bottom.1, Down), (180.0, 0.0));
        assert_eq!(
            side(flicked_orientation(bottom.0, bottom.1, Up)),
            Some(AxisView::Back)
        );
        assert_eq!(flicked_orientation(bottom.0, bottom.1, Right), (270.0, 0.0));
        // 右の視点から上へ回した上の視点で、さらに下へ: 反対の左の視点
        let top = flicked_orientation(-90.0, 0.0, Down);
        assert_eq!(top, (-90.0, 90.0));
        assert_eq!(
            side(flicked_orientation(top.0, top.1, Down)),
            Some(AxisView::Left)
        );
    }

    #[test]
    fn a_flick_starts_from_the_nearest_axis_view_however_far_the_view_is_from_every_axis() {
        use pigmentra_core::geometry::camera::Flick::{Down, Right};
        // 既定の斜めの向き（正面に近い）から右へ: 右の視点
        assert_eq!(
            flicked_orientation(DEFAULT_YAW, DEFAULT_PITCH, Right),
            (270.0, 0.0)
        );
        // 正面から 40° 外れても正面とみなす。右の視点に近ければ右の視点から
        assert_eq!(flicked_orientation(220.0, 0.0, Right), (270.0, 0.0));
        assert_eq!(flicked_orientation(240.0, 0.0, Right), (360.0, 0.0));
        // 上に傾いて上の視点に近ければ、上の視点（画面の向きは 90° の倍数へ）から
        assert_eq!(flicked_orientation(200.0, 70.0, Right), (270.0, 0.0));
        assert_eq!(flicked_orientation(230.0, 70.0, Down), (450.0, 0.0));
        // 回した数を保つ
        assert_eq!(flicked_orientation(540.0 + 10.0, 5.0, Right), (630.0, 0.0));
        assert_eq!(
            flicked_orientation(-180.0 + 10.0, 0.0, Down),
            (-180.0, 90.0)
        );
    }

    #[test]
    fn a_flick_always_lands_on_an_axis_view_a_quarter_turn_away() {
        for yaw in (-360..=720).step_by(15) {
            for pitch in (-90..=90).step_by(15) {
                let (yaw, pitch) = (yaw as f32, pitch as f32);
                let from = closest_axis_view(yaw, pitch);
                for flick in [Flick::Right, Flick::Left, Flick::Down, Flick::Up] {
                    let (y, p) = flicked_orientation(yaw, pitch, flick);
                    let to = aligned_axis_view(y, p).expect("軸の視点にそろう");
                    assert!(
                        from.forward().dot(to.forward()).abs() < 1e-5,
                        "{yaw} {pitch} {flick:?}: {from:?} -> {to:?}"
                    );
                }
            }
        }
    }
}

mod geometry_materials {
    use pigmentra_core::geometry::materials::*;

    #[test]
    fn a_set_is_sorted_without_repeats_and_none_admits_every_material() {
        let set = MaterialSet::new([3, 1, 3, 2]);
        assert_eq!(set.as_slice(), [1, 2, 3]);
        assert!(set.contains(2) && !set.contains(0));
        assert!(MaterialSet::one(5).contains(5) && !MaterialSet::one(5).contains(4));
        assert!(
            !MaterialSet::default().contains(0),
            "空の組はどの面にも当たらない"
        );
        assert!(admits(None, -7));
        assert!(admits(Some(&set), 1) && !admits(Some(&set), 4));
    }
}

mod geometry {
    //! 面の計算の試験（C# との照合は tests/reference/surface_golden.rs）。

    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use glam::{Vec2, Vec3};

    use pigmentra_core::geometry::*;

    use pigmentra_core::Document;
    use pigmentra_core::Rgba8;

    use pigmentra_core::BrushSettings;

    #[allow(unused_imports)]
    use glam::{};

    fn cube() -> SurfaceGeometry {
        SurfaceGeometry::new(
            model_triangles(&[demo_cube()]).unwrap(),
            1,
            DEFAULT_WELD_TOLERANCE,
        )
        .unwrap()
    }

    /// 立方体の手前（−Z）と右（+X）の面が見える位置のカメラ。
    fn corner_camera() -> Vec3 {
        Vec3::new(1.6, 0.4, -2.0)
    }

    fn hit_towards(g: &SurfaceGeometry, from: Vec3, to: Vec3) -> SurfaceHit {
        g.raycast(Ray::new(from, to - from), true, f32::INFINITY)
            .expect("当たる")
    }

    fn island_of(x: i32, width: i32) -> i32 {
        // 立方体の UV は 3 × 2 のアイランド（横 1/3 ずつ）
        (x * 3) / width
    }

    #[test]
    fn cube_is_closed_and_every_triangle_has_three_neighbours() {
        let g = cube();
        assert_eq!(g.triangle_count(), 12);
        assert_eq!(g.non_manifold_edge_count(), 0);
        for i in 0..12 {
            assert_eq!(g.neighbors(i).len(), 3, "三角形 {i}");
            for &n in g.neighbors(i) {
                assert!(
                    g.neighbors(n as usize).contains(&(i as u32)),
                    "隣り合わせは対称"
                );
            }
        }
        assert_eq!(g.bounds().size(), Vec3::ONE);
    }

    #[test]
    fn sphere_seams_weld_exactly() {
        let m = cube_sphere(8, 0.5);
        let g = SurfaceGeometry::new(model_triangles(&[m]).unwrap(), 1, DEFAULT_WELD_TOLERANCE)
            .unwrap();
        assert_eq!(g.triangle_count(), 12 * 64);
        assert_eq!(g.non_manifold_edge_count(), 0);
        assert!(
            (0..g.triangle_count()).all(|i| g.neighbors(i).len() == 3),
            "継ぎ目も全部つながる"
        );
    }

    #[test]
    fn ray_hits_the_front_face_with_uv_and_culls_from_inside() {
        let g = cube();
        let h = hit_towards(&g, Vec3::new(0.1, 0.2, -3.0), Vec3::new(0.1, 0.2, 0.0));
        assert!((h.distance - 2.5).abs() < 1e-5);
        assert!((h.position.z + 0.5).abs() < 1e-6);
        assert_eq!(h.normal, Vec3::new(0.0, 0.0, -1.0));
        assert!(h.triangle < 2, "手前の面は 0・1 番");
        // UV は面 0 のアイランド（u 0.02〜0.31、v 0.03〜0.47）の中の、位置に比例した所
        let expect_u = 0.02 + (1.0 / 3.0 - 0.04) * 0.6;
        let expect_v = 0.03 + 0.44 * 0.7;
        assert!(
            (h.uv - Vec2::new(expect_u, expect_v)).length() < 1e-5,
            "{}",
            h.uv
        );
        // 中から外へは裏なので、裏を見ないなら当たらない（裏も見るなら当たる）
        let inside = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0));
        assert!(g.raycast(inside, true, f32::INFINITY).is_none());
        assert!(g.raycast(inside, false, f32::INFINITY).is_some());
        // 届く距離より遠い面は当たらない
        assert!(g
            .raycast(Ray::new(Vec3::new(0.0, 0.0, -3.0), Vec3::Z), true, 2.0)
            .is_none());
    }

    #[test]
    fn dab_crosses_the_seam_and_leaves_hidden_faces() {
        let g = cube();
        let camera = corner_camera();
        // 手前の面の右の縁の近く
        let hit = hit_towards(&g, camera, Vec3::new(0.45, 0.1, -0.5));
        let dab = g.build_surface_dabs(
            &hit,
            0.2,
            256,
            256,
            camera,
            0.8,
            &SurfaceBrushBudget::default(),
            None,
            false,
        );
        assert_eq!(dab.refusal, None);
        let islands: std::collections::BTreeSet<(i32, i32)> = dab
            .pixels
            .iter()
            .map(|p| (island_of(p.x, 256), p.y * 2 / 256))
            .collect();
        assert_eq!(
            islands,
            [(0, 0), (0, 1)].into_iter().collect(),
            "面 0（アイランド 0,0）と面 3（アイランド 0,1）"
        );
        // 並びは下の行から、画素は重ならない
        for w in dab.pixels.windows(2) {
            assert!((w[0].y, w[0].x) < (w[1].y, w[1].x));
        }
        assert!(dab
            .pixels
            .iter()
            .all(|p| p.coverage > 0.0 && p.coverage <= 1.0));
        assert!(dab.pixels.iter().any(|p| p.coverage == 1.0));
    }

    #[test]
    fn hidden_texels_are_not_painted_but_ignore_visibility_reaches_them() {
        let g = cube();
        // 手前の面の左の縁: 左の面（−X）は角のカメラから見えない
        let camera = corner_camera();
        let hit = hit_towards(&g, camera, Vec3::new(-0.45, 0.0, -0.5));
        let budget = SurfaceBrushBudget::default();
        let seen = g.build_surface_dabs(&hit, 0.2, 256, 256, camera, 0.8, &budget, None, false);
        let left_island = |p: &SurfacePixel| island_of(p.x, 256) == 2 && p.y < 128; // 面 2 はアイランド (2, 0)
        assert!(!seen.pixels.is_empty());
        assert!(
            !seen.pixels.iter().any(left_island),
            "見えない左の面は塗らない"
        );
        // カメラを立方体の裏に置くと、見える側の経路は手前の面を塗らない。カメラによらない足跡（当たりの法線と同じ側を向く面）は塗る
        let behind = Vec3::new(0.0, 0.0, 3.0);
        let none = g.build_surface_dabs(&hit, 0.2, 256, 256, behind, 0.8, &budget, None, false);
        assert!(none.pixels.is_empty() && none.refusal.is_none());
        let any = g.build_surface_dabs(&hit, 0.2, 256, 256, behind, 0.8, &budget, None, true);
        assert!(
            !any.pixels.is_empty()
                && any
                    .pixels
                    .iter()
                    .all(|p| island_of(p.x, 256) == 0 && p.y < 128)
        );
        assert!(any.pixels.iter().all(|p| p.triangle.is_none()));
        // 直角の隣の面（左の面）へは、カメラによらない足跡でも進まない（法線の内積が 0。C# と同じ）
        assert!(!any.pixels.iter().any(left_island));
    }

    #[test]
    fn budgets_refuse_the_whole_dab() {
        let g = cube();
        let camera = corner_camera();
        let hit = hit_towards(&g, camera, Vec3::new(0.45, 0.1, -0.5));
        let base = SurfaceBrushBudget::default();
        let cases = [
            (
                SurfaceBrushBudget {
                    max_triangles: 1,
                    ..base
                },
                DabRefusal::TriangleBudget,
            ),
            (
                SurfaceBrushBudget {
                    max_candidate_pixels: 10,
                    ..base
                },
                DabRefusal::PixelBudget,
            ),
            (
                SurfaceBrushBudget {
                    max_visibility_rays: 10,
                    ..base
                },
                DabRefusal::VisibilityBudget,
            ),
            (
                SurfaceBrushBudget {
                    max_ray_node_visits: 1,
                    ..base
                },
                DabRefusal::BvhBudget,
            ),
            (
                SurfaceBrushBudget {
                    max_ray_triangle_tests: 1,
                    ..base
                },
                DabRefusal::BvhBudget,
            ),
        ];
        for (budget, why) in cases {
            let dab = g.build_surface_dabs(&hit, 0.2, 256, 256, camera, 0.8, &budget, None, false);
            assert_eq!(dab.refusal, Some(why));
            assert!(dab.pixels.is_empty() && dab.was_clipped());
        }
        // 世代の違う当たり・範囲外の値は予算ではない（ストロークは取り消さない）
        let mut old = hit;
        old.revision = 2;
        let dab = g.build_surface_dabs(&old, 0.2, 256, 256, camera, 0.8, &base, None, false);
        assert_eq!(dab.refusal, Some(DabRefusal::SnapshotChanged));
        assert!(!dab.was_clipped());
        let dab = g.build_surface_dabs(&hit, -1.0, 256, 256, camera, 0.8, &base, None, false);
        assert_eq!(dab.refusal, Some(DabRefusal::InvalidArguments));
    }

    #[test]
    fn parallel_rays_and_the_cache_give_the_same_pixels() {
        let m = cube_sphere(16, 0.5);
        let g = SurfaceGeometry::new(model_triangles(&[m]).unwrap(), 3, DEFAULT_WELD_TOLERANCE)
            .unwrap();
        let camera = Vec3::new(0.3, 0.6, -2.0);
        let hit = hit_towards(&g, camera, Vec3::ZERO);
        let budget = SurfaceBrushBudget::default();
        let run = || g.build_surface_dabs(&hit, 0.3, 1024, 1024, camera, 0.5, &budget, None, false);
        let parallel = run();
        assert!(
            parallel.visibility_rays > 4096,
            "組を何回かまたぐ: {}",
            parallel.visibility_rays
        );
        let single = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap()
            .install(run);
        assert_eq!(parallel, single);
        let mut cache = SurfaceVisibilityCache::new();
        let first = g.build_surface_dabs(
            &hit,
            0.3,
            1024,
            1024,
            camera,
            0.5,
            &budget,
            Some(&mut cache),
            false,
        );
        assert_eq!(first.pixels, parallel.pixels);
        let second = g.build_surface_dabs(
            &hit,
            0.3,
            1024,
            1024,
            camera,
            0.5,
            &budget,
            Some(&mut cache),
            false,
        );
        assert_eq!(second.pixels, parallel.pixels);
        assert!(
            cache.hits > 0 && second.ray_triangle_tests == 0,
            "覚えたレイは撃たない"
        );
    }

    #[test]
    fn closest_point_respects_facing_and_material() {
        let g = cube();
        let h = g
            .find_closest_point(Vec3::new(0.1, 0.0, -0.9), 1.0, Vec3::ZERO, 10_000, None)
            .unwrap()
            .unwrap();
        assert!((h.distance - 0.4).abs() < 1e-6 && (h.position.z + 0.5).abs() < 1e-6);
        // 向きが反対の面だけを許すと、手前の面は選ばない
        let back = g
            .find_closest_point(
                Vec3::new(0.1, 0.0, -0.9),
                10.0,
                Vec3::new(0.0, 0.0, 1.0),
                10_000,
                None,
            )
            .unwrap()
            .unwrap();
        assert!(back.normal.z > 0.5);
        assert!(g
            .find_closest_point(
                Vec3::ZERO,
                10.0,
                Vec3::ZERO,
                10_000,
                Some(&pigmentra_core::geometry::MaterialSet::one(5))
            )
            .unwrap()
            .is_none());
        assert_eq!(
            g.find_closest_point(Vec3::ZERO, 10.0, Vec3::ZERO, 0, None),
            Err(NodeBudgetExceeded)
        );
    }

    #[test]
    fn regions_follow_islands_parts_and_materials() {
        let g = cube();
        assert_eq!(region(&g, 4, SurfaceRegionKind::Triangle), vec![4]);
        assert_eq!(region(&g, 4, SurfaceRegionKind::UvIsland), vec![4, 5]);
        assert_eq!(
            region(&g, 4, SurfaceRegionKind::MeshPart),
            (0..12).collect::<Vec<_>>()
        );
        assert_eq!(
            region(&g, 4, SurfaceRegionKind::Material),
            (0..12).collect::<Vec<_>>()
        );
    }

    #[test]
    fn rejects_non_finite_and_cancels() {
        let mut t = model_triangles(&[demo_cube()]).unwrap();
        t[3].uv_b.x = f32::NAN;
        assert_eq!(
            SurfaceGeometry::new(t, 1, 1e-6).err(),
            Some(GeometryError::NonFinite)
        );
        let t = model_triangles(&[demo_cube()]).unwrap();
        assert_eq!(
            SurfaceGeometry::new(t.clone(), 1, 0.0).err(),
            Some(GeometryError::InvalidTolerance)
        );
        let cancel = AtomicBool::new(true);
        assert_eq!(
            SurfaceGeometry::build_cancelable(t, 1, 1e-6, &cancel).err(),
            Some(GeometryError::Canceled)
        );
        let empty = SurfaceGeometry::new(Vec::new(), 1, 1e-6).unwrap();
        assert!(empty
            .raycast(Ray::new(Vec3::ZERO, Vec3::Z), false, f32::INFINITY)
            .is_none());
    }

    #[test]
    fn surface_stroke_paints_across_the_seam_and_undoes_in_one_step() {
        let mut doc = Document::new(256, 256).unwrap();
        let layer = doc.add_layer("1").unwrap();
        doc.clear_history().unwrap();
        let g = Arc::new(cube());
        let mut cam = OrbitCamera::framing(&g.bounds());
        cam.yaw = -40.0; // 右（+X）と手前（−Z）の面が見える
        cam.pitch = 15.0;
        let view = cam.view(400.0, 400.0);
        let brush = BrushSettings {
            radius: 12.0,
            color: Rgba8::new(220, 40, 30, 255),
            ..BrushSettings::default()
        };
        let mut stroke = doc.begin_stroke(layer, &brush).unwrap();
        // 手前の面から右の面へ、横に
        let from = view.to_screen(Vec3::new(0.2, 0.0, -0.5)).unwrap();
        let to = view.to_screen(Vec3::new(0.5, 0.0, -0.2)).unwrap();
        let mut s = SurfaceStroke::begin(
            &mut doc,
            &mut stroke,
            g.clone(),
            view,
            &brush,
            Some(&pigmentra_core::geometry::MaterialSet::one(0)),
            from,
            1.0,
        )
        .unwrap();
        for i in 1..=8 {
            let p = from + (to - from) * (i as f32 / 8.0);
            s.add(&mut doc, &mut stroke, p, 1.0).unwrap();
        }
        s.finish(&mut doc, &mut stroke).unwrap();
        assert!(s.stats.dabs > 5 && s.stats.pixels > 100, "{:?}", s.stats);
        assert!(
            s.projection_stats().bucket_reuses > 0,
            "重なるダブは覚えた区画の投影の画素を使う"
        );
        assert!(doc.end_stroke(stroke).unwrap().changed);
        let painted = |doc: &Document| {
            let mut islands = std::collections::BTreeSet::new();
            for y in 0..256 {
                for x in 0..256 {
                    if doc
                        .composite_pixel(pigmentra_core::Channel::Color, x, y)
                        .unwrap()
                        .a
                        > 0
                    {
                        islands.insert((island_of(x as i32, 256), y as i32 * 2 / 256));
                    }
                }
            }
            islands
        };
        assert_eq!(painted(&doc), [(0, 0), (0, 1)].into_iter().collect());
        doc.undo().unwrap();
        assert!(painted(&doc).is_empty(), "1 回の Undo で両方の面が戻る");
    }

    #[test]
    fn surface_stroke_skips_other_texture_sets_and_cancels_when_a_dab_does_not_fit_in_memory() {
        let mut doc = Document::new(128, 128).unwrap();
        let layer = doc.add_layer("1").unwrap();
        let g = Arc::new(cube());
        let view = OrbitCamera::framing(&g.bounds()).view(300.0, 300.0);
        let brush = BrushSettings {
            radius: 8.0,
            ..BrushSettings::default()
        };
        let center = Vec2::new(150.0, 150.0);
        let mut stroke = doc.begin_stroke(layer, &brush).unwrap();
        let s = SurfaceStroke::begin(
            &mut doc,
            &mut stroke,
            g.clone(),
            view,
            &brush,
            Some(&pigmentra_core::geometry::MaterialSet::one(7)),
            center,
            1.0,
        )
        .unwrap();
        assert_eq!(
            (s.stats.dabs, s.stats.missed),
            (0, 1),
            "ほかのテクスチャセットの面は塗らない"
        );
        doc.cancel_stroke(stroke);
        // 投影の画素がメモリに入らないダブがあれば、2D と同じくストロークごと取り消す（塗り残しを作らない）
        let before = doc.composite(doc.bounds()).unwrap();
        let undo = doc.undo_count();
        let mut stroke = doc.begin_stroke(layer, &brush).unwrap();
        let mut s = SurfaceStroke::begin(
            &mut doc,
            &mut stroke,
            g.clone(),
            view,
            &brush,
            None,
            center,
            1.0,
        )
        .unwrap();
        assert_eq!(s.stats.dabs, 1);
        s.set_projection_memory(Some(
            s.projection_bytes() - s.projection_stats().cached_bytes,
        ));
        let mut refused = None;
        for i in 1..20 {
            if let Err(e) = s.add(
                &mut doc,
                &mut stroke,
                center + Vec2::new(i as f32 * 3.0, 0.0),
                1.0,
            ) {
                refused = Some(e);
                break;
            }
        }
        let refused = match refused {
            Some(e) => e,
            None => s.finish(&mut doc, &mut stroke).unwrap_err(),
        };
        assert_eq!(refused, SurfaceStrokeError::Dab(DabRefusal::MemoryBudget));
        doc.cancel_stroke(stroke);
        assert!(!doc.has_active_stroke());
        assert_eq!(
            doc.composite(doc.bounds()).unwrap(),
            before,
            "最初のダブも戻る"
        );
        assert_eq!(doc.undo_count(), undo, "履歴にも残らない");
    }

    /// ステンシルを通した 3D のストローク: 画面に貼り付いた画像の白い所だけが塗られる。
    mod stencil {
        use super::*;
        use pigmentra_core::brush::{
            BrushStencil, ImageColorSpace, StencilImage, StencilMapping, StencilPoint,
        };
        use pigmentra_core::brush::{StencilMode, StencilTiling};

        const VIEW: f32 = 400.0;

        /// 左半分が白、右半分が黒の 64 × 8 の画像（量のモードで、左半分だけが通る）。
        fn half_image(white: bool, black: bool) -> Arc<StencilImage> {
            let mut rgba = Vec::new();
            for _ in 0..8 {
                for x in 0..64 {
                    let v = if (x < 32 && white) || (x >= 32 && !black) {
                        255
                    } else {
                        0
                    };
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
            Arc::new(
                StencilImage::new(
                    64,
                    8,
                    rgba,
                    ImageColorSpace::Srgb,
                    StencilImage::DEFAULT_MIP_BUDGET_BYTES,
                )
                .unwrap(),
            )
        }

        /// 表示域いっぱいに画像を貼る写し（画像の x は画面の x、画像の y は上向きなので画面の y と逆）。
        fn fill_view() -> SurfaceStencil {
            let to_image =
                StencilMapping::new(64.0 / VIEW as f64, 0.0, 0.0, 0.0, -8.0 / VIEW as f64, 8.0)
                    .unwrap();
            SurfaceStencil::new(to_image, 64.0 / VIEW as f64).unwrap()
        }

        /// 上半分が白（`top_white` でなければ下半分が白）で、残りが黒の 8 × 64 の画像（行は下から。量のモードで、白い側だけが通る）。
        fn top_bottom_image(top_white: bool) -> Arc<StencilImage> {
            let mut rgba = Vec::new();
            for row in 0..64 {
                let v = if (row >= 32) == top_white { 255 } else { 0 };
                for _ in 0..8 {
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
            Arc::new(
                StencilImage::new(
                    8,
                    64,
                    rgba,
                    ImageColorSpace::Srgb,
                    StencilImage::DEFAULT_MIP_BUDGET_BYTES,
                )
                .unwrap(),
            )
        }

        /// `top_bottom_image` を表示域いっぱいに貼る写し。
        fn fill_view_tall() -> SurfaceStencil {
            let to_image =
                StencilMapping::new(8.0 / VIEW as f64, 0.0, 0.0, 0.0, -64.0 / VIEW as f64, 64.0)
                    .unwrap();
            SurfaceStencil::new(to_image, 64.0 / VIEW as f64).unwrap()
        }

        /// 試験のカメラ（立方体を斜めから見る）。
        fn test_view() -> CameraView {
            let g = cube();
            let mut cam = OrbitCamera::framing(&g.bounds());
            cam.yaw = -40.0;
            cam.pitch = 15.0;
            cam.view(VIEW, VIEW)
        }

        /// 既定の線（手前の面から右の面へ、横に渡る）。
        fn across() -> (Vec3, Vec3) {
            (Vec3::new(-0.45, 0.0, -0.5), Vec3::new(0.5, 0.0, -0.25))
        }

        /// 手前の面を縦に渡る線（画面の上から下へ）。
        fn down() -> (Vec3, Vec3) {
            (Vec3::new(0.0, 0.45, -0.5), Vec3::new(0.0, -0.45, -0.5))
        }

        fn paint(
            image: Option<Arc<StencilImage>>,
            surface: Option<SurfaceStencil>,
        ) -> Result<std::collections::BTreeSet<(u32, u32)>, SurfaceStrokeError> {
            Ok(paint_alphas(image, surface)?.into_keys().collect())
        }

        /// 塗られた画素（覆いが 0 でない画素）と、その覆い。
        fn paint_alphas(
            image: Option<Arc<StencilImage>>,
            surface: Option<SurfaceStencil>,
        ) -> Result<std::collections::BTreeMap<(u32, u32), u8>, SurfaceStrokeError> {
            paint_line(image, surface, across(), 0.0, 1.0)
        }

        /// 線（モデルの 2 点）の `t0` から `t1`（0〜1。画面の点で内分）までを塗った画素の組。
        fn paint_part(
            image: Option<Arc<StencilImage>>,
            surface: Option<SurfaceStencil>,
            line: (Vec3, Vec3),
            t0: f32,
            t1: f32,
        ) -> std::collections::BTreeSet<(u32, u32)> {
            paint_line(image, surface, line, t0, t1)
                .unwrap()
                .into_keys()
                .collect()
        }

        fn paint_line(
            image: Option<Arc<StencilImage>>,
            surface: Option<SurfaceStencil>,
            line: (Vec3, Vec3),
            t0: f32,
            t1: f32,
        ) -> Result<std::collections::BTreeMap<(u32, u32), u8>, SurfaceStrokeError> {
            let mut doc = Document::new(256, 256).unwrap();
            let layer = doc.add_layer("1").unwrap();
            doc.clear_history().unwrap();
            let g = Arc::new(cube());
            let view = test_view();
            let settings = BrushSettings {
                radius: 16.0,
                color: Rgba8::new(220, 40, 30, 255),
                ..BrushSettings::default()
            };
            let mut brush = pigmentra_core::Brush::from(settings);
            brush.stencil = image.map(|i| {
                Arc::new(BrushStencil::new(
                    i,
                    StencilMode::Mask,
                    StencilTiling::None,
                    false,
                    None,
                    &[],
                ))
            });
            let mut stroke = doc.begin_brush_stroke(layer, &brush).unwrap();
            let (a, b) = (
                view.to_screen(line.0).unwrap(),
                view.to_screen(line.1).unwrap(),
            );
            let (from, to) = (a + (b - a) * t0, a + (b - a) * t1);
            let begun = SurfaceStroke::begin_with_stencil(
                &mut doc,
                &mut stroke,
                g,
                view,
                &settings,
                Some(&pigmentra_core::geometry::MaterialSet::one(0)),
                from,
                1.0,
                surface,
            );
            let mut s = match begun {
                Ok(s) => s,
                Err(e) => {
                    doc.cancel_stroke(stroke);
                    return Err(e);
                }
            };
            for i in 1..=12 {
                let p = from + (to - from) * (i as f32 / 12.0);
                s.add(&mut doc, &mut stroke, p, 1.0).unwrap();
            }
            s.finish(&mut doc, &mut stroke).unwrap();
            doc.end_stroke(stroke).unwrap();
            let mut painted = std::collections::BTreeMap::new();
            for y in 0..256 {
                for x in 0..256 {
                    let a = doc
                        .composite_pixel(pigmentra_core::Channel::Color, x, y)
                        .unwrap()
                        .a;
                    if a > 0 {
                        painted.insert((x, y), a);
                    }
                }
            }
            Ok(painted)
        }

        #[test]
        fn only_the_open_part_of_the_stencil_is_painted() {
            let plain = paint(None, None).unwrap();
            assert!(plain.len() > 200, "{}", plain.len());
            // 全部が白: ステンシルを使わないのと同じ画素が塗られる
            let open = paint(Some(half_image(true, false)), Some(fill_view())).unwrap();
            assert_eq!(open, plain);
            // 全部が黒: 何も塗られない
            let shut = paint(Some(half_image(false, true)), Some(fill_view())).unwrap();
            assert!(shut.is_empty(), "{}", shut.len());
            // 半分: 左の画素だけ（使わないときに塗られる画素の一部で、画面の左へ寄る）
            let half = paint(Some(half_image(true, true)), Some(fill_view())).unwrap();
            assert!(
                half.len() > 20 && half.len() < plain.len(),
                "{}",
                half.len()
            );
            assert!(half.is_subset(&plain));
        }

        /// 線（画面へ写した 2 点）の `axis`（x が 0、y が 1）の座標が `at` になる所の `t`（0〜1）。
        fn t_at(line: (Vec3, Vec3), axis: usize, at: f32) -> f32 {
            let view = test_view();
            let (a, b) = (
                view.to_screen(line.0).unwrap(),
                view.to_screen(line.1).unwrap(),
            );
            (at - a[axis]) / (b[axis] - a[axis])
        }

        /// 通した画素が、画面の白い側の画素だけであること（黒い側の画素は 1 つも塗られず、白い側は大半が塗られる）。
        fn assert_only_the_white_side(
            through: &std::collections::BTreeSet<(u32, u32)>,
            white: &std::collections::BTreeSet<(u32, u32)>,
            black: &std::collections::BTreeSet<(u32, u32)>,
            what: &str,
        ) {
            assert!(
                white.len() > 50 && black.len() > 50,
                "{what}: {} / {}",
                white.len(),
                black.len()
            );
            assert!(
                white.is_disjoint(black),
                "{what}: テストの線が境をまたいでいる"
            );
            assert_eq!(
                through.intersection(black).count(),
                0,
                "{what}: 黒い側が塗られた"
            );
            assert!(
                through.intersection(white).count() * 10 >= white.len() * 9,
                "{what}: 白い側が塗られない {} / {}",
                through.intersection(white).count(),
                white.len()
            );
        }

        #[test]
        fn the_open_side_of_the_stencil_is_the_side_of_the_screen_it_covers() {
            // 画像の白い左半分は画面の左半分に貼られる。線の画面の x が境（200）から 40 以上離れた左の部分と右の部分で、塗られる画素を
            // ステンシル無しで測っておき、通した結果はその左の画素だけ（右の画素が 1 つも無い）になる。左右が入れ替わる実装は落ちる
            let line = across();
            let view = test_view();
            let (a, b) = (
                view.to_screen(line.0).unwrap(),
                view.to_screen(line.1).unwrap(),
            );
            assert!(a.x < 160.0 && b.x > 240.0, "{a} {b}");
            let (t_left, t_right) = (t_at(line, 0, 160.0), t_at(line, 0, 240.0));
            let left = paint_part(None, None, line, 0.0, t_left);
            let right = paint_part(None, None, line, t_right, 1.0);
            let white_left = paint_part(
                Some(half_image(true, true)),
                Some(fill_view()),
                line,
                0.0,
                1.0,
            );
            assert_only_the_white_side(&white_left, &left, &right, "白が左");
            // 白と黒を入れ替えた画像（白が右）は、逆の側だけを通す
            let white_right = paint_part(
                Some(half_image(false, false)),
                Some(fill_view()),
                line,
                0.0,
                1.0,
            );
            assert_only_the_white_side(&white_right, &right, &left, "白が右");
            assert!(
                white_left.is_disjoint(&white_right)
                    || white_left.intersection(&white_right).count() < white_left.len() / 4
            );
        }

        #[test]
        fn the_top_of_the_image_is_the_top_of_the_screen_in_3d() {
            // 8 × 64 の画像の上半分（画像の行は下から数えるので、後ろの行）が白。縦に渡る線の画面の y が境（200）から 40 以上離れた
            // 上の部分と下の部分で、通した画素が上だけ・（白と黒を替えると）下だけになる
            let line = down();
            let view = test_view();
            let (a, b) = (
                view.to_screen(line.0).unwrap(),
                view.to_screen(line.1).unwrap(),
            );
            assert!(a.y < 160.0 && b.y > 240.0, "{a} {b}");
            let (t_top, t_bottom) = (t_at(line, 1, 160.0), t_at(line, 1, 240.0));
            let top = paint_part(None, None, line, 0.0, t_top);
            let bottom = paint_part(None, None, line, t_bottom, 1.0);
            let white_top = paint_part(
                Some(top_bottom_image(true)),
                Some(fill_view_tall()),
                line,
                0.0,
                1.0,
            );
            assert_only_the_white_side(&white_top, &top, &bottom, "白が上");
            let white_bottom = paint_part(
                Some(top_bottom_image(false)),
                Some(fill_view_tall()),
                line,
                0.0,
                1.0,
            );
            assert_only_the_white_side(&white_bottom, &bottom, &top, "白が下");
        }

        #[test]
        fn the_stencil_follows_its_screen_placement_not_the_model() {
            // 画像を画面の右へずらすと、白い（左半分の）所が右へ動いて、塗られる画素の組が変わる
            let left = paint(Some(half_image(true, true)), Some(fill_view())).unwrap();
            let mut to_image = fill_view().screen_to_image();
            to_image.x0 = -32.0; // 画像の左端が画面の x = 200 になる（白い半分が右の半分を覆う）
            let moved = SurfaceStencil::new(to_image, 64.0 / VIEW as f64).unwrap();
            let right = paint(Some(half_image(true, true)), Some(moved)).unwrap();
            assert!(!right.is_empty() && right != left);
            assert!(left.is_disjoint(&right) || left.intersection(&right).count() < left.len() / 2);
        }

        #[test]
        fn a_stencil_brush_without_a_placement_is_refused() {
            // 画素ごとの点が無いので、文書が断る（黙って塗らない・ステンシルを無視して塗らない）
            let err = paint(Some(half_image(true, false)), None).unwrap_err();
            assert!(matches!(err, SurfaceStrokeError::Core(_)), "{err:?}");
        }

        // ───────── 置き場の口（足跡・点・断り）の直接の試験 ─────────

        /// XY 平面の三角形 1 つだけの面（カメラは −Z 側から +Z を見る）。
        fn single(a: Vec3, b: Vec3, c: Vec3, uv: [Vec2; 3]) -> SurfaceGeometry {
            SurfaceGeometry::new(
                vec![SurfaceTriangle::new(a, b, c, uv[0], uv[1], uv[2])],
                1,
                DEFAULT_WELD_TOLERANCE,
            )
            .unwrap()
        }

        /// 面積 2（(0,0)-(2,0)-(0,2)）、UV の面積は 64 × 64 の文書で 512 テクセル（(0,0)-(0.5,0)-(0,0.5)）の三角形。
        /// テクセルの大きさは √(2 / 512) = 1/16 モデルの単位。
        fn known_triangle() -> SurfaceGeometry {
            single(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(0.0, 2.0, 0.0),
                [Vec2::ZERO, Vec2::new(0.5, 0.0), Vec2::new(0.0, 0.5)],
            )
        }

        fn hit_on(triangle: u32, position: Vec3) -> SurfaceHit {
            SurfaceHit {
                revision: 1,
                renderer: 0,
                material_slot: 0,
                material: 0,
                triangle,
                position,
                normal: Vec3::new(0.0, 0.0, -1.0),
                barycentric: Vec3::new(1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0),
                uv: Vec2::ZERO,
                distance: 0.0,
            }
        }

        /// (0.5, 0.5, 0) を真正面から、この距離で見る 400 × 400 のカメラ。
        fn camera_at(distance: f32) -> CameraView {
            OrbitCamera {
                target: Vec3::new(0.5, 0.5, 0.0),
                yaw: 0.0,
                pitch: 0.0,
                distance,
                model_radius: 1.0,
                ..Default::default()
            }
            .view(400.0, 400.0)
        }

        fn surface(image_per_point: f64) -> SurfaceStencil {
            SurfaceStencil::new(fill_view().screen_to_image(), image_per_point).unwrap()
        }

        #[test]
        fn a_surface_stencil_refuses_a_non_finite_or_negative_ratio() {
            let to_image = fill_view().screen_to_image();
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.001] {
                assert!(
                    matches!(
                        SurfaceStencil::new(to_image, bad),
                        Err(pigmentra_core::error::CoreError::InvalidArgument(_))
                    ),
                    "{bad}"
                );
            }
            let zero = SurfaceStencil::new(to_image, 0.0).expect("0 は読める（いちばん細かい段）");
            assert_eq!(zero.image_per_point(), 0.0);
            assert_eq!(zero.screen_to_image(), to_image);
        }

        #[test]
        fn the_footprint_is_texel_size_in_screen_points_times_image_pixels_per_point() {
            let g = known_triangle();
            let hit = hit_on(0, Vec3::new(0.5, 0.5, 0.0));
            // テクセル 1/16 モデルの単位 → 距離 4 で 400 点の縦の画角 30° は 1 単位 = 400 / (2 × 4 × tan 15°) 点 → × 画像の画素 / 点
            let tan_half = 15.0f64.to_radians().tan();
            let expect = |distance: f64, per_point: f64| {
                (1.0 / 16.0) * 400.0 / (2.0 * distance * tan_half) * per_point
            };
            let near = surface(0.5).footprint(&g, &camera_at(4.0), &hit, 64, 64);
            assert!((near - expect(4.0, 0.5)).abs() < 1e-4, "{near}");
            // 比例: 画像の画素 / 点を 2 倍にすると 2 倍、距離を 2 倍にすると半分
            let double = surface(1.0).footprint(&g, &camera_at(4.0), &hit, 64, 64);
            assert!((double - 2.0 * near).abs() < 1e-4, "{double}");
            let far_hit = hit_on(0, Vec3::new(0.5, 0.5, 0.0));
            let far = surface(0.5).footprint(&g, &camera_at(8.0), &far_hit, 64, 64);
            assert!((far - expect(8.0, 0.5)).abs() < 1e-4 && far < near, "{far}");
            // 文書の画素が 4 倍（縦横 2 倍ずつ）なら、テクセルは半分
            let finer = surface(0.5).footprint(&g, &camera_at(4.0), &hit, 128, 128);
            assert!((finer - near / 2.0).abs() < 1e-4, "{finer}");
            // 0 は 0 のまま（負でも非有限でもない）。カメラの後ろ（近い面より手前）は画面の点が 0 になる（Unity 版の WorldRadiusToGuiPoints と同じ）
            assert_eq!(
                surface(0.0).footprint(&g, &camera_at(4.0), &hit, 64, 64),
                0.0
            );
            let behind = hit_on(0, Vec3::new(0.5, 0.5, -10.0));
            assert_eq!(
                surface(0.5).footprint(&g, &camera_at(4.0), &behind, 64, 64),
                0.0
            );
        }

        #[test]
        fn the_footprint_is_one_when_the_triangle_or_its_areas_are_unusable() {
            let view = camera_at(4.0);
            let at = Vec3::new(0.5, 0.5, 0.0);
            let uv = [Vec2::ZERO, Vec2::new(0.5, 0.0), Vec2::new(0.0, 0.5)];
            let point = |g: &SurfaceGeometry, triangle: u32| {
                surface(0.5).footprint(g, &view, &hit_on(triangle, at), 64, 64)
            };
            // 当たった三角形が無い
            assert_eq!(point(&known_triangle(), 7), 1.0);
            // 面積が 0（3 点が一直線）
            let line = single(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                uv,
            );
            assert_eq!(point(&line, 0), 1.0);
            // UV の面積が 0
            let no_uv = single(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(0.0, 2.0, 0.0),
                [Vec2::new(0.3, 0.3); 3],
            );
            assert_eq!(point(&no_uv, 0), 1.0);
            // 外積は有限（面の組み立てを通る）が、長さを出すところで単精度が溢れて面積が有限でなくなる
            let huge = single(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0e15, 0.0, 0.0),
                Vec3::new(0.0, 2.0e15, 0.0),
                uv,
            );
            assert_eq!(point(&huge, 0), 1.0);
            // 同じ入力で正しいときは、1 ではない
            assert_ne!(point(&known_triangle(), 0), 1.0);
        }

        #[test]
        fn the_point_is_the_screen_position_mapped_into_the_image() {
            let view = camera_at(4.0);
            let to_image = StencilMapping::new(0.5, 0.0, 10.0, 0.0, -0.25, 7.0).unwrap();
            let s = SurfaceStencil::new(to_image, 0.5).unwrap();
            // 注視点は画面の中心（200, 200）に見える → 画像の (110, −43)
            let p = s.point(&view, Vec3::new(0.5, 0.5, 0.0), 2.5);
            assert!(
                (p.x - 110.0).abs() < 1e-3 && (p.y + 43.0).abs() < 1e-3,
                "{p:?}"
            );
            assert_eq!(p.footprint, 2.5, "足跡はそのまま添える");
        }

        #[test]
        fn a_point_behind_the_camera_or_too_far_is_read_from_nowhere() {
            let far = StencilImage::FAR_AWAY;
            let nowhere = |footprint: f64| StencilPoint {
                x: -far,
                y: -far,
                footprint,
            };
            let view = camera_at(4.0);
            let s = surface(0.5);
            // カメラの後ろ（距離 4 の位置の、さらに後ろ）
            assert_eq!(
                s.point(&view, Vec3::new(0.5, 0.5, -10.0), 3.5),
                nowhere(3.5)
            );
            // 写した先が FAR_AWAY 以上
            let wild = StencilMapping::new(1.0e12, 0.0, 0.0, 0.0, 1.0, 0.0).unwrap();
            let s = SurfaceStencil::new(wild, 0.5).unwrap();
            assert_eq!(s.point(&view, Vec3::new(0.5, 0.5, 0.0), 1.5), nowhere(1.5));
            let wild_y = StencilMapping::new(1.0, 0.0, 0.0, 0.0, -1.0e12, 0.0).unwrap();
            let s = SurfaceStencil::new(wild_y, 0.5).unwrap();
            assert_eq!(s.point(&view, Vec3::new(0.5, 0.5, 0.0), 1.5), nowhere(1.5));
        }

        /// 横 1 画素ごとに白と黒が入れ替わる 64 × 8 の縞（いちばん細かい段では縞、粗い段では灰色）。
        fn stripe_image() -> Arc<StencilImage> {
            let mut rgba = Vec::new();
            for _ in 0..8 {
                for x in 0..64 {
                    let v = if x % 2 == 0 { 255 } else { 0 };
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
            Arc::new(
                StencilImage::new(
                    64,
                    8,
                    rgba,
                    ImageColorSpace::Srgb,
                    StencilImage::DEFAULT_MIP_BUDGET_BYTES,
                )
                .unwrap(),
            )
        }

        #[test]
        fn a_larger_footprint_reads_a_coarser_mip_level_and_shows_in_the_painted_values() {
            // 置き場（画面 → 画像の写し）は同じで、足跡を決める画像の画素 / 点だけを変える。縞の画像は、細かい段では 0 か 255、粗い段では灰色
            let crisp = paint_alphas(Some(stripe_image()), Some(surface(0.0))).unwrap();
            let blurry = paint_alphas(Some(stripe_image()), Some(surface(3.0))).unwrap();
            let crisp_max = crisp.values().copied().max().unwrap();
            let blurry_max = blurry.values().copied().max().unwrap();
            assert_eq!(crisp_max, 255, "細かい段: 縞の白は全部通る");
            assert!(
                blurry_max < 200,
                "粗い段: 縞が灰色にならされて、全部は通らない（{blurry_max}）"
            );
            assert!(
                blurry.len() > crisp.len(),
                "灰色は縞の黒の所にも届く（{} と {}）",
                blurry.len(),
                crisp.len()
            );
        }
    }
}

mod geometry_uv_parallel_tests {
    //! UV の位相（位相の対応・アイランドの図・帯の写し）を並列（rayon）で作った結果と、今のスレッドで順に作った結果が同じこと。rayon のスレッドの中では
    //! 並列にせずに作る（門を持ったまま rayon の仕事を待たない。`uv_topology::may_parallelize`）ので、どちらの道で作っても同じ物になる必要がある。

    use std::sync::Arc;

    use glam::{Vec2, Vec3};

    use pigmentra_core::geometry::seam_band::{self, SeamBand};
    use pigmentra_core::geometry::uv_topology::{build_island_map, may_parallelize, Parts};
    use pigmentra_core::geometry::{
        SurfaceGeometry, SurfaceTriangle, UvTopology, UvTopologyError, DEFAULT_WELD_TOLERANCE,
    };

    /// n × n の四角を 3D で隣どうしにつなぎ、UV では並びを散らした升に置いたモデル（三角形が 2 n²。1024 を超えれば位相の対応の作りも並列に分かれる）。
    fn atlas(n: u32) -> Arc<SurfaceGeometry> {
        let mut tris = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let c = u64::from(i + n * j);
                let cell = (c * 7919 + 13) % u64::from(n * n);
                let (cx, cy) = ((cell % u64::from(n)) as f32, (cell / u64::from(n)) as f32);
                let uv = |x: f32, y: f32| {
                    Vec2::new(
                        (cx + 0.25 + 0.5 * x) / n as f32,
                        (cy + 0.25 + 0.5 * y) / n as f32,
                    )
                };
                let p = |x: f32, y: f32| Vec3::new(i as f32 + x, j as f32 + y, 0.0);
                tris.push(SurfaceTriangle::new(
                    p(0., 0.),
                    p(1., 0.),
                    p(1., 1.),
                    uv(0., 0.),
                    uv(1., 0.),
                    uv(1., 1.),
                ));
                tris.push(SurfaceTriangle::new(
                    p(0., 0.),
                    p(1., 1.),
                    p(0., 1.),
                    uv(0., 0.),
                    uv(1., 1.),
                    uv(0., 1.),
                ));
            }
        }
        Arc::new(SurfaceGeometry::new(tris, 1, DEFAULT_WELD_TOLERANCE).unwrap())
    }

    /// 帯の写しの中身が同じか（作るのにかかった時間は見ない）。
    fn same_band(a: &SeamBand, b: &SeamBand) -> bool {
        let (x, y) = (a.stats(), b.stats());
        a.same_content(b)
            && (
                x.seam_edges,
                x.chart_triangles,
                x.texels,
                x.conflicts,
                x.capped_edges,
            ) == (
                y.seam_edges,
                y.chart_triangles,
                y.texels,
                y.conflicts,
                y.capped_edges,
            )
    }

    #[test]
    fn the_correspondence_the_island_map_and_the_band_are_the_same_built_in_parallel_or_in_order() {
        let g = atlas(24);
        assert!(
            g.triangle_count() > 1024,
            "位相の対応の作りが並列に分かれる大きさ"
        );
        for material in [Some(pigmentra_core::geometry::MaterialSet::one(0)), None] {
            let material = material.as_ref();
            let (parallel, in_order) = (
                Parts::new(&g, material, true),
                Parts::new(&g, material, false),
            );
            assert_eq!(parallel, in_order, "位相の対応 {material:?}");
            assert!(parallel.seams.len() > 1000 && parallel.island_count > 500);
            for size in [96u32, 256] {
                let a = build_island_map(&g, material, &parallel, size, size, u64::MAX / 4, true)
                    .unwrap();
                let b = build_island_map(&g, material, &in_order, size, size, u64::MAX / 4, false)
                    .unwrap();
                assert_eq!(a, b, "アイランドの図 {size}");
            }
        }
    }

    #[test]
    fn the_band_and_its_refusals_are_the_same_built_in_parallel_or_in_order() {
        let g = atlas(16);
        let topology = UvTopology::new(
            g.clone(),
            Some(&pigmentra_core::geometry::MaterialSet::one(0)),
        );
        let size = 192;
        let islands = Arc::new(
            build_island_map(
                &g,
                Some(&pigmentra_core::geometry::MaterialSet::one(0)),
                topology.parts(),
                size,
                size,
                u64::MAX / 4,
                false,
            )
            .unwrap(),
        );
        let mut built = 0;
        let mut refused = 0;
        // 予算を絞っていくと、どこかで断る。断る予算も、断る理由も、並列でも順にでも同じ
        for band in [8u32, 32] {
            for budget in [
                4u64 << 10,
                64 << 10,
                256 << 10,
                1 << 20,
                4 << 20,
                64 << 20,
                u64::MAX / 4,
            ] {
                let a = seam_band::build(&topology, islands.clone(), band, budget, true);
                let b = seam_band::build(&topology, islands.clone(), band, budget, false);
                match (a, b) {
                    (Ok(a), Ok(b)) => {
                        assert!(same_band(&a, &b), "帯 {band}・予算 {budget}");
                        built += 1;
                    }
                    (Err(a), Err(b)) => {
                        assert_eq!(a, b, "帯 {band}・予算 {budget}");
                        assert!(matches!(a, UvTopologyError::Budget { .. }));
                        refused += 1;
                    }
                    (a, b) => panic!(
                        "帯 {band}・予算 {budget}: 並列は {:?}、順には {:?}",
                        a.map(|_| ()),
                        b.map(|_| ())
                    ),
                }
            }
        }
        assert!(
            built >= 4 && refused >= 2,
            "作れた {built}・断った {refused}"
        );
    }

    /// rayon のスレッドの外では並列、中では並列にしない。
    #[test]
    fn only_threads_outside_rayon_build_in_parallel() {
        assert!(may_parallelize());
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        assert!(!pool.install(may_parallelize));
        let pool_of_one = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        assert!(!pool_of_one.install(|| rayon::join(may_parallelize, may_parallelize).0));
    }
}

mod geometry_project {
    use pigmentra_core::geometry::project::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, DVec3, Vec2, Vec3},
        pigmentra_core::brush::edge::{self, TexelMetric},
        pigmentra_core::brush::profile,
        pigmentra_core::brush::AntiAlias,
        pigmentra_core::geometry::build::{position_key, FastMap},
        pigmentra_core::geometry::camera::CameraView,
        pigmentra_core::geometry::dab::{DabRefusal, SurfaceDabResult, SurfacePixel},
        pigmentra_core::geometry::materials::{admits, MaterialSet},
        pigmentra_core::geometry::query::coverage,
        pigmentra_core::geometry::symmetry::{MirrorPlane, RadialSymmetry},
        pigmentra_core::geometry::tangent_dab::SurfaceAlignment,
        pigmentra_core::geometry::unity::{clamp01, finite2},
        pigmentra_core::geometry::{SurfaceGeometry, SurfaceHit},
        rayon::prelude::*,
        std::cell::RefCell,
        std::sync::atomic::{AtomicUsize, Ordering},
        std::sync::Arc,
    };

    /// 区画の投影の画素は、下の行から（同じ位置は三角形・辺の番号の順に）並び、テクセルの画面の大きさも同じ順に付いてくる。
    #[test]
    fn a_bucket_holds_its_pixels_in_row_order_with_their_metrics_alongside() {
        let pixel = |x: u16, y: u16, face: u32, rank: u8| ProjPixel {
            x,
            y,
            face,
            sx: x as f32,
            sy: y as f32,
            weight: 1.0,
            position: Vec3::new(x as f32, y as f32, face as f32),
            rank,
        };
        let given = [
            (pixel(5, 2, 0, 0), 1.0),
            (pixel(3, 1, 7, 0), 2.0),
            (pixel(3, 1, 4, 2), 3.0),
            (pixel(9, 0, 1, 0), 4.0),
            (pixel(3, 1, 4, 1), 5.0),
        ];
        let sorted = Bucket {
            pixels: given.iter().map(|p| p.0).collect(),
            metrics: given.iter().map(|p| [p.1, 0.0, 0.0]).collect(),
            columns: given.iter().map(|p| [p.1, 0.0, 0.0, 0.0]).collect(),
        }
        .sorted();
        let order: Vec<(u16, u16, u32, u8)> = sorted
            .pixels
            .iter()
            .map(|p| (p.x, p.y, p.face, p.rank))
            .collect();
        assert_eq!(
            order,
            [
                (9, 0, 1, 0),
                (3, 1, 4, 1),
                (3, 1, 4, 2),
                (3, 1, 7, 0),
                (5, 2, 0, 0)
            ]
        );
        let metrics: Vec<f32> = sorted.metrics.iter().map(|m| m[0]).collect();
        assert_eq!(metrics, [4.0, 5.0, 3.0, 2.0, 1.0], "画面の大きさも同じ順");
        let columns: Vec<f32> = sorted.columns.iter().map(|m| m[0]).collect();
        assert_eq!(columns, metrics, "画面の動きも同じ順");
        // もう並んでいれば、そのまま
        let again = Bucket {
            pixels: sorted.pixels.clone(),
            metrics: sorted.metrics.clone(),
            columns: sorted.columns.clone(),
        }
        .sorted();
        assert_eq!(again.metrics, sorted.metrics);
        assert_eq!(again.columns, sorted.columns);
        // 画面の大きさを持たない投影の塗りは、空のまま
        let plain = Bucket {
            pixels: given.iter().map(|p| p.0).collect(),
            metrics: Vec::new(),
            columns: Vec::new(),
        }
        .sorted();
        assert!(plain.metrics.is_empty() && plain.columns.is_empty());
        assert_eq!(plain.pixels.len(), 5);
    }

    #[test]
    fn deterministic_cos_matches_the_library_closely() {
        for d in [0.0f64, 10.0, 45.0, 60.0, 80.0, 85.0, 90.0] {
            let want = d.to_radians().cos();
            assert!((deterministic_cos_degrees(d) - want).abs() < 1e-13, "{d}");
        }
    }

    #[test]
    fn spans_match_the_per_texel_test() {
        let t = pigmentra_core::geometry::SurfaceTriangle::new(
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
            Vec2::new(0.1, 0.13),
            Vec2::new(0.83, 0.27),
            Vec2::new(0.4, 0.9),
        );
        let uv = UvFace::new(&t, 64, 48).unwrap();
        for y in 0..48 {
            let expected: Vec<i32> = (0..64).filter(|&x| UvFace::inside(uv.bary(x, y))).collect();
            let got: Vec<i32> = uv
                .span(y, 64)
                .map_or(Vec::new(), |(a, b)| (a..=b).collect());
            assert_eq!(got, expected, "row {y}");
        }
    }

    #[test]
    fn the_mask_fills_whole_words_and_tails() {
        let mut m = UvMask::new(200, 2);
        let stride = m.stride;
        UvMask::fill(&mut m.words[stride..2 * stride], 3, 150);
        for x in 0..200 {
            assert_eq!(m.get(x, 1), (3..=150).contains(&x), "{x}");
            assert!(!m.get(x, 0));
        }
    }

    /// 丸い筆先のアンチエイリアス: 帯は投影の画素ごとのテクセルの画面の大きさで直し（向きでも違う）、届く半径の外は 0。中心の 2 倍より
    /// 大きく写るテクセルでは、帯を届く半径に収まる幅で止める。テクセルの大きさを持たない画素は今の式。
    #[test]
    fn the_round_band_follows_each_pixels_texel_and_stops_at_the_reach() {
        use pigmentra_core::brush::AntiAlias;
        let h = 1.0;
        let center = TexelMetric::from_columns((1.0, 0.0), (0.0, 1.0));
        let round = RoundCover::new(10.0, h).with_anti_alias(AntiAlias::Strong, Some(center));
        let reach = round.reach();
        // 中心の 2 倍まで帯が収まる: 半径 10 + 帯 2 × 2 / 2 + …
        assert!(reach > 11.9 && reach < 12.1, "{reach}");
        // テクセルが画面で 1 点（中心と同じ）: 帯は画面の 2 点。縁の 9 点と 11 点の間を smoothstep で
        let metric = |k: f32| [k * k, 0.0, k * k];
        let at = |x: f64, k: f32| round.cover(x, 0.0, 0, 0, metric(k));
        assert_eq!(at(8.9, 1.0), 1.0);
        assert!((at(10.0, 1.0) - 0.5).abs() < 1e-6);
        assert_eq!(at(11.0, 1.0), 0.0);
        // テクセルが画面で 0.5 点: 帯は画面の 1 点（縁の 9.5〜10.5）
        assert_eq!(at(9.45, 0.5), 1.0);
        assert!(at(10.25, 0.5) > 0.0 && at(10.55, 0.5) == 0.0);
        // 横だけ 0.5 点に縮むテクセル: 横の向きは帯 1 点、縦の向きは 2 点
        let squashed = [0.25f32, 0.0, 1.0];
        assert_eq!(round.cover(10.55, 0.0, 0, 0, squashed), 0.0);
        assert!(round.cover(0.0, 10.55, 0, 0, squashed) > 0.0);
        // 中心の 4 倍に写るテクセル: 帯は届く半径に収まる幅で止まり、届く半径の外は 0
        assert!(at(11.5, 4.0) > 0.0);
        assert_eq!(at(reach, 4.0), 0.0);
        assert_eq!(round.cover(0.0, reach + 0.01, 0, 0, metric(8.0)), 0.0);
        // テクセルの大きさを持たない画素（なし のストロークの投影の塗り）は今の式
        let old = RoundCover::new(10.0, h);
        for x in [0.0, 9.0, 9.99, 10.0, 10.5] {
            assert_eq!(
                round.cover(x, 0.0, 0, 0, [0.0; 3]),
                old.cover(x, 0.0, 0, 0, [0.0; 3])
            );
        }
    }
}

mod geometry_refit {
    use glam::{Quat, Vec3};

    use pigmentra_core::geometry::refit::*;
    use pigmentra_core::geometry::{
        intersect_triangle, model_triangles, world_radius, Ray, DEFAULT_WELD_TOLERANCE,
    };
    use pigmentra_core::skin::{demo_figure, FigureDetail, Pose, Rig};
    #[allow(unused_imports)]
    use {
        pigmentra_core::geometry::unity::{finite2, finite3, fmax, magnitude, vmax, vmin, Bounds},
        pigmentra_core::geometry::{BuildTimings, GeometryError, SurfaceGeometry, SurfaceTriangle},
        std::time::Instant,
    };

    fn figure() -> (Rig, SurfaceGeometry) {
        let rig = demo_figure(FigureDetail::SMALL);
        let rest = rig.deform(&rig.rest_pose()).unwrap();
        let g = SurfaceGeometry::new(model_triangles(&rest).unwrap(), 1, DEFAULT_WELD_TOLERANCE)
            .unwrap();
        (rig, g)
    }

    fn bent(rig: &Rig) -> Pose {
        let mut pose = rig.rest_pose();
        let find = |name: &str| rig.bones().iter().position(|b| b.name == name).unwrap();
        // 右腕を下ろして肘を曲げ、左脚を前へ、背を少し丸める
        pose.locals[find("右上腕")].rotation = Quat::from_rotation_z(-1.3);
        pose.locals[find("右前腕")].rotation = Quat::from_rotation_y(1.2);
        pose.locals[find("左太もも")].rotation = Quat::from_rotation_x(-0.9);
        pose.locals[find("背骨")].rotation = Quat::from_rotation_x(0.35);
        pose.blend_weights[0][0] = 100.0;
        pose
    }

    fn posed(rig: &Rig, pose: &Pose) -> Vec<SurfaceTriangle> {
        model_triangles(&rig.deform(pose).unwrap()).unwrap()
    }

    /// 全部の三角形を総当たりした、いちばん近い当たり（表の面だけ）。
    fn brute(triangles: &[SurfaceTriangle], ray: Ray) -> Option<(u32, f32)> {
        let mut best: Option<(u32, f32)> = None;
        for (i, t) in triangles.iter().enumerate() {
            if let Some((d, _)) = intersect_triangle(ray.origin(), ray.direction(), t, true) {
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((i as u32, d));
                }
            }
        }
        best
    }

    fn rays(g: &SurfaceGeometry, n: usize) -> Vec<Ray> {
        let mut s = 0x9E37_79B9u64;
        let mut r = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            ((s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32
        };
        let (c, e) = (g.bounds().center, g.bounds().extents.length());
        (0..n)
            .map(|_| {
                let o = c + Vec3::new(r(), r(), r()) * e * 2.0;
                let t = c + Vec3::new(r(), r(), r()) * e * 0.5;
                Ray::new(o, t - o)
            })
            .collect()
    }

    #[test]
    fn refit_with_the_same_positions_keeps_every_box() {
        let (_, g) = figure();
        let same = g
            .reposition(g.triangles().to_vec(), 2, BvhUpdate::Refit)
            .unwrap();
        assert_eq!(same.revision(), 2);
        assert_eq!(same.bounds(), g.bounds());
        assert_eq!(same.nodes.len(), g.nodes.len());
        for (a, b) in same.nodes.iter().zip(&g.nodes) {
            assert_eq!(a.bounds, b.bounds);
            assert_eq!((a.lo, a.hi), (b.lo, b.hi));
        }
        assert_eq!(same.visibility_epsilon(), g.visibility_epsilon());
    }

    #[test]
    fn posed_snapshot_hits_like_brute_force_with_refit_and_rebuild() {
        let (rig, g) = figure();
        let tri = posed(&rig, &bent(&rig));
        let refit = g.reposition(tri.clone(), 2, BvhUpdate::Refit).unwrap();
        let rebuilt = g.reposition(tri.clone(), 3, BvhUpdate::Rebuild).unwrap();
        assert!(refit.bounds() != g.bounds(), "ポーズで箱が変わる");
        let mut hits = 0;
        for ray in rays(&refit, 2000) {
            let want = brute(&tri, ray);
            let a = refit.raycast(ray, true, f32::INFINITY);
            let b = rebuilt.raycast(ray, true, f32::INFINITY);
            // 三角形は同じ。距離は raycast が向きをもう 1 度 normalized する（C# と同じ）分の丸めだけ違ってよい
            assert_eq!(a.map(|h| h.triangle), want.map(|w| w.0));
            assert_eq!(b.map(|h| h.triangle), want.map(|w| w.0));
            if let (Some(a), Some((_, d))) = (a, want) {
                assert!((a.distance - d).abs() <= d * 1e-6, "{} と {d}", a.distance);
            }
            assert_eq!(a.map(|h| (h.distance, h.uv)), b.map(|h| (h.distance, h.uv)));
            hits += want.is_some() as usize;
        }
        assert!(hits > 200, "当たりが少なすぎる: {hits}");
        // 隣り合わせは元の形のまま、作り直しでも同じ
        for i in 0..g.triangle_count() {
            assert_eq!(refit.neighbors(i), g.neighbors(i));
            assert_eq!(rebuilt.neighbors(i), g.neighbors(i));
        }
        // ブラシの大きさの基準も元のまま
        assert_eq!(refit.brush_scale(), g.brush_scale());
        assert_eq!(rebuilt.brush_scale(), g.brush_scale());
        assert_eq!(
            world_radius(&refit, 16.0, 2048),
            world_radius(&g, 16.0, 2048)
        );
    }

    #[test]
    fn a_ray_at_a_posed_triangle_finds_its_uv() {
        let (rig, g) = figure();
        let pose = bent(&rig);
        let tri = posed(&rig, &pose);
        let refit = g.reposition(tri.clone(), 2, BvhUpdate::Refit).unwrap();
        // 曲げた右の前腕の三角形（UV アイランドは 2 番目）の真ん中へ、面の法線の向きの外から撃つ
        let arm = &rig.meshes()[1];
        assert_eq!(arm.mesh.name, "右腕");
        let first = rig.meshes()[0].mesh.triangle_count();
        let count = arm.mesh.triangle_count();
        let mut checked = 0;
        for i in (first + count / 2..first + count).step_by(97) {
            let t = &tri[i];
            let center = (t.a + t.b + t.c) / 3.0;
            let n = t.normal();
            let hit = refit
                .raycast(Ray::new(center + n * 0.02, -n), true, f32::INFINITY)
                .expect("当たる");
            assert_eq!(hit.triangle as usize, i);
            let uv = (t.uv_a + t.uv_b + t.uv_c) / 3.0;
            assert!((hit.uv - uv).length() < 1e-4, "UV {} と {}", hit.uv, uv);
            // 休みの形では、同じ三角形はずっと離れた所にある（ポーズで動いた）
            let rest = &g.triangles()[i];
            assert!(((rest.a + rest.b + rest.c) / 3.0 - center).length() > 0.05);
            checked += 1;
        }
        assert!(checked >= 3);
    }

    #[test]
    fn reposition_refuses_other_triangles() {
        let (rig, g) = figure();
        let mut tri = posed(&rig, &bent(&rig));
        tri.pop();
        assert_eq!(
            g.reposition(tri, 2, BvhUpdate::Refit).err(),
            Some(GeometryError::Mismatch)
        );
        let mut tri = posed(&rig, &bent(&rig));
        tri[5].uv_a.x += 0.25;
        assert_eq!(
            g.reposition(tri, 2, BvhUpdate::Refit).err(),
            Some(GeometryError::Mismatch)
        );
        let mut tri = posed(&rig, &bent(&rig));
        tri[3].material_slot += 1;
        assert_eq!(
            g.reposition(tri, 2, BvhUpdate::Rebuild).err(),
            Some(GeometryError::Mismatch)
        );
        let mut tri = posed(&rig, &bent(&rig));
        tri[7].b.y = f32::NAN;
        assert_eq!(
            g.reposition(tri.clone(), 2, BvhUpdate::Refit).err(),
            Some(GeometryError::NonFinite)
        );
        assert_eq!(
            g.reposition(tri, 2, BvhUpdate::Rebuild).err(),
            Some(GeometryError::NonFinite)
        );
    }
}

mod geometry_restrict {
    use pigmentra_core::geometry::{cube_sphere, model_triangles, world_radius, Ray};
    #[allow(unused_imports)]
    use {
        pigmentra_core::geometry::build::{self, Cancel},
        pigmentra_core::geometry::{GeometryError, SurfaceGeometry, SurfaceTriangle},
    };

    fn sphere() -> (Vec<SurfaceTriangle>, SurfaceGeometry) {
        let tri = model_triangles(&[cube_sphere(6, 1.0)]).unwrap();
        let g = SurfaceGeometry::new(
            tri.clone(),
            1,
            pigmentra_core::geometry::DEFAULT_WELD_TOLERANCE,
        )
        .unwrap();
        (tri, g)
    }

    /// y が 0 より上の三角形を残す。
    fn upper(tri: &[SurfaceTriangle]) -> Vec<bool> {
        tri.iter()
            .map(|t| (t.a.y + t.b.y + t.c.y) / 3.0 > 0.0)
            .collect()
    }

    fn kept(tri: &[SurfaceTriangle], keep: &[bool]) -> Vec<SurfaceTriangle> {
        tri.iter()
            .zip(keep)
            .filter(|(_, k)| **k)
            .map(|(t, _)| *t)
            .collect()
    }

    #[test]
    fn keeping_everything_matches_the_original() {
        let (tri, g) = sphere();
        let all = vec![true; tri.len()];
        let same = g.restrict(&all, tri.clone(), 2).unwrap();
        assert_eq!(same.revision(), 2);
        assert_eq!(same.triangle_count(), g.triangle_count());
        for i in 0..g.triangle_count() {
            assert_eq!(same.neighbors(i), g.neighbors(i));
        }
        assert_eq!(same.bounds(), g.bounds());
    }

    #[test]
    fn the_rest_keeps_only_its_own_neighbours_renumbered() {
        let (tri, g) = sphere();
        let keep = upper(&tri);
        let part = g.restrict(&keep, kept(&tri, &keep), 2).unwrap();
        let count = keep.iter().filter(|k| **k).count();
        assert!(count > 0 && count < tri.len());
        assert_eq!(part.triangle_count(), count);
        // 新しい番号 → 元の番号
        let old: Vec<usize> = (0..tri.len()).filter(|&i| keep[i]).collect();
        for (new, &o) in old.iter().enumerate() {
            let want: Vec<u32> = g
                .neighbors(o)
                .iter()
                .filter(|&&j| keep[j as usize])
                .map(|&j| old.iter().position(|&x| x == j as usize).unwrap() as u32)
                .collect();
            assert_eq!(part.neighbors(new), &want[..], "三角形 {o}");
        }
        // 隠した側の隣は残っていない（境目の三角形は隣が減る）
        let lost = old
            .iter()
            .enumerate()
            .filter(|(new, &o)| part.neighbors(*new).len() < g.neighbors(o).len())
            .count();
        assert!(lost > 0, "境目の三角形の隣が減る");
    }

    #[test]
    fn removed_triangles_are_not_hit_and_the_brush_stays_the_same_size() {
        let (tri, g) = sphere();
        let keep = upper(&tri);
        let part = g.restrict(&keep, kept(&tri, &keep), 2).unwrap();
        // 真上から撃つと、残した側の表に当たる。真下から撃つと、隠した側の面は無く、内側の上の面（裏）には当たらない（裏面は除く）
        let from_above = Ray::new(glam::Vec3::new(0.0, 5.0, 0.0), -glam::Vec3::Y);
        assert!(part.raycast(from_above, true, f32::INFINITY).is_some());
        let from_below = Ray::new(glam::Vec3::new(0.0, -5.0, 0.0), glam::Vec3::Y);
        assert!(g.raycast(from_below, true, f32::INFINITY).is_some());
        assert!(
            part.raycast(from_below, true, f32::INFINITY).is_none(),
            "隠した側の面には当たらない"
        );
        // 当たった三角形は、残した三角形の番号
        let hit = part.raycast(from_above, true, f32::INFINITY).unwrap();
        assert!((hit.triangle as usize) < part.triangle_count());
        // 箱は小さくなるが、ブラシの大きさの基準は元のまま
        assert!(part.bounds().size().y < g.bounds().size().y);
        assert_eq!(part.brush_scale(), g.brush_scale());
        assert_eq!(
            world_radius(&part, 16.0, 2048),
            world_radius(&g, 16.0, 2048)
        );
    }

    #[test]
    fn restrict_refuses_a_different_selection() {
        let (tri, g) = sphere();
        let keep = upper(&tri);
        let mut some = kept(&tri, &keep);
        some.pop();
        assert_eq!(
            g.restrict(&keep, some, 2).err(),
            Some(GeometryError::Mismatch),
            "数が合わない"
        );
        assert_eq!(
            g.restrict(&keep[1..], kept(&tri, &keep), 2).err(),
            Some(GeometryError::Mismatch),
            "印の長さが合わない"
        );
        let mut moved_uv = kept(&tri, &keep);
        moved_uv[3].uv_a.x += 0.25;
        assert_eq!(
            g.restrict(&keep, moved_uv, 2).err(),
            Some(GeometryError::Mismatch),
            "UV が違う"
        );
        let mut broken = kept(&tri, &keep);
        broken[2].b.y = f32::NAN;
        assert_eq!(
            g.restrict(&keep, broken, 2).err(),
            Some(GeometryError::NonFinite)
        );
    }
}

mod geometry_screen {
    use pigmentra_core::geometry::screen::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, Vec2},
        pigmentra_core::geometry::build::FastMap,
        pigmentra_core::geometry::camera::CameraView,
        pigmentra_core::geometry::dab::DabRefusal,
        pigmentra_core::geometry::materials::{admits, MaterialSet},
        pigmentra_core::geometry::paint::{pick, SurfaceStrokeError},
        pigmentra_core::geometry::project::{
            AreaCover, ProjectionSettings, SurfaceProjector, SweepPixel,
        },
        pigmentra_core::geometry::SurfaceGeometry,
        pigmentra_core::selection::MAX_POLYGON_POINTS,
        pigmentra_core::{Document, SelectionMask, TileCoord},
        std::sync::Arc,
    };

    /// 全部の辺を辿る判定（2D の `SelectionMask::polygon` と同じ式）。
    fn brute(points: &[DVec2], p: DVec2) -> bool {
        let mut right = 0;
        let mut j = points.len() - 1;
        for i in 0..points.len() {
            let (a, b) = (points[i], points[j]);
            if (a.y > p.y) != (b.y > p.y) {
                let xc = (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
                if p.x < xc {
                    right += 1;
                }
            }
            j = i;
        }
        right % 2 == 1
    }

    /// 決まった並びの疑似乱数（0〜1）。
    fn next(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 11) as f64 / (1u64 << 53) as f64
    }

    #[test]
    fn the_banded_test_gives_the_same_answer_as_walking_every_edge_inside_and_outside_the_banded_range(
    ) {
        let mut seed = 7u64;
        for n in [3usize, 4, 9, 40, 300] {
            // 表示域（高さ 200）の上下に大きくはみ出す点も混ぜる
            let points: Vec<DVec2> = (0..n)
                .map(|i| {
                    let far = i % 7 == 3;
                    DVec2::new(
                        next(&mut seed) * 260.0 - 30.0,
                        if far {
                            next(&mut seed) * 4000.0 - 2000.0
                        } else {
                            next(&mut seed) * 260.0 - 30.0
                        },
                    )
                })
                .collect();
            let (lo, hi) = points
                .iter()
                .fold((DVec2::MAX, DVec2::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
            let center = (lo + hi) * 0.5;
            let edges = PolygonEdges::new(&points, center, 200.0, 1 << 30).unwrap();
            for _ in 0..4000 {
                // 点は箱の中と、箱の少し外（帯の範囲の外・全部の点の高さの外）から
                let p = DVec2::new(
                    lo.x - 20.0 + next(&mut seed) * (hi.x - lo.x + 40.0),
                    lo.y - 20.0 + next(&mut seed) * (hi.y - lo.y + 40.0),
                );
                assert_eq!(
                    edges.inside(p.x - center.x, p.y - center.y),
                    brute(&points, p),
                    "{n} 点 {p:?}"
                );
            }
        }
    }
}

mod geometry_stroke {
    #[allow(unused_imports)]
    use glam::{DVec2, Vec2};
    use pigmentra_core::geometry::stroke::*;

    #[test]
    fn straight_input_gives_evenly_spaced_dabs_and_waits_for_the_last_point() {
        let mut s = ScreenStrokeSampler::new(Vec2::new(0.0, 0.0), 1.0);
        let mut out = Vec::new();
        s.add(Vec2::new(10.0, 0.0), 1.0, |_| 2.0, &mut out).unwrap();
        assert!(out.is_empty(), "最初の区間は次の点まで待つ");
        s.add(Vec2::new(20.0, 0.0), 0.5, |_| 2.0, &mut out).unwrap();
        assert_eq!(out.len(), 5);
        for (i, (p, pressure)) in out.iter().enumerate() {
            assert!(
                (p.x - 2.0 * (i + 1) as f32).abs() < 1e-4 && p.y.abs() < 1e-5,
                "{p}"
            );
            assert_eq!(*pressure, 1.0);
        }
        out.clear();
        s.finish(|_| 2.0, &mut out).unwrap();
        assert_eq!(out.len(), 5);
        assert_eq!(out.last().unwrap().0, Vec2::new(20.0, 0.0));
        assert!((out.last().unwrap().1 - 0.5).abs() < 1e-6);
    }

    /// 速い入力の長い区間（1 回の入力で塗る数を超えるダブ）も、全部の位置を出す。断るのは、ありえない長さの区間だけ。
    #[test]
    fn a_long_segment_gives_all_its_dabs_and_only_an_absurd_one_is_refused() {
        let mut s = ScreenStrokeSampler::new(Vec2::ZERO, 1.0);
        let mut out = Vec::new();
        s.add(Vec2::new(1000.0, 0.0), 1.0, |_| 1.0, &mut out)
            .unwrap();
        s.finish(|_| 1.0, &mut out).unwrap();
        assert_eq!(out.len(), 1000);
        assert_eq!(out.last().unwrap().0, Vec2::new(1000.0, 0.0));

        let mut s = ScreenStrokeSampler::new(Vec2::ZERO, 1.0);
        let mut out = Vec::new();
        let far = SURFACE_DABS_PER_SEGMENT as f32 + 10.0;
        s.add(Vec2::new(far, 0.0), 1.0, |_| 1.0, &mut out).unwrap();
        assert_eq!(s.finish(|_| 1.0, &mut out), Err(TooManyDabs));
        assert!(out.is_empty());
        let mut s = ScreenStrokeSampler::new(Vec2::ZERO, 1.0);
        s.add(Vec2::new(f32::MAX, 0.0), 1.0, |_| 1.0, &mut out)
            .unwrap();
        assert_eq!(s.finish(|_| 1.0, &mut out), Err(TooManyDabs));
        assert!(out.is_empty());
    }

    /// 2D と同じく、前の区間の余りを持ち越して線の長さで間隔ごとに置く: 入力の点の間が間隔より短くても、区間ごとにダブは増えず、
    /// 同じ線をどう区切って入力しても、同じ位置に同じ数のダブが並ぶ。
    #[test]
    fn dabs_follow_the_line_length_whatever_the_input_spacing() {
        let positions = |cuts: &[f32], curve: bool| -> Vec<f32> {
            let mut s = ScreenStrokeSampler::with_curve(ScreenPoint::new(Vec2::ZERO, 1.0), curve);
            let (mut out, mut dual) = (Vec::new(), Vec::new());
            for &x in cuts {
                s.add_point(
                    ScreenPoint::new(Vec2::new(x, 0.0), 1.0),
                    |_| (2.5, Some(4.0)),
                    &mut out,
                    &mut dual,
                )
                .unwrap();
            }
            s.finish_points(|_| (2.5, Some(4.0)), &mut out, &mut dual)
                .unwrap();
            assert!((s.length() - 30.0).abs() < 1e-3, "{}", s.length());
            assert_eq!(dual.len(), 7, "2 つ目のダブも長さで: 4・8・…・28");
            out.iter()
                .map(|d| {
                    assert!((d.arc - d.at.x as f64).abs() < 1e-4, "{d:?}");
                    d.at.x
                })
                .collect()
        };
        let even = positions(&[30.0], false);
        assert_eq!(even.len(), 12, "2.5・5・…・30");
        for (i, x) in even.iter().enumerate() {
            assert!((x - 2.5 * (i + 1) as f32).abs() < 1e-4, "{even:?}");
        }
        // 間隔より短い区間に刻んでも・ばらばらの長さに刻んでも、同じ位置（等間隔の点なら曲線も一直線なので同じ）
        let short: Vec<f32> = (1..=30).map(|i| i as f32).collect();
        let ragged = [0.7, 1.1, 4.0, 4.3, 9.9, 13.0, 21.6, 22.0, 29.2, 30.0];
        for (cuts, curves) in [
            (&short[..], &[false, true][..]),
            (&ragged[..], &[false][..]),
        ] {
            for &curve in curves {
                let got = positions(cuts, curve);
                assert_eq!(got.len(), even.len(), "{cuts:?} {curve}");
                for (a, b) in got.iter().zip(&even) {
                    assert!((a - b).abs() < 1e-3, "{cuts:?} {curve}: {got:?}");
                }
            }
        }
    }

    #[test]
    fn curve_passes_through_the_points() {
        let (x, y) = StrokeCurve::point(0.0, 0.0, 1.0, 1.0, 3.0, 0.0, 4.0, 2.0, 0.0);
        assert!((x - 1.0).abs() < 1e-12 && (y - 1.0).abs() < 1e-12);
        let (x, y) = StrokeCurve::point(0.0, 0.0, 1.0, 1.0, 3.0, 0.0, 4.0, 2.0, 1.0);
        assert!((x - 3.0).abs() < 1e-12 && y.abs() < 1e-12);
    }
}

mod geometry_tangent_dab {
    use pigmentra_core::geometry::tangent_dab::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, DVec3, Vec3},
        pigmentra_core::brush::TexelMetric,
        pigmentra_core::geometry::camera::CameraView,
        pigmentra_core::geometry::dab::{DabRefusal, SurfaceDabResult, SurfacePixel},
        pigmentra_core::geometry::materials::{admits, MaterialSet},
        pigmentra_core::geometry::paint::SurfaceSymmetrySetup,
        pigmentra_core::geometry::project::{
            ProjectionSettings, ScreenCover, Shared, UvFace, SEAM0,
        },
        pigmentra_core::geometry::sampling::{SamplingChart, SamplingError},
        pigmentra_core::geometry::symmetry::{find_copy, union_dabs, CopyHit, MirrorOutcome},
        pigmentra_core::geometry::{SurfaceGeometry, SurfaceHit, SurfaceTriangle},
        rayon::prelude::*,
        std::sync::Arc,
    };

    #[test]
    fn the_frame_follows_the_camera_up_and_keeps_right_on_the_camera_right() {
        // 正面（−Z）を向く面を、−Z の側から見る（Unity と同じ左手系: 右 X・上 Y・前 Z）
        let f = TangentFrame::new(DVec3::NEG_Z, DVec3::Y, DVec3::X, DVec3::Z).unwrap();
        assert!((f.up - DVec3::Y).length() < 1e-12);
        assert!((f.right - DVec3::X).length() < 1e-12);
        // 斜めの面でも、上は接平面の中で、右はカメラの右の側
        let n = DVec3::new(0.0, 0.6, -0.8);
        let f = TangentFrame::new(n, DVec3::Y, DVec3::X, DVec3::Z).unwrap();
        assert!(f.up.dot(n).abs() < 1e-12 && f.right.dot(n).abs() < 1e-12);
        assert!(f.up.y > 0.0 && f.right.x > 0.0);
        // 上が法線と重なる（真上を向く面を水平に見る）: 右はカメラの右、上は奥（前の向き）
        let f = TangentFrame::new(DVec3::Y, DVec3::Y, DVec3::X, DVec3::Z).unwrap();
        assert!((f.right - DVec3::X).length() < 1e-12);
        assert!((f.up - DVec3::Z).length() < 1e-12);
    }

    #[test]
    fn a_mirrored_frame_swaps_left_and_right() {
        let f = TangentFrame::new(DVec3::NEG_Z, DVec3::Y, DVec3::X, DVec3::Z).unwrap();
        let mirror = |d: Vec3| Vec3::new(-d.x, d.y, d.z);
        let m = f.mapped(mirror, Vec3::NEG_Z).unwrap();
        assert!((m.right - DVec3::NEG_X).length() < 1e-6);
        assert_eq!(m.up_sign(), -f.up_sign());
    }

    #[test]
    fn clipping_keeps_the_part_inside_the_square() {
        let t = [
            DVec2::new(-2.0, -0.5),
            DVec2::new(2.0, -0.5),
            DVec2::new(0.0, 2.0),
        ];
        let p = clip_to_square(&t, 1.0);
        assert!(p.len() >= 4);
        assert!(p
            .iter()
            .all(|q| q.x.abs() <= 1.0 + 1e-12 && q.y.abs() <= 1.0 + 1e-12));
        assert!(clip_to_square(&t.map(|q| q + DVec2::splat(10.0)), 1.0).is_empty());
        assert_eq!(
            segment_in_square(DVec2::new(-2.0, 0.0), DVec2::new(2.0, 0.0), 1.0),
            Some((0.25, 0.75))
        );
        assert_eq!(
            segment_in_square(DVec2::new(-2.0, 3.0), DVec2::new(2.0, 3.0), 1.0),
            None
        );
    }
}

mod geometry_unity {
    #[allow(unused_imports)]
    use glam::{Vec2, Vec3};
    use pigmentra_core::geometry::unity::*;

    #[test]
    #[allow(clippy::excessive_precision)] // 同梱の Mono が "R" で書いた値をそのまま
    fn single_precision_like_mono() {
        // 同梱の Mono で求めた値（0.1f × 0.2f + 0.3f を FMA に縮めない）
        let (x, y, z) = (0.1f32, 0.2f32, 0.3f32);
        assert_eq!((x * y + z).to_bits(), 0x3ea3d70b);
        assert_eq!(normalized(Vec3::new(x, y, z)).x, 0.2672612);
        assert_eq!(smooth_step(0.0, 1.0, x), 0.028);
        let mut b = Bounds::point(Vec3::new(x, y, z));
        b.encapsulate_point(Vec3::new(1.1, -2.3, 0.7));
        assert_eq!(b.min(), Vec3::new(0.100000024, -2.3, 0.3));
        assert_eq!(b.max(), Vec3::new(1.1, 0.200000048, 0.7));
        let r = Ray::new(Vec3::new(x, y, z), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(r.direction(), Vec3::new(0.267261237, 0.5345225, 0.8017837));
        assert_eq!(r.point(2.0), Vec3::new(0.6345225, 1.269045, 1.90356731));
    }

    #[test]
    fn sqr_distance_is_zero_inside_and_squared_outside() {
        let b = Bounds::new(Vec3::ZERO, Vec3::splat(2.0));
        assert_eq!(b.sqr_distance(Vec3::new(0.5, -0.5, 1.0)), 0.0);
        assert_eq!(b.sqr_distance(Vec3::new(3.0, 0.0, 0.0)), 4.0);
        assert_eq!(b.sqr_distance(Vec3::new(2.0, -2.0, 0.0)), 2.0);
    }

    #[test]
    fn min_max_keep_the_first_on_ties_like_mathf() {
        assert_eq!(fmin(-0.0, 0.0).to_bits(), 0.0f32.to_bits());
        assert_eq!(fmax(0.0, -0.0).to_bits(), (-0.0f32).to_bits());
    }
}

mod geometry_uv_symmetry {
    use pigmentra_core::geometry::uv_symmetry::*;
    use pigmentra_core::{CanvasSymmetry, SymmetryMode};
    #[allow(unused_imports)]
    use {
        glam::{DMat3, DVec2, DVec3, Vec2, Vec3},
        pigmentra_core::error::CoreError,
        pigmentra_core::geometry::build::FastMap,
        pigmentra_core::geometry::dab::{DabRefusal, SurfaceDabResult, SurfacePixel},
        pigmentra_core::geometry::paint::{world_radius, SurfaceSymmetrySetup},
        pigmentra_core::geometry::symmetry::{
            find_copy, CopyHit, MirrorOutcome, MirrorPlane, RadialSymmetry,
        },
        pigmentra_core::geometry::uv_grid::UvGrid,
        pigmentra_core::geometry::{SurfaceHit, SurfaceTriangle},
        pigmentra_core::symmetry::SymmetryTransform,
        std::collections::{HashMap, VecDeque},
        std::sync::atomic::{AtomicU64, Ordering},
        std::sync::{Arc, Mutex},
    };

    fn pixel(x: i32, y: i32, coverage: f32) -> SurfacePixel {
        SurfacePixel {
            x,
            y,
            coverage,
            triangle: Some(0),
            position: Vec3::new(x as f32, y as f32, 0.0),
        }
    }

    fn dab(pixels: Vec<SurfacePixel>) -> SurfaceDabResult {
        SurfaceDabResult {
            pixels,
            ..SurfaceDabResult::default()
        }
    }

    #[test]
    fn a_vertical_mirror_with_the_axis_on_a_pixel_border_copies_coverage_exactly() {
        let s = CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(8.0, 8.0), 2).unwrap();
        let out = copy_by_canvas(
            dab(vec![pixel(2, 3, 0.25), pixel(3, 3, 0.75)]),
            &s.transforms().unwrap(),
            16,
            16,
        );
        let got: Vec<(i32, i32, f32, bool)> = out
            .pixels
            .iter()
            .map(|p| (p.x, p.y, p.coverage, p.triangle.is_some()))
            .collect();
        assert_eq!(
            got,
            vec![
                (2, 3, 0.25, true),
                (3, 3, 0.75, true),
                (12, 3, 0.75, false),
                (13, 3, 0.25, false)
            ]
        );
        // 写しの画素の点は、元の画素の点（ステンシルを同じ所で読む）
        assert_eq!(out.pixels[2].position, Vec3::new(3.0, 3.0, 0.0));
    }

    #[test]
    fn a_diagonal_mirror_through_a_pixel_corner_copies_coverage_exactly_and_an_oblique_one_leaves_no_holes(
    ) {
        // 45 度の鏡（中心 (8, 8) を通る y = x）: 画素 (x, y) は (y, x) へ写る。軸が画素の角を通るので、覆いはそのまま写る
        let s = CanvasSymmetry::lines(DVec2::new(8.0, 8.0), 2, 45.0).unwrap();
        let out = copy_by_canvas(
            dab(vec![pixel(2, 3, 0.25), pixel(3, 3, 0.75)]),
            &s.transforms().unwrap(),
            16,
            16,
        );
        let mut got: Vec<(i32, i32, f32)> =
            out.pixels.iter().map(|p| (p.x, p.y, p.coverage)).collect();
        got.sort_by_key(|p| (p.1, p.0));
        assert_eq!(
            got,
            vec![(3, 2, 0.25), (2, 3, 0.25), (3, 3, 0.75)],
            "(2,3) の写しは (3,2)、軸の上の (3,3) は自分自身"
        );
        // 30 度の鏡: 中を満たした円板の写しにも穴が無い
        let s = CanvasSymmetry::lines(DVec2::new(64.0, 64.0), 2, 30.0).unwrap();
        let mut disc = Vec::new();
        for y in 70..90 {
            for x in 90..110 {
                let (dx, dy) = (x as f64 + 0.5 - 100.0, y as f64 + 0.5 - 80.0);
                if dx * dx + dy * dy <= 64.0 {
                    disc.push(pixel(x, y, 1.0));
                }
            }
        }
        let out = copy_by_canvas(dab(disc), &s.transforms().unwrap(), 128, 128);
        let (cx, cy) = s.transforms().unwrap()[1].map(100.0, 80.0);
        for y in 0..128 {
            for x in 0..128 {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                if dx * dx + dy * dy <= 36.0 {
                    let p = out
                        .pixels
                        .iter()
                        .find(|p| (p.x, p.y) == (x, y))
                        .unwrap_or_else(|| panic!("写しの中の画素 ({x}, {y}) が抜けた"));
                    assert!(p.coverage > 0.99, "{p:?}");
                }
            }
        }
    }

    /// 覆いが同じ画素に重なる写しは先に置いた物が残る（`position` が変わる）ので、写しの並びが今の「両方」と違う線対称 4 本（0 度）をそのまま使うと、
    /// ステンシルを読む位置が変わりうる。対称定規は、今と同じ写しになる向きでは今のモードを返すので、並びまで同じになる。
    #[test]
    fn a_four_line_ruler_orders_its_copies_like_the_old_both_so_tied_pixels_keep_the_same_position()
    {
        use pigmentra_core::{Ruler, RulerId, RulerKind};
        let center = DVec2::new(8.0, 8.0);
        let mut ruler = Ruler::canvas(RulerId(1), RulerKind::Symmetry, center, center + DVec2::X);
        ruler.lines = 4;
        let from_ruler = ruler.canvas_symmetry().unwrap();
        let both = CanvasSymmetry::new(SymmetryMode::Both, center, 2).unwrap();
        let lines = CanvasSymmetry::lines(center, 4, 0.0).unwrap();
        // (3, 5) の縦の写しと (12, 10) の横の写しは、どちらも (12, 5) に同じ覆いで重なる
        let source = || vec![pixel(3, 5, 1.0), pixel(12, 10, 1.0)];
        let run = |s: &CanvasSymmetry| {
            let out = copy_by_canvas(dab(source()), &s.transforms().unwrap(), 16, 16);
            out.pixels
                .iter()
                .map(|p| (p.x, p.y, p.coverage, p.position.to_array()))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(&from_ruler), run(&both), "今の「両方」と位置まで同じ");
        let at = |v: &[(i32, i32, f32, [f32; 3])]| {
            v.iter()
                .find(|p| (p.0, p.1) == (12, 5))
                .map(|p| p.3)
                .unwrap()
        };
        assert_eq!(at(&run(&both)), [3.0, 5.0, 0.0], "縦の写しが先に残る");
        // 線対称そのものは写しの集合は同じでも、並びが違うので重なりの勝ちが変わる
        assert_ne!(at(&run(&lines)), at(&run(&both)));
    }

    #[test]
    fn overlapping_copies_keep_the_larger_coverage_and_rotations_have_no_holes() {
        // 中心の上の画素は、写しと重なって大きい方
        let s = CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(4.0, 4.0), 2).unwrap();
        let out = copy_by_canvas(
            dab(vec![pixel(3, 1, 0.5), pixel(4, 1, 0.9)]),
            &s.transforms().unwrap(),
            8,
            8,
        );
        let got: Vec<(i32, f32)> = out.pixels.iter().map(|p| (p.x, p.coverage)).collect();
        assert_eq!(got, vec![(3, 0.9), (4, 0.9)]);
        // 30° 回す放射状: 中を満たした円板の写しにも穴が無い
        let r = CanvasSymmetry::new(SymmetryMode::Radial, DVec2::new(64.0, 64.0), 12).unwrap();
        let mut disc = Vec::new();
        for y in 70..90 {
            for x in 90..110 {
                let (dx, dy) = (x as f64 + 0.5 - 100.0, y as f64 + 0.5 - 80.0);
                if dx * dx + dy * dy <= 64.0 {
                    disc.push(pixel(x, y, 1.0));
                }
            }
        }
        let n = disc.len();
        let out = copy_by_canvas(dab(disc), &r.transforms().unwrap(), 128, 128);
        let t = r.transforms().unwrap()[1];
        let (cx, cy) = t.map(100.0, 80.0);
        for y in 0..128 {
            for x in 0..128 {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                if dx * dx + dy * dy <= 36.0 {
                    let p = out
                        .pixels
                        .iter()
                        .find(|p| (p.x, p.y) == (x, y))
                        .unwrap_or_else(|| panic!("写しの中の画素 ({x}, {y}) が抜けた"));
                    assert!(p.coverage > 0.99, "{:?}", p);
                }
            }
        }
        assert!(out.pixels.len() > n * 11, "{} {}", out.pixels.len(), n);
    }

    #[test]
    fn too_many_candidates_refuse_the_dab() {
        let s = CanvasSymmetry::new(SymmetryMode::Radial, DVec2::new(2048.0, 2048.0), 16).unwrap();
        let pixels: Vec<SurfacePixel> = (0..400 * 1100)
            .map(|i| pixel(1500 + i % 1100, 1900 + i / 1100, 1.0))
            .collect();
        let out = copy_by_canvas(dab(pixels), &s.transforms().unwrap(), 4096, 4096);
        assert_eq!(out.refusal, Some(DabRefusal::PixelBudget));
        assert!(out.pixels.is_empty());
    }

    #[test]
    fn a_copy_after_a_canvas_transform_maps_and_inverts() {
        let c = UvCopy::new(
            DVec2::new(10.0, 20.0),
            DVec2::new(50.0, 40.0),
            [-2.0, 0.5, 0.25, 1.5],
        )
        .unwrap();
        let s = CanvasSymmetry::new(SymmetryMode::Radial, DVec2::new(32.0, 32.0), 3).unwrap();
        let t = s.transforms().unwrap()[1];
        let both = c.then(&t);
        for (x, y) in [(10.0, 20.0), (13.5, 18.25), (-4.0, 7.0)] {
            let (mx, my) = c.map(x, y);
            let (ex, ey) = t.map(mx, my);
            let (gx, gy) = both.map(x, y);
            assert!((gx - ex).abs() < 1e-9 && (gy - ey).abs() < 1e-9);
            let (bx, by) = both.inverse(gx, gy);
            assert!((bx - x).abs() < 1e-9 && (by - y).abs() < 1e-9);
        }
        assert!(UvCopy::new(DVec2::ZERO, DVec2::ZERO, [1.0, 2.0, 2.0, 4.0]).is_none());
    }
}

mod look {
    use pigmentra_core::look::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::effects::ImageId,
        pigmentra_core::Reason,
        pigmentra_core::{Channel, CoreError},
        std::collections::BTreeMap,
        std::sync::Arc,
    };

    fn user(i: usize) -> Channel {
        Channel::from_index(i).unwrap()
    }

    #[test]
    fn default_is_standard_and_empty() {
        let look = MaterialLook::default();
        assert!(look.is_default());
        assert_eq!(look.kind, LookKind::Standard);
        assert_eq!(look.shader_name(), LILTOON_SHADER);
        assert!(look.validate().is_ok());
        assert_eq!(
            LookKind::from_key(LookKind::LilToon.key()),
            Some(LookKind::LilToon)
        );
        assert_eq!(LookKind::from_key("lilToonFur"), None);
    }

    #[test]
    fn values_read_with_defaults() {
        let mut look = MaterialLook::default();
        look.properties
            .insert("_ShadowBorder".into(), LookValue::Float(0.25));
        look.properties.insert(
            "_ShadowColor".into(),
            LookValue::Color([0.1, 0.2, 0.3, 1.0]),
        );
        look.properties
            .insert("_UseShadow".into(), LookValue::Int(1));
        assert_eq!(look.float("_ShadowBorder", 0.5), 0.25);
        assert_eq!(look.float("_ShadowBlur", 0.1), 0.1);
        assert_eq!(look.float("_UseShadow", 0.0), 1.0);
        assert_eq!(look.vec4("_ShadowColor", [1.0; 4]), [0.1, 0.2, 0.3, 1.0]);
        assert_eq!(look.vec4("_Missing", [1.0; 4]), [1.0; 4]);
    }

    #[test]
    fn channels_and_removing_a_channel() {
        let mut look = MaterialLook::default();
        look.textures
            .insert("_MainTex".into(), TextureSource::Channel(Channel::Color));
        look.textures.insert(
            "_ShadowStrengthMask".into(),
            TextureSource::Channel(user(7)),
        );
        look.textures.insert(
            "_ShadowBorderMask".into(),
            TextureSource::Packed([
                PlaneSource::Channel {
                    channel: user(6),
                    component: 0,
                },
                PlaneSource::Channel {
                    channel: user(7),
                    component: 0,
                },
                PlaneSource::One,
                PlaneSource::Zero,
            ]),
        );
        assert_eq!(look.channels(), vec![Channel::Color, user(6), user(7)]);
        let without = look.without_channel(user(7));
        assert!(!without.textures.contains_key("_ShadowStrengthMask"));
        assert_eq!(
            without.textures["_ShadowBorderMask"],
            TextureSource::Packed([
                PlaneSource::Channel {
                    channel: user(6),
                    component: 0
                },
                PlaneSource::One,
                PlaneSource::One,
                PlaneSource::Zero,
            ])
        );
        assert_eq!(without.channels(), vec![Channel::Color, user(6)]);
    }

    #[test]
    fn validation_refuses_bad_names_values_and_counts() {
        let ok = |f: &dyn Fn(&mut MaterialLook)| {
            let mut look = MaterialLook::default();
            f(&mut look);
            look.validate()
        };
        assert!(ok(&|l| {
            l.properties.insert("_A".into(), LookValue::Float(1.0));
        })
        .is_ok());
        assert!(ok(&|l| {
            l.properties.insert(String::new(), LookValue::Float(1.0));
        })
        .is_err());
        assert!(ok(&|l| {
            l.properties.insert("a\nb".into(), LookValue::Float(1.0));
        })
        .is_err());
        assert!(ok(&|l| {
            l.properties
                .insert("x".repeat(MAX_NAME + 1), LookValue::Float(1.0));
        })
        .is_err());
        assert!(ok(&|l| {
            l.properties.insert("_A".into(), LookValue::Float(f32::NAN));
        })
        .is_err());
        assert!(ok(&|l| {
            l.properties.insert(
                "_A".into(),
                LookValue::Color([0.0, f32::INFINITY, 0.0, 1.0]),
            );
        })
        .is_err());
        assert!(ok(&|l| {
            for i in 0..=MAX_PROPERTIES {
                l.properties.insert(format!("_P{i}"), LookValue::Int(0));
            }
        })
        .is_err());
        assert!(ok(&|l| {
            l.textures.insert(
                "_T".into(),
                TextureSource::Packed([
                    PlaneSource::Channel {
                        channel: Channel::Color,
                        component: 4,
                    },
                    PlaneSource::Zero,
                    PlaneSource::Zero,
                    PlaneSource::Zero,
                ]),
            );
        })
        .is_err());
        assert!(ok(&|l| {
            l.textures
                .insert("_T".into(), TextureSource::Image(ImageId(0)));
        })
        .is_err());
        assert!(ok(&|l| l.keywords = vec!["A".into(), "A".into()]).is_err());
        assert!(ok(&|l| l.keywords = vec!["A B".into()]).is_err());
        assert!(ok(&|l| l.shader = "Hidden/lilToonCutout".into()).is_ok());
        assert!(ok(&|l| l.shader = "\u{7}".into()).is_err());
    }
}

mod math_simd_lanes32 {
    use crate::math_simd::Rng;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use core::arch::x86_64::*;
    use pigmentra_core::math::simd::lanes32::*;
    #[allow(unused_imports)]
    use {};

    /// 2 つの値の組（8 bit の値・その割り算・乱数・端の値）の並び。
    fn operands() -> Vec<(f32, f32)> {
        let mut rng = Rng(32);
        let mut v = Vec::new();
        for a in (0..256).step_by(3) {
            for b in (0..256).step_by(5) {
                v.push((a as f32 / 255.0, b as f32 / 255.0));
                v.push((a as f32, b as f32 / 255.0));
            }
        }
        let edges = [
            0.0f32,
            -0.0,
            1.0,
            0.5,
            1e-30,
            f32::MIN_POSITIVE,
            1e-40,
            255.0,
            254.5,
            -1.0,
            f32::INFINITY,
            f32::NAN,
            // 前提（0〜255 の整数・0〜1）の外: 負の値、255 や 2³¹ を超える値、整数に丸めたとき端になる値、f32 の端、NaN の別の形
            f32::NEG_INFINITY,
            -255.0,
            256.0,
            65536.0,
            2_147_483_520.0,
            2_147_483_648.0,
            -2_147_483_648.0,
            -2_147_483_904.0,
            8_388_607.5,
            8_388_608.0,
            -8_388_607.5,
            f32::MAX,
            f32::MIN,
            -f32::MIN_POSITIVE,
            f32::from_bits(0xFFC0_0000),
            f32::from_bits(0x7FC0_5EED),
            f32::from_bits(0x7F80_0001),
        ];
        for &a in &edges {
            for &b in &edges {
                v.push((a, b));
            }
        }
        for _ in 0..20_000 {
            v.push((rng.unit() as f32 * 4.0 - 2.0, rng.unit() as f32 * 4.0 - 2.0));
        }
        v
    }

    /// 演算 1 つずつを、道（V）と 1 本のレーンで比べる（bit まで同じ。NaN は NaN どうし）。
    #[allow(clippy::needless_range_loop)]
    unsafe fn every_op_matches_the_scalar<V: Lanes32>() {
        let ops = operands();
        let same = |x: f32, y: f32| x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan());
        for chunk in ops.chunks(V::N) {
            if chunk.len() < V::N {
                break;
            }
            let a = V::from_fn(|k| chunk[k].0);
            let b = V::from_fn(|k| chunk[k].1);
            let pick = |m: V::M| V::select(m, V::splat(1.0), V::splat(0.0));
            let lanes: [(&str, V::F); 18] = [
                ("add", V::add(a, b)),
                ("sub", V::sub(a, b)),
                ("mul", V::mul(a, b)),
                ("div", V::div(a, b)),
                ("sqrt", V::sqrt(a)),
                ("min", V::min(a, b)),
                ("max", V::max(a, b)),
                ("floor", V::floor(a)),
                ("abs", V::abs(a)),
                ("neg", V::neg(a)),
                ("lt", pick(V::lt(a, b))),
                ("le", pick(V::le(a, b))),
                ("gt", pick(V::gt(a, b))),
                ("ge", pick(V::ge(a, b))),
                ("eq", pick(V::eq(a, b))),
                ("unit", V::unit(V::floor(V::abs(a)))),
                ("to_byte", to_byte32::<V>(a)),
                ("clamp01", clamp01_32::<V>(a)),
            ];
            for k in 0..V::N {
                let (x, y) = chunk[k];
                let s = |m: bool| if m { 1.0 } else { 0.0 };
                let want: [f32; 18] = [
                    Scalar1::add(x, y),
                    Scalar1::sub(x, y),
                    Scalar1::mul(x, y),
                    Scalar1::div(x, y),
                    Scalar1::sqrt(x),
                    Scalar1::min(x, y),
                    Scalar1::max(x, y),
                    Scalar1::floor(x),
                    Scalar1::abs(x),
                    Scalar1::neg(x),
                    s(Scalar1::lt(x, y)),
                    s(Scalar1::le(x, y)),
                    s(Scalar1::gt(x, y)),
                    s(Scalar1::ge(x, y)),
                    s(Scalar1::eq(x, y)),
                    Scalar1::unit(Scalar1::floor(Scalar1::abs(x))),
                    to_byte32::<Scalar1>(x),
                    clamp01_32::<Scalar1>(x),
                ];
                for (i, (name, got)) in lanes.iter().enumerate() {
                    let got = V::lane(*got, k);
                    assert!(same(got, want[i]), "{name}({x}, {y}): {got} != {}", want[i]);
                }
            }
        }
    }

    #[test]
    fn every_lane_op_matches_the_single_lane_on_every_level() {
        pigmentra_core::math::simd::on_each_level32!(every_op_matches_the_scalar);
    }

    unsafe fn pixels_round_trip<V: Lanes32>() {
        let mut rng = Rng(33);
        for _ in 0..2_000 {
            let bytes: Vec<u8> = (0..V::N * 4).map(|_| rng.byte()).collect();
            let mut out = vec![0u8; V::N * 4];
            V::store(&mut out, V::load(&bytes));
            assert_eq!(out, bytes);
            let px = [bytes[0], bytes[1], bytes[2], bytes[3]];
            let mut out = vec![0u8; V::N * 4];
            V::store(&mut out, V::splat_px(px));
            assert!(out.chunks_exact(4).all(|c| c == px));
        }
    }

    #[test]
    fn pixels_load_and_store_unchanged_on_every_level() {
        pigmentra_core::math::simd::on_each_level32!(pixels_round_trip);
    }
}

mod math {
    use pigmentra_core::math::*;

    #[test]
    fn unit_is_the_division() {
        for (i, u) in UNIT.iter().enumerate() {
            assert_eq!(u.to_bits(), (i as f64 / 255.0).to_bits());
        }
    }

    #[test]
    fn to_byte_rounds_half_up_and_clamps() {
        assert_eq!(to_byte(0.0), 0);
        assert_eq!(to_byte(-1.0), 0);
        assert_eq!(to_byte(f64::NAN), 0);
        assert_eq!(to_byte(1.0), 255);
        assert_eq!(to_byte(2.0), 255);
        assert_eq!(to_byte(f64::INFINITY), 255);
        assert_eq!(to_byte(f64::NEG_INFINITY), 0);
        assert_eq!(to_byte(0.5), 128); // 127.5 + 0.5 = 128
        for (i, u) in UNIT.iter().enumerate() {
            assert_eq!(to_byte(*u) as usize, i);
        }
    }
}

mod mesh_maps_plan {
    //! `MeshBakePlan`（別の実行場所へ渡す入口）の試験。GPU が無くても回る: 実行場所が読む平らな配列が、CPU の BVH・曲率と同じ値・並びで
    //! あること、CPU の行ごとの計算を通した結果が `bake` と全バイト一致すること、`finish` が合わない画素を断ることを確かめる。
    use pigmentra_core::mesh_maps::plan::*;
    use pigmentra_core::mesh_maps::{
        bake, bake::cpu_rows, bvh::MeshRayBvh, curvature::Curvature, MeshBakeAttributes,
    };
    #[allow(unused_imports)]
    use {
        pigmentra_core::mesh_maps::{
            bake::{finish, prepare, Control, Prep, Prepared},
            bvh::FlatBvh,
            check,
            curvature::FlatCurvature,
            ids::IdTable,
            rays::MeshRayScene,
            MeshBakeBudget, MeshBakeInput, MeshBakeRaw, MeshBakeReport, MeshBakeResult,
            MeshBakeSettings, MeshBakeStatus, MeshMapError, MeshMapKind, Result,
        },
        pigmentra_core::Reason,
        std::{sync::atomic::AtomicBool, time::Instant},
    };

    fn hash(mut x: u32) -> u32 {
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^ (x >> 16)
    }
    fn unit(seed: u32) -> f32 {
        (hash(seed) >> 8) as f32 / 16_777_216.0
    }

    /// 6 面の分割立方体（頂点法線つき）。UV は 3×2 の格子に面ごとのアイランドで、テクセルの中心が対角線に乗らないようにずらす。
    /// `bulge` は球に近づける割合、`noise` は頂点ごとの凹凸（同じ位置の頂点は同じ凹凸）。
    fn cube(divisions: usize, bulge: f32, noise: f32, seed: u32) -> MeshBakeInput {
        let triangles = 12 * divisions * divisions;
        let (mut corners, mut uvs, mut slots) = (
            vec![0f32; triangles * 9],
            vec![0f32; triangles * 6],
            vec![0; triangles],
        );
        let mut at = 0;
        for face in 0..6 {
            for y in 0..divisions {
                for x in 0..divisions {
                    let axis = face / 2;
                    let sign = if face % 2 == 0 { 1. } else { -1. };
                    for v in [0, 1, 2, 0, 2, 3] {
                        let u = (x + usize::from(v != 0 && v != 3)) as f32 / divisions as f32;
                        let w = (y + usize::from(v >= 2)) as f32 / divisions as f32;
                        let mut p = [0f32; 3];
                        p[axis] = sign;
                        p[(axis + 1) % 3] = u * 2. - 1.;
                        p[(axis + 2) % 3] = (w * 2. - 1.) * sign;
                        let key = ((p[0] * 1024.) as i32 as u32)
                            ^ ((p[1] * 1024.) as i32 as u32).wrapping_mul(7919)
                            ^ ((p[2] * 1024.) as i32 as u32).wrapping_mul(104_729)
                            ^ seed;
                        let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                        let r = 1. - bulge + bulge / len + noise * (unit(key) - 0.5);
                        corners[at * 3..at * 3 + 3].copy_from_slice(&[
                            p[0] * r,
                            p[1] * r,
                            p[2] * r,
                        ]);
                        let (su, sv) = ((face as f32 % 3. + u) / 3., ((face / 3) as f32 + w) / 2.);
                        uvs[at * 2] = su * 0.9731 + 0.0127;
                        uvs[at * 2 + 1] = sv * 0.9731 + 0.0127;
                        slots[at / 3] = face as i32;
                        at += 1;
                    }
                }
            }
        }
        let mut normals = vec![0f32; triangles * 9];
        for i in 0..triangles * 3 {
            let p = &corners[i * 3..i * 3 + 3];
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-9);
            normals[i * 3..i * 3 + 3].copy_from_slice(&[p[0] / l, p[1] / l, p[2] / l]);
        }
        MeshBakeInput::new(
            corners,
            uvs,
            slots,
            MeshBakeAttributes {
                normals: Some(normals),
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn settings(maps: &[MeshMapKind]) -> MeshBakeSettings {
        MeshBakeSettings {
            width: 40,
            height: 36,
            target_slot: -1,
            padding: 4,
            antialiasing: 2,
            maps: maps.to_vec(),
            ao_samples: 8,
            thickness_samples: 8,
            curvature_radius: 0.15,
            reference_frontal: 0.1,
            reference_rear: 0.1,
            ..Default::default()
        }
    }

    fn ready<'a>(
        input: &'a MeshBakeInput,
        s: &'a MeshBakeSettings,
        reference: Option<&'a MeshBakeInput>,
    ) -> MeshBakePlan<'a> {
        match MeshBakePlan::prepare(
            input,
            s,
            &MeshBakeBudget::default(),
            None,
            reference,
            &mut |_, _| true,
        )
        .unwrap()
        {
            MeshBakePlanOutcome::Ready(plan) => plan,
            MeshBakePlanOutcome::Stopped(_) => panic!("止まらないはず"),
        }
    }
    /// 準備のあと、CPU の行ごとの計算（`bake` が使うもの）で焼いた画素。
    fn cpu_raw(plan: &mut MeshBakePlan<'_>) -> MeshBakeRaw {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(plan.prep.threads)
            .build()
            .unwrap();
        match cpu_rows(&mut plan.prep, &plan.control, &pool, &mut |_, _| true) {
            Ok(raw) => raw,
            Err(_) => panic!("止まらないはず"),
        }
    }

    fn same_result(a: &MeshBakeResult, b: &MeshBakeResult) {
        assert_eq!(a.status, b.status);
        assert_eq!(a.maps.len(), b.maps.len());
        for (x, y) in a.maps.iter().zip(&b.maps) {
            assert_eq!(x.provenance(), y.provenance());
            assert!(x.data() == y.data(), "{:?} の値", x.kind());
            assert!(x.coverage() == y.coverage(), "{:?} の覆い", x.kind());
        }
        let (r, q) = (&a.report, &b.report);
        assert_eq!(
            (r.rays, r.projected_samples, r.missed_samples),
            (q.rays, q.projected_samples, q.missed_samples)
        );
        assert_eq!(
            (
                r.covered_texels,
                r.overlap_texels,
                r.padded_texels,
                r.empty_texels
            ),
            (
                q.covered_texels,
                q.overlap_texels,
                q.padded_texels,
                q.empty_texels
            )
        );
    }

    #[test]
    fn a_plan_finished_from_the_cpu_rows_is_the_same_as_bake_byte_for_byte() {
        let low = cube(4, 0.6, 0.04, 21);
        let high = cube(10, 0.6, 0.05, 23);
        for (reference, label) in [(None, "自己ベイク"), (Some(&high), "高ポリからの投影")]
        {
            let s = settings(&MeshMapKind::ALL);
            let expect = bake(
                &low,
                &s,
                &MeshBakeBudget::default(),
                None,
                reference,
                |_, _| true,
            )
            .unwrap();
            let mut plan = ready(&low, &s, reference);
            let raw = cpu_raw(&mut plan);
            assert_eq!(raw.outputs.len(), s.maps.len());
            let got = plan.finish(raw, &mut |_, _| true).unwrap();
            assert_eq!(got.status, MeshBakeStatus::Completed, "{label}");
            same_result(&expect, &got);
        }
    }

    #[test]
    fn finish_refuses_pixels_that_do_not_match_the_settings() {
        let low = cube(3, 0.6, 0.04, 5);
        let s = settings(&[MeshMapKind::WorldNormal, MeshMapKind::Opacity]);
        let texels = 40 * 36;
        let refusal = "焼いた画素の長さまたは由来が設定と合いません";
        type Spoil = fn(&mut MeshBakeRaw);
        let broken: [(&str, Spoil); 6] = [
            ("覆いが短い", |r| {
                r.coverage.pop();
            }),
            ("覆いが長い", |r| r.coverage.push(0)),
            ("覆いが 3（0〜2 の外）", |r| r.coverage[7] = 3),
            ("マップが足りない", |r| {
                r.outputs.pop();
            }),
            ("マップが多い", |r| r.outputs.push(vec![0; 40 * 36])),
            ("チャンネルが足りない", |r| {
                r.outputs[0].pop();
            }),
        ];
        for (what, spoil) in broken {
            let mut plan = ready(&low, &s, None);
            let mut raw = cpu_raw(&mut plan);
            spoil(&mut raw);
            let error = plan
                .finish(raw, &mut |_, _| true)
                .err()
                .unwrap_or_else(|| panic!("{what}: 断るはず"));
            assert_eq!(error.to_string(), refusal, "{what}");
        }
        // 合っていれば通る（上の拒否が、ほかの理由でないことの対）
        let mut plan = ready(&low, &s, None);
        let raw = cpu_raw(&mut plan);
        assert_eq!(raw.coverage.len(), texels);
        assert!(plan.finish(raw, &mut |_, _| true).is_ok());
    }

    /// 平らな BVH が CPU の BVH（`visit`）と同じ節・面の並びと値であること。
    fn assert_flat_bvh_matches(flat: &FlatBvh, cpu: &MeshRayBvh) {
        let mut nodes = 0;
        cpu.visit(
            |bounds, first, count| {
                assert_eq!(
                    &flat.bounds[nodes * 6..nodes * 6 + 6],
                    &bounds,
                    "節 {nodes}"
                );
                assert_eq!(
                    (flat.first[nodes] as usize, flat.count[nodes] as usize),
                    (first, count)
                );
                nodes += 1;
            },
            |_, _| {},
        );
        let mut triangles = 0;
        cpu.visit(
            |_, _, _| {},
            |original, values| {
                assert_eq!(
                    &flat.tris[triangles * 10..triangles * 10 + 10],
                    &values,
                    "面 {triangles}"
                );
                assert_eq!(flat.original[triangles] as usize, original);
                triangles += 1;
            },
        );
        assert_eq!(
            (flat.node_count(), flat.triangle_count()),
            (nodes, triangles)
        );
        assert!(nodes > 1 && triangles > 10, "自明でない BVH");
        assert_eq!(flat.bounds.len(), nodes * 6);
        assert_eq!(flat.tris.len(), triangles * 10);
    }

    /// 平らな曲率の評価（`Curvature::evaluate` と同じ式を、平らな配列の上で。セルは昇順の表を二分探索で引く）。
    fn evaluate_flat(f: &FlatCurvature, p: [f64; 3], component: u32) -> f64 {
        if f.cells.is_empty() {
            return 0.;
        }
        let reach = 1.5 * f.radius;
        let r2 = f.radius * f.radius;
        let inv = 1. / r2;
        let lo: [i64; 3] =
            std::array::from_fn(|a| (((p[a] - reach - f.min[a]) / f.cell).floor() as i64).max(0));
        let hi: [i64; 3] =
            std::array::from_fn(|a| ((p[a] + reach - f.min[a]) / f.cell).floor() as i64);
        let mut sum = 0.;
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    let key = [x as u32, y as u32, z as u32];
                    let Ok(at) = f.cells.binary_search_by_key(&key, |c| [c[0], c[1], c[2]]) else {
                        continue;
                    };
                    let (start, n) = (f.cells[at][3] as usize, f.cells[at][4] as usize);
                    for s in start..start + n {
                        if f.segment_component[s] != component {
                            continue;
                        }
                        let g = &f.segments[s * 7..s * 7 + 7];
                        let a = [f64::from(g[0]), f64::from(g[1]), f64::from(g[2])];
                        let b = [f64::from(g[3]), f64::from(g[4]), f64::from(g[5])];
                        let phi = f64::from(g[6]);
                        let m = [a[0] - p[0], a[1] - p[1], a[2] - p[2]];
                        let e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                        let dot =
                            |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
                        let (ee, me, mm) = (dot(e, e), dot(m, e), dot(m, m));
                        if ee <= 0. {
                            continue;
                        }
                        let disc = me * me - ee * (mm - r2);
                        if disc <= 0. {
                            continue;
                        }
                        let root = disc.sqrt();
                        let t0 = ((-me - root) / ee).max(0.);
                        let t1 = ((-me + root) / ee).min(1.);
                        if t1 <= t0 {
                            continue;
                        }
                        let (qa, qb, qc) = (1. - mm * inv, -2. * me * inv, -ee * inv);
                        let anti = |t: f64| {
                            let (t2, t3) = (t * t, t * t * t);
                            qa * qa * t
                                + qa * qb * t2
                                + (qb * qb + 2. * qa * qc) * t3 / 3.
                                + qb * qc * t2 * t2 / 2.
                                + qc * qc * t3 * t2 / 5.
                        };
                        sum += phi * (anti(t1) - anti(t0)) * ee.sqrt();
                    }
                }
            }
        }
        sum / f.norm
    }

    fn assert_flat_curvature_matches(
        flat: &FlatCurvature,
        cpu: &Curvature,
        min: [f64; 3],
        max: [f64; 3],
    ) {
        assert!(flat.segments.len() == cpu.segment_count() * 7 && !flat.segments.is_empty());
        assert_eq!(flat.segment_component.len(), cpu.segment_count());
        assert_eq!(flat.components.len(), cpu.components.len());
        assert!(
            flat.cells.windows(2).all(|w| w[0][..3] < w[1][..3]),
            "セルは (x, y, z) の昇順で重複がない"
        );
        // 全部のセルの本数の合計 = 線分の数（どの線分もどれかのセルに入っている）
        assert_eq!(
            flat.cells.iter().map(|c| c[4] as usize).sum::<usize>(),
            cpu.segment_count()
        );
        // 評価: 面の上・外・最小の角の手前（lo が 0 に切り上がる）の点で、CPU の評価と同じ
        let span = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
        let mut worst = 0f64;
        let mut nonzero = 0;
        for i in 0..400u32 {
            let r = |k: u32| f64::from(unit(i * 3 + k));
            let p = [
                min[0] - 0.3 * span[0] + 1.6 * span[0] * r(0),
                min[1] - 0.3 * span[1] + 1.6 * span[1] * r(1),
                min[2] - 0.3 * span[2] + 1.6 * span[2] * r(2),
            ];
            for component in [
                flat.components[0],
                flat.components[flat.components.len() / 2],
                987_654,
            ] {
                let a = cpu.evaluate(p, component as usize);
                let b = evaluate_flat(flat, p, component);
                worst = worst.max((a - b).abs());
                nonzero += usize::from(a.abs() > 1e-3);
            }
        }
        assert!(worst < 1e-4, "CPU の評価との最大差 {worst}");
        assert!(nonzero > 50, "評価が 0 ばかりでない（{nonzero}）");
    }

    #[test]
    fn the_scene_arrays_are_one_entry_per_receiver_and_the_flat_structures_match_the_cpu() {
        let low = cube(4, 0.6, 0.04, 21);
        let high = cube(9, 0.6, 0.05, 23);
        let s = settings(&MeshMapKind::ALL);
        let plan = ready(&low, &s, Some(&high));
        let scene = plan.scene();
        let n = scene.receivers.len();
        assert!(n > 50);
        assert!(
            scene.receivers.windows(2).all(|w| w[0] < w[1]) && scene.receivers[n - 1] < 192,
            "受け手は元の三角形の番号の昇順"
        );
        assert_eq!((scene.width, scene.height, scene.antialiasing), (40, 36, 2));
        assert_eq!(scene.maps, s.maps);
        assert_eq!(scene.corners.len(), n * 9);
        assert_eq!(scene.normals.as_ref().map(Vec::len), Some(n * 9));
        assert_eq!(scene.face.len(), n * 3);
        assert_eq!(scene.raster_affine.len(), n * 6);
        assert_eq!(scene.raster_bounds.len(), n * 4);
        assert_eq!(scene.frames.as_ref().map(Vec::len), Some(n * 27));
        assert_eq!(scene.low_component.len(), n);
        // 受け手の角・面の法線は、元の三角形の番号で引いた値
        for (r, &t) in scene.receivers.iter().enumerate() {
            let t = t as usize;
            assert_eq!(
                scene.corners[r * 9..r * 9 + 9],
                low.corners[t * 9..t * 9 + 9]
            );
            assert_eq!(
                scene.normals.as_ref().unwrap()[r * 9..r * 9 + 9],
                low.normals.as_ref().unwrap()[t * 9..t * 9 + 9]
            );
        }
        assert_eq!((scene.rays.ao.len(), scene.rays.thickness.len()), (8, 8));
        assert!(scene.rays.want_ao && scene.rays.want_thickness);
        let projection = scene.projection.as_ref().expect("高ポリを渡した");
        assert_eq!(projection.cage.len(), n * 9);
        assert_eq!(projection.target.len(), n);
        assert!(projection.groups.is_empty() && !projection.by_name);
        assert_eq!(projection.high_face.len(), 3 * high.triangle_count());
        assert_eq!(projection.high_corners.len(), 9 * high.triangle_count());
        let ids = scene.ids.as_ref().expect("ID のマップがある");
        assert_eq!((ids.low.len(), ids.manual.len()), (n, n));
        assert_eq!(ids.high.len(), high.triangle_count());
        assert!(ids.manual.iter().all(|m| *m == SCENE_NONE));

        // 平らな BVH・曲率は CPU のものと同じ値・並び
        assert_flat_bvh_matches(
            scene.low_bvh.as_ref().expect("レイのマップがある"),
            &plan.prep.low_bvh,
        );
        assert_flat_bvh_matches(&projection.bvh, plan.prep.high_bvh.as_ref().unwrap());
        let curvature = scene.curvature.as_ref().expect("曲率のマップがある");
        assert_flat_curvature_matches(
            curvature,
            plan.prep.curvature.as_ref().unwrap(),
            low.min,
            low.max,
        );
        assert_flat_curvature_matches(
            projection.curvature.as_ref().expect("高ポリの曲率"),
            plan.prep.high_curvature.as_ref().unwrap(),
            high.min,
            high.max,
        );
        // 受け手ごとの連結成分は、三角形ごとの成分を受け手の並びで引いたもの
        for (r, &t) in scene.receivers.iter().enumerate() {
            assert_eq!(scene.low_component[r], curvature.components[t as usize]);
        }
    }

    #[test]
    fn the_scene_leaves_out_what_the_maps_do_not_need() {
        let low = cube(3, 0.6, 0.04, 5);
        let s = settings(&[MeshMapKind::WorldNormal, MeshMapKind::Position]);
        let plan = ready(&low, &s, None);
        let scene = plan.scene();
        assert!(scene.low_bvh.is_none() && scene.curvature.is_none());
        assert!(scene.frames.is_none() && scene.ids.is_none() && scene.projection.is_none());
        assert!(scene.low_component.is_empty());
    }

    #[test]
    fn flattening_drops_cells_with_a_negative_index_that_no_evaluation_can_reach() {
        let low = cube(4, 0.6, 0.04, 21);
        let s = settings(&[MeshMapKind::Curvature]);
        let mut plan = ready(&low, &s, None);
        let cpu = plan.prep.curvature.as_mut().unwrap();
        let before = cpu.flatten().cells.len();
        // 最小の角の手前（番号 -1）に余計なセルを足す。評価は 0 以上の番号しか引かないので、落としても結果は変わらない
        cpu.add_cell_for_test([-1, 0, 0]);
        let flat = cpu.flatten();
        assert_eq!(flat.cells.len(), before, "負の番号のセルは落ちる");
        assert!(flat.cells.windows(2).all(|w| w[0][..3] < w[1][..3]));
        let (min, max) = (low.min, low.max);
        assert_flat_curvature_matches(&flat, plan.prep.curvature.as_ref().unwrap(), min, max);
    }
}

mod near_color {
    use pigmentra_core::near_color::*;
    #[allow(unused_imports)]
    use pigmentra_core::Rgba8;

    #[test]
    fn alpha_is_an_independent_limit() {
        let clear = Rgba8::TRANSPARENT;
        assert!(!similar(
            clear,
            Rgba8::new(255, 255, 255, 20),
            26,
            ColorDistance::Rgb
        ));
        assert!(similar(
            clear,
            Rgba8::new(0, 0, 0, 26),
            26,
            ColorDistance::Rgb
        ));
        assert!(!similar(
            clear,
            Rgba8::new(0, 0, 0, 27),
            26,
            ColorDistance::Rgb
        ));
    }

    #[test]
    fn perceptual_weights_green_more_than_blue() {
        let base = Rgba8::new(100, 100, 100, 255);
        let green = Rgba8::new(100, 140, 100, 255);
        let blue = Rgba8::new(100, 100, 140, 255);
        assert!(!similar(base, green, 25, ColorDistance::Perceptual));
        assert!(similar(base, blue, 25, ColorDistance::Perceptual));
    }
}

mod normal_output {
    //! Normal のチャンネルの出力の行の核が、画素ごとの式と同じバイトを出すことの試験。道ごと（スカラー・SSE4.1・AVX2・NEON）に比べる。

    use crate::math_simd::Rng;
    use pigmentra_core::math::simd::forced;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neon;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2, Sse41};
    use pigmentra_core::normal::output::*;
    use pigmentra_core::normal::{
        output_pixel, row, HeightEdgeMode, NormalSettings, NormalYDirection,
    };
    #[allow(unused_imports)]
    use {
        pigmentra_core::math::simd::{self, to_byte, Lanes, Level},
        pigmentra_core::normal::{height_of, DEGENERATE_LENGTH_SQUARED},
    };

    const LENGTHS: [usize; 11] = [0, 1, 2, 3, 4, 5, 7, 8, 9, 31, 100];

    /// 法線の画素: 乱数に、平ら・真逆・ゼロベクトル（長さの境）・軸を混ぜる。アルファは 0・255・小さい値・乱数。
    fn pixels(rng: &mut Rng, count: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(count * 4);
        for _ in 0..count {
            let rgb: [u8; 3] = match rng.next() % 10 {
                0 => [128, 128, 255],
                1 => [128, 128, 0],
                2 => [0, 0, 0],
                3 => [255, 255, 255],
                4 => [127, 127, 127],
                5 => [128, 128, 128],
                _ => [rng.byte(), rng.byte(), rng.byte()],
            };
            let a = match rng.next() & 7 {
                0 | 1 => 0,
                2 | 3 => 255,
                4 => 1,
                _ => rng.byte(),
            };
            v.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
        }
        v
    }

    /// 高さ（0〜1）: 端・段・乱数。
    fn heights(rng: &mut Rng, count: usize) -> Vec<f64> {
        (0..count)
            .map(|_| match rng.next() % 6 {
                0 => 0.0,
                1 => 1.0,
                2 => f64::from(rng.byte()) / 255.0,
                3 => height_of(rng.byte(), rng.byte()),
                _ => rng.unit(),
            })
            .collect()
    }

    #[test]
    fn output_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(63);
        for w in [1usize, 2, 3, 4, 5, 6, 7, 8, 9, 17, 33, 64] {
            for edges in [HeightEdgeMode::Clamp, HeightEdgeMode::Wrap] {
                for strength in [4.0, -4.0, 0.5, 256.0, 0.0] {
                    let settings =
                        NormalSettings::new(true, strength, edges, NormalYDirection::OpenGL)
                            .unwrap();
                    for (with_normal, with_heights) in
                        [(true, true), (true, false), (false, true), (false, false)]
                    {
                        let normal = pixels(&mut rng, w);
                        let hs = heights(&mut rng, 3 * w);
                        let n = with_normal.then_some(&normal[..]);
                        let h = with_heights.then_some(&hs[..]);
                        let mut want = vec![0u8; w * 4];
                        let wrap = edges == HeightEdgeMode::Wrap;
                        for x in 0..w {
                            output_pixel(x, n, h, w, wrap, strength, &mut want);
                        }
                        for level in forced::supported() {
                            let mut out = vec![0xEEu8; w * 4];
                            forced::with_level(level, || row(n, h, w, &settings, &mut out));
                            assert_eq!(
                                out, want,
                                "{level:?} w={w} {edges:?} strength={strength} normal={with_normal} heights={with_heights}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn heights_from_rgba_matches_height_of() {
        let mut rng = Rng(64);
        for &n in &LENGTHS {
            let src = pixels(&mut rng, n);
            let want: Vec<f64> = (0..n)
                .map(|x| height_of(src[x * 4], src[x * 4 + 3]))
                .collect();
            for level in forced::supported() {
                let mut out = vec![-1.0; n];
                heights_from_rgba(level, &src, &mut out);
                assert_eq!(
                    out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    "{level:?} n={n}"
                );
            }
        }
        // 取りうる (R, A) の全部
        let all: Vec<u8> = (0..=255u32)
            .flat_map(|r| (0..=255u32).flat_map(move |a| [r as u8, 0, 0, a as u8]))
            .collect();
        let want: Vec<f64> = (0..65536)
            .map(|x| height_of(all[x * 4], all[x * 4 + 3]))
            .collect();
        for level in forced::supported() {
            let mut out = vec![-1.0; 65536];
            heights_from_rgba(level, &all, &mut out);
            assert!(
                out.iter()
                    .zip(&want)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{level:?}"
            );
        }
    }
}

mod normal_rows {
    //! Normal チャンネルの合成の行の核が、画素ごとの式と同じバイトを出すことの試験。道ごと（スカラー・SSE4.1・AVX2・NEON）に比べる。
    #![allow(clippy::needless_range_loop)]

    use crate::math_simd::Rng;
    use pigmentra_core::math::simd::forced;
    #[cfg(target_arch = "aarch64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::Neonx4;
    #[cfg(target_arch = "x86_64")]
    #[allow(unused_imports)]
    use pigmentra_core::math::simd::{Avx2x8, Sse41x4};
    use pigmentra_core::math::UNIT;
    use pigmentra_core::normal::rows::*;
    use pigmentra_core::normal::{blend_unchecked, clip_onto, fade};
    #[allow(unused_imports)]
    use {
        pigmentra_core::blend::{simd_step, RowAmount},
        pigmentra_core::math::simd::{self, to_byte32 as to_byte, Lanes32, Level, Scalar1},
        pigmentra_core::normal::is_detail,
        pigmentra_core::types::{BlendMode, Rgba8},
    };

    const AMOUNTS: [f64; 8] = [
        1.0,
        0.7,
        0.5,
        1.0 / 255.0,
        1e-305,
        f64::from_bits(1),
        0.0,
        1.5,
    ];
    const LENGTHS: [usize; 11] = [0, 1, 2, 3, 4, 5, 7, 8, 9, 31, 100];
    const MODES: [BlendMode; 5] = [
        BlendMode::Normal,
        BlendMode::Overlay,
        BlendMode::Multiply,
        BlendMode::PassThrough,
        BlendMode::Hue,
    ];

    fn factor_table() -> [f64; 256] {
        let mut factor = [0.0; 256];
        for (h, f) in factor.iter_mut().enumerate() {
            *f = 1.0 - 0.8 * UNIT[h];
        }
        factor
    }

    /// 法線の画素: 乱数に、平ら・真逆・ゼロベクトル（長さの境）・軸を混ぜる。アルファは 0・255・小さい値・乱数。
    fn pixels(rng: &mut Rng, count: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(count * 4);
        for _ in 0..count {
            let rgb: [u8; 3] = match rng.next() % 10 {
                0 => [128, 128, 255],
                1 => [128, 128, 0],
                2 => [0, 0, 0],
                3 => [255, 255, 255],
                4 => [127, 127, 127],
                5 => [128, 128, 128],
                _ => [rng.byte(), rng.byte(), rng.byte()],
            };
            let a = match rng.next() & 7 {
                0 | 1 => 0,
                2 | 3 => 255,
                4 => 1,
                _ => rng.byte(),
            };
            v.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
        }
        v
    }

    #[test]
    fn normal_rows_match_the_pixel_formulas_on_every_level() {
        let mut rng = Rng(61);
        let factor = factor_table();
        for &mode in &MODES {
            for &n in &LENGTHS {
                for &amount in &AMOUNTS {
                    for step in [4usize, 0] {
                        let below = pixels(&mut rng, n);
                        let over = pixels(&mut rng, if step == 0 { 1 } else { n });
                        let mask = pixels(&mut rng, n);
                        for masked in [false, true] {
                            let a = RowAmount {
                                opacity: amount,
                                mask: masked.then_some((&mask[..], 4, &factor)),
                            };
                            let (mut want_b, mut want_c) = (below.clone(), below.clone());
                            for i in 0..n {
                                let d = Rgba8::from_slice(&below[i * 4..]);
                                let s = Rgba8::from_slice(&over[i * step..]);
                                want_b[i * 4..i * 4 + 4].copy_from_slice(
                                    &blend_unchecked(d, s, a.at(i), mode).to_array(),
                                );
                                want_c[i * 4..i * 4 + 4]
                                    .copy_from_slice(&clip_onto(d, s, a.at(i), mode).to_array());
                            }
                            for level in forced::supported() {
                                let mut res = below.clone();
                                blend_row_at(level, &mut res, &over, step, a, mode);
                                assert_eq!(
                                    res, want_b,
                                    "blend {level:?} {mode:?} n={n} amount={amount} step={step} masked={masked}"
                                );
                                let mut g = below.clone();
                                clip_row_at(level, &mut g, &over, step, a, mode);
                                assert_eq!(
                                    g, want_c,
                                    "clip {level:?} {mode:?} n={n} amount={amount} step={step} masked={masked}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn normal_fade_rows_match_the_pixel_formula_on_every_level() {
        let mut rng = Rng(62);
        let factor = factor_table();
        for &n in &LENGTHS {
            for &amount in &AMOUNTS {
                let below = pixels(&mut rng, n);
                let inner = pixels(&mut rng, n);
                let mask = pixels(&mut rng, n);
                for masked in [false, true] {
                    let a = RowAmount {
                        opacity: amount,
                        mask: masked.then_some((&mask[..], 4, &factor)),
                    };
                    let mut want = below.clone();
                    for i in 0..n {
                        let d = Rgba8::from_slice(&below[i * 4..]);
                        let s = Rgba8::from_slice(&inner[i * 4..]);
                        want[i * 4..i * 4 + 4].copy_from_slice(&fade(d, s, a.at(i)).to_array());
                    }
                    for level in forced::supported() {
                        let mut res = below.clone();
                        fade_row_at(level, &mut res, &inner, a);
                        assert_eq!(res, want, "{level:?} n={n} amount={amount} masked={masked}");
                    }
                }
            }
        }
    }

    // ───────── f64 の式との差（式を f32 にした変化の大きさ） ─────────

    /// f32 にする前の f64 の重ねの式（比べるためだけに残す）。
    fn blend_f64(below: Rgba8, over: Rgba8, opacity: f64, mode: BlendMode) -> Rgba8 {
        use pigmentra_core::math::to_byte;
        use pigmentra_core::normal::{decode, encode, rnm};
        let t = UNIT[over.a as usize] * opacity;
        let da = UNIT[below.a as usize];
        if t <= 0.0 {
            return below;
        }
        let b = decode(below);
        let s = decode(over);
        let c = if is_detail(mode) { rnm(b, s) } else { s };
        let wb = (1.0 - t) * da;
        let ws = (1.0 - da) * t;
        let wc = da * t;
        encode(
            wb * b.0 + ws * s.0 + wc * c.0,
            wb * b.1 + ws * s.1 + wc * c.1,
            wb * b.2 + ws * s.2 + wc * c.2,
            to_byte(t + da * (1.0 - t)),
        )
    }

    fn clip_f64(group: Rgba8, clipped: Rgba8, amount: f64, mode: BlendMode) -> Rgba8 {
        use pigmentra_core::normal::{decode, encode, rnm};
        let t = UNIT[clipped.a as usize] * amount;
        if t <= 0.0 || group.a == 0 {
            return group;
        }
        let g = decode(group);
        let s = decode(clipped);
        let c = if is_detail(mode) { rnm(g, s) } else { s };
        encode(
            (1.0 - t) * g.0 + t * c.0,
            (1.0 - t) * g.1 + t * c.1,
            (1.0 - t) * g.2 + t * c.2,
            group.a,
        )
    }

    fn fade_f64(backdrop: Rgba8, inner: Rgba8, amount: f64) -> Rgba8 {
        use pigmentra_core::math::to_byte;
        use pigmentra_core::normal::{decode, encode};
        if amount >= 1.0 {
            return inner;
        }
        if amount <= 0.0 {
            return backdrop;
        }
        let ba = UNIT[backdrop.a as usize] * (1.0 - amount);
        let ia = UNIT[inner.a as usize] * amount;
        let a = ba + ia;
        if a <= 0.0 {
            return Rgba8::TRANSPARENT;
        }
        let b = decode(backdrop);
        let i = decode(inner);
        encode(
            ba * b.0 + ia * i.0,
            ba * b.1 + ia * i.1,
            ba * b.2 + ia * i.2,
            to_byte(a),
        )
    }

    /// 1 回の重ね・クリッピング・フェードの、f64 の式との差。乱数の画素（平ら・真逆・軸を混ぜる）で、どれも 1 段以内。
    /// 違うバイトの割合は `--nocapture` で出す。
    #[test]
    fn one_composite_stays_within_one_step_of_the_f64_formula() {
        let mut rng = Rng(65);
        let n = 1 << 16;
        for (name, opacity) in [("1", 1.0), ("0.6", 0.6), ("0.35", 0.35), ("乱数", -1.0)] {
            for mode in [BlendMode::Normal, BlendMode::Overlay] {
                let (mut worst, mut differ, mut total) = (0u8, 0usize, 0usize);
                for _ in 0..4 {
                    let below = pixels(&mut rng, n);
                    let over = pixels(&mut rng, n);
                    for i in 0..n {
                        let d = Rgba8::from_slice(&below[i * 4..]);
                        let s = Rgba8::from_slice(&over[i * 4..]);
                        let amount = if opacity < 0.0 { rng.unit() } else { opacity };
                        let pairs = [
                            (
                                blend_unchecked(d, s, amount, mode),
                                blend_f64(d, s, amount, mode),
                            ),
                            (clip_onto(d, s, amount, mode), clip_f64(d, s, amount, mode)),
                            (fade(d, s, amount), fade_f64(d, s, amount)),
                        ];
                        for (got, want) in pairs {
                            for (a, b) in got.to_array().into_iter().zip(want.to_array()) {
                                let diff = a.abs_diff(b);
                                worst = worst.max(diff);
                                differ += usize::from(diff != 0);
                                total += 1;
                            }
                        }
                    }
                }
                println!(
                    "{mode:?} 量 {name}: 最大 {worst} 段・違うバイト {differ} / {total}（{:.4}%）",
                    differ as f64 * 100.0 / total as f64
                );
                assert!(worst <= 1, "{mode:?} 量 {name}: 最大 {worst} 段");
            }
        }
    }
}

mod normal {
    use pigmentra_core::normal::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        pigmentra_core::math::{require_finite, to_byte, UNIT},
        pigmentra_core::types::{BlendMode, Channel, Rect, Rgba8, RowOrder},
        pigmentra_core::Document,
        pigmentra_core::Reason,
        rayon::prelude::*,
    };

    const FLAT: Rgba8 = Rgba8::new(128, 128, 255, 255);
    const TILT_X: Rgba8 = Rgba8::new(255, 128, 128, 255);
    const TILT45: Rgba8 = Rgba8::new(218, 128, 218, 255);

    #[test]
    fn partial_coverage_is_a_renormalized_average() {
        // C# NormalChannelTests: 平らと真横の半々は 45°。色の式なら (192, 128, 192)
        assert_eq!(
            blend(FLAT, TILT_X, 0.5, BlendMode::Normal),
            Rgba8::new(218, 128, 218, 255)
        );
        assert_eq!(
            pigmentra_core::blend::blend(FLAT, TILT_X, 0.5, BlendMode::Normal),
            Rgba8::new(192, 128, 192, 255)
        );
    }

    #[test]
    fn overlay_reorients_and_other_modes_replace() {
        assert_eq!(
            blend(TILT45, TILT45, 1.0, BlendMode::Overlay),
            Rgba8::new(255, 128, 127, 255)
        );
        assert_eq!(
            blend(TILT45, TILT45, 0.5, BlendMode::Overlay),
            Rgba8::new(245, 128, 176, 255)
        );
        assert_eq!(rnm((0.6, -0.0, 0.8), (0.0, 0.0, 1.0)), (0.6, 0.0, 0.8));
        assert_eq!(rnm((0.0, 0.0, 1.0), (0.6, -0.0, 0.8)), (0.6, 0.0, 0.8));
        let over = Rgba8::new(60, 200, 210, 200);
        for mode in BlendMode::LAYER_MODES {
            assert_eq!(
                is_vector_mode(mode),
                matches!(mode, BlendMode::Normal | BlendMode::Overlay)
            );
            if mode != BlendMode::Overlay {
                assert_eq!(
                    blend(TILT45, over, 0.6, mode),
                    blend(TILT45, over, 0.6, BlendMode::Normal)
                );
            }
        }
    }

    #[test]
    fn transparent_pixels_keep_the_backdrop() {
        let hidden = Rgba8::new(10, 20, 30, 0);
        assert_eq!(
            blend(hidden, Rgba8::new(255, 0, 0, 0), 1.0, BlendMode::Normal),
            hidden
        );
        assert_eq!(blend(hidden, TILT_X, 0.0, BlendMode::Normal), hidden);
        assert_eq!(clip_onto(hidden, TILT_X, 1.0, BlendMode::Normal), hidden);
        assert_eq!(
            blend(
                Rgba8::TRANSPARENT,
                Rgba8::new(200, 90, 230, 128),
                1.0,
                BlendMode::Normal
            ),
            Rgba8::new(198, 91, 227, 128)
        );
    }

    #[test]
    fn settings_are_checked() {
        assert!(NormalSettings::new(
            true,
            f64::NAN,
            HeightEdgeMode::Clamp,
            NormalYDirection::OpenGL
        )
        .is_err());
        assert!(
            NormalSettings::new(true, 300.0, HeightEdgeMode::Clamp, NormalYDirection::OpenGL)
                .is_err()
        );
        assert!(NormalSettings::new(
            true,
            -300.0,
            HeightEdgeMode::Clamp,
            NormalYDirection::OpenGL
        )
        .is_err());
        assert!(NormalSettings::new(
            true,
            -256.0,
            HeightEdgeMode::Wrap,
            NormalYDirection::DirectX
        )
        .is_ok());
        let mut px = vec![1u8, 2, 3, 4, 5, 250, 7, 8];
        flip_green(&mut px);
        assert_eq!(px, vec![1, 253, 3, 4, 5, 5, 7, 8]);
    }
}

mod paths_bezier {
    use pigmentra_core::paths::bezier::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, DVec3, Vec3},
        pigmentra_core::geometry::unity::magnitude,
        pigmentra_core::paths::{CanvasPoint, Tangent},
    };

    fn cp(x: f64, y: f64) -> CanvasPoint {
        CanvasPoint::new(x, y, 1.0).unwrap()
    }

    /// 滑らかな端の制御点は、Catmull–Rom の曲線と同じ曲線になる（片方の端だけ角にしても、滑らかな端の向きは同じ）。
    #[test]
    fn a_smooth_end_has_the_catmull_rom_direction() {
        let p = [cp(0.0, 0.0), cp(10.0, 5.0), cp(20.0, -5.0), cp(30.0, 0.0)];
        // 両方を「滑らか」にした制御点の曲線（ここでは試しに 2 つ目の端を Handles にした制御点の c1 を見る）
        let mut q = p;
        q[2].tangent = Tangent::Corner;
        let c = canvas_controls(q).unwrap();
        // 媒介変数の小さな所で、Catmull–Rom の曲線と同じ向きに出る
        let cr = pigmentra_core::paths::render::curve_for_test(p, 1e-4);
        let bz = eval2(c, 1e-4);
        let d_cr = (DVec2::new(cr.0, cr.1) - DVec2::new(10.0, 5.0)).normalize();
        let d_bz = (bz - DVec2::new(10.0, 5.0)).normalize();
        assert!(d_cr.dot(d_bz) > 0.999_999, "{d_cr} {d_bz}");
    }

    #[test]
    fn two_corners_make_a_straight_segment() {
        let mut p = [cp(0.0, 0.0), cp(10.0, 5.0), cp(20.0, -5.0), cp(30.0, 0.0)];
        p[1].tangent = Tangent::Corner;
        p[2].tangent = Tangent::Corner;
        let c = canvas_controls(p).unwrap();
        for k in 0..=10 {
            let q = eval2(c, k as f64 / 10.0);
            // 10,5 → 20,-5 の直線の上
            assert!((q.y - (5.0 - (q.x - 10.0))).abs() < 1e-9, "{q}");
        }
    }

    #[test]
    fn the_display_handles_of_a_smooth_point_keep_the_curve() {
        let pts = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 5.0, 0.0),
            DVec3::new(20.0, -5.0, 0.0),
            DVec3::new(30.0, 0.0, 0.0),
        ];
        let w = |s: usize| {
            [
                pts[s.saturating_sub(1)],
                pts[s],
                pts[s + 1],
                pts[(s + 2).min(3)],
            ]
        };
        // 点 1 を取っ手の点にしても、点 1 の両側の区間の曲線は変わらない
        let (incoming, outgoing) = smooth_handles(Some(w(0)), Some(w(1)));
        let handles = Tangent::Handles { incoming, outgoing };
        let after = display_controls(w(1), [handles, Tangent::Smooth]).unwrap();
        let before = display_controls(w(1), [Tangent::Smooth, Tangent::Corner]).unwrap();
        assert!(after[1].distance(before[1]) < 1e-9);
        let after_in = display_controls(w(0), [Tangent::Smooth, handles]).unwrap();
        let before_in = display_controls(w(0), [Tangent::Corner, Tangent::Smooth]).unwrap();
        assert!(after_in[2].distance(before_in[2]) < 1e-9);
    }
}

mod paths_fill {
    use pigmentra_core::paths::fill::*;
    use pigmentra_core::CoreError;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, Vec2},
        pigmentra_core::geometry::{region, uv_barycentric, SurfaceRegionKind},
        pigmentra_core::paths::render::{canvas_curve, Painter},
        pigmentra_core::paths::*,
        std::collections::HashMap,
    };

    fn run(poly: &[DVec2], w: u32, h: u32) -> Vec<(i32, i32, f64)> {
        let mut out = Vec::new();
        rasterize(
            poly,
            w,
            h,
            &|_, _| true,
            &mut Memory::new(u64::MAX),
            &mut |x, y, c| {
                out.push((x, y, c));
                Ok(())
            },
        )
        .unwrap();
        out
    }

    #[test]
    fn a_square_covers_whole_and_half_pixels() {
        // 2.0〜6.5 の正方形: 2〜5 の画素は全部、6 の画素は半分
        let poly = [
            DVec2::new(2.0, 2.0),
            DVec2::new(6.5, 2.0),
            DVec2::new(6.5, 6.5),
            DVec2::new(2.0, 6.5),
        ];
        let px = run(&poly, 10, 10);
        let at = |x: i32, y: i32| px.iter().find(|p| p.0 == x && p.1 == y).map(|p| p.2);
        assert_eq!(at(3, 3), Some(1.0));
        assert_eq!(at(6, 3), Some(0.5));
        assert_eq!(at(6, 6), Some(0.25));
        assert_eq!(at(1, 3), None);
        assert_eq!(at(7, 3), None);
        // 向きを逆にしても同じ（巻き数が 0 でない所）
        let mut reversed = poly;
        reversed.reverse();
        assert_eq!(run(&reversed, 10, 10), px);
    }

    #[test]
    fn the_work_memory_of_a_fill_counts_against_the_budget_to_the_byte() {
        let poly = [
            DVec2::new(2.0, 2.0),
            DVec2::new(6.5, 2.0),
            DVec2::new(6.5, 6.5),
            DVec2::new(2.0, 6.5),
        ];
        let used = |budget: u64| {
            let mut memory = Memory::new(budget);
            let result = rasterize(&poly, 10, 10, &|_, _| true, &mut memory, &mut |_, _, _| {
                Ok(())
            });
            (result, memory.used)
        };
        // 行 5 画素 × 4 = 20 本、縦の 2 辺がそれぞれ 18 行をまたぐので交わりは 36 個
        let (full, needed) = used(u64::MAX);
        assert!(full.is_ok());
        assert_eq!(needed, 20 * ROW_BYTES + 36 * CROSSING_BYTES);
        assert!(used(needed).0.is_ok(), "ちょうどなら通る");
        assert_eq!(
            used(needed - 1).0,
            Err(Error::Core(CoreError::StrokeBudgetExceeded)),
            "1 バイト足りなければ断る"
        );
        // 行の覚えだけで足りないときも、交わりを集める前に断る
        assert_eq!(
            used(20 * ROW_BYTES - 1).0,
            Err(Error::Core(CoreError::StrokeBudgetExceeded))
        );
    }

    #[test]
    fn a_self_overlapping_loop_fills_by_nonzero_winding_and_clips_to_the_canvas() {
        // 同じ向きに 2 周する正方形も 1 回だけ塗る（覆いは 1 まで）
        let sq = [
            DVec2::new(-3.0, -3.0),
            DVec2::new(4.0, -3.0),
            DVec2::new(4.0, 4.0),
            DVec2::new(-3.0, 4.0),
        ];
        let twice: Vec<DVec2> = sq.iter().chain(sq.iter()).copied().collect();
        let px = run(&twice, 8, 8);
        assert!(px.iter().all(|p| p.2 <= 1.0 && p.0 >= 0 && p.1 >= 0));
        assert_eq!(px.len(), 16);
    }
}

mod paths_cancellation_tests {
    //! 取消の確認の順序を、専用の単一 Rayon ワーカーで決まった回数に固定する。製品ビルドには入らない。
    //! 旗を「N 回目の確認」で立て、その確認で Canceled を返して後の確認へ進まないことを、確認の場所ごとに確かめる。
    //! 実行の速さにも別のスレッドとの競り合いにも頼らないので、混んだ台でも結果は変わらない。
    use glam::{Vec2, Vec3};
    use pigmentra_core::geometry::{SurfaceGeometry, SurfaceTriangle, DEFAULT_WELD_TOLERANCE};
    use pigmentra_core::paths::*;
    use pigmentra_core::BrushSettings;
    use pigmentra_core::Channel;
    use pigmentra_core::LayerPath;
    use std::panic::Location;
    use std::sync::atomic::{AtomicBool, Ordering};
    #[allow(unused_imports)]
    use {
        pigmentra_core::geometry::DabRefusal,
        pigmentra_core::Reason,
        pigmentra_core::{CoreError, PressureSwitches, Rgba8},
    };

    type Site = &'static Location<'static>;

    /// 確認の場所ごとの回数の期待。構造で決まる場所は `Exactly`、ブラシの式（画素の出し方）で動く場所は `AtLeast`。
    #[derive(Debug, Clone, Copy)]
    enum Count {
        Exactly(usize),
        AtLeast(usize),
    }
    use Count::{AtLeast, Exactly};

    use pigmentra_core::paths::cancellation_hooks::{Schedule, SCHEDULE};

    fn record(
        trip: usize,
        flag: &AtomicBool,
        run: &impl Fn(&AtomicBool) -> Result<Rendered, Error>,
    ) -> (Result<Rendered, Error>, Vec<Site>) {
        flag.store(false, Ordering::Relaxed);
        SCHEDULE.set(Some(Schedule {
            trip,
            calls: Vec::new(),
        }));
        let result = run(flag);
        (result, SCHEDULE.take().expect("記録中").calls)
    }

    /// 取消なしで完走して確認の場所と回数の台帳を取り、台帳の場所ごとに初め・2 回目・真ん中・最後で旗を立てて、
    /// その確認で Canceled になり、それまでの確認の並びが完走と同じで、後の確認へ進まないことを見る。
    /// `expected` は完走の結果から、場所ごとの回数の期待（初めて現れた順）を出す。
    fn check(
        expected: impl FnOnce(&Rendered) -> Vec<Count> + Send,
        run: impl Fn(&AtomicBool) -> Result<Rendered, Error> + Send + Sync,
    ) {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        pool.install(|| {
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    SCHEDULE.take();
                }
            }
            let _reset = Reset;
            let flag = AtomicBool::new(false);
            let (result, full) = record(usize::MAX, &flag, &run);
            let rendered = result.expect("取消なしでは完走する");
            let mut sites: Vec<(Site, usize)> = Vec::new();
            for &site in &full {
                match sites.iter_mut().find(|(s, _)| *s == site) {
                    Some((_, n)) => *n += 1,
                    None => sites.push((site, 1)),
                }
            }
            let counts: Vec<usize> = sites.iter().map(|(_, n)| *n).collect();
            let want = expected(&rendered);
            assert!(
                counts.len() == want.len()
                    && counts.iter().zip(&want).all(|(&n, w)| match *w {
                        Exactly(m) => n == m,
                        AtLeast(m) => n >= m,
                    }),
                "確認の場所ごとの回数（初めて現れた順）{counts:?} が期待 {want:?} に合う。場所: {:?}",
                sites.iter().map(|(s, _)| s.to_string()).collect::<Vec<_>>()
            );
            for &(site, _) in &sites {
                let nth: Vec<usize> = (1..=full.len())
                    .filter(|&trip| full[trip - 1] == site)
                    .collect();
                let mut picks = vec![nth[0], nth[nth.len() / 2], nth[nth.len() - 1]];
                picks.extend(nth.get(1));
                picks.sort_unstable();
                picks.dedup();
                for trip in picks {
                    let (result, calls) = record(trip, &flag, &run);
                    assert_eq!(
                        result.map(|_| ()),
                        Err(Error::Canceled),
                        "{site} の確認（全体の {trip} 回目）で途中の出力を返さない"
                    );
                    assert_eq!(
                        calls.len(),
                        trip,
                        "{site} の確認（全体の {trip} 回目）の後の確認へ進まない"
                    );
                    assert!(
                        calls[..] == full[..trip],
                        "{site} の確認（全体の {trip} 回目）までの確認の並びは完走と同じ"
                    );
                }
            }
        });
    }

    #[test]
    fn canvas_path_cancellation_stops_at_every_check_site() {
        let path = CanvasPath {
            style: Default::default(),
            id: 0,
            channel: Channel::Color,
            brush: PathBrush(
                BrushSettings {
                    radius: 4.0,
                    spacing: 0.5,
                    ..Default::default()
                },
                pigmentra_core::PressureSwitches::default(),
            ),
            points: [(6.0, 10.0), (30.0, 52.0), (50.0, 12.0), (58.0, 50.0)]
                .map(|(x, y)| CanvasPoint::new(x, y, 1.0).unwrap())
                .to_vec(),
            material: None,
        };
        // 入口・Painter::new・サンプルごと・出口の 2 回。サンプルの数（最初の点を含む）は結果が持つ。
        check(
            |r| {
                assert!(r.samples > 100, "途中に十分なサンプルがある");
                vec![
                    Exactly(1),
                    Exactly(1),
                    Exactly(r.samples),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| {
                render_canvas(
                    &path,
                    &Options {
                        width: 64,
                        height: 64,
                        tile_size: 16,
                        cancel: Some(flag),
                        ..Options::default()
                    },
                )
            },
        );
    }

    #[test]
    fn surface_path_cancellation_stops_at_every_check_site() {
        let (a, b, c, d) = (Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y);
        let g = SurfaceGeometry::new(
            vec![
                SurfaceTriangle::new(a, b, c, Vec2::ZERO, Vec2::X, Vec2::ONE),
                SurfaceTriangle::new(a, c, d, Vec2::ZERO, Vec2::ONE, Vec2::Y),
            ],
            1,
            DEFAULT_WELD_TOLERANCE,
        )
        .unwrap();
        let path = SurfacePath {
            style: Default::default(),
            id: 0,
            channel: Channel::Color,
            brush: PathBrush(
                BrushSettings {
                    radius: 0.05,
                    spacing: 0.17,
                    ..Default::default()
                },
                pigmentra_core::PressureSwitches {
                    size: false,
                    ..pigmentra_core::PressureSwitches::default()
                },
            ),
            points: [(1, 0.2, 0.3), (0, 0.5, 0.3), (1, 0.5, 0.3), (0, 0.1, 0.6)]
                .map(|(t, u, v)| PathPoint::new(t, u, v, 1.0).unwrap())
                .to_vec(),
            model_fingerprint: fingerprint(&g),
            material: None,
        };
        // 入口・Painter::new・区間ごと（点の数 - 1）・サンプルごと・ダブごと・ダブの画素ごと・出口の 2 回。
        // 画素ごとの回数は、ダブの画素化（hardness・縁の扱い）で動くので固定せず、各ダブが 1 画素以上塗ることだけを見る。
        check(
            |r| {
                assert!(r.dabs > 30, "途中に十分なダブがある");
                vec![
                    Exactly(1),
                    Exactly(1),
                    Exactly(3),
                    Exactly(r.samples),
                    Exactly(r.dabs),
                    AtLeast(r.dabs),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| {
                render_surface(
                    &path,
                    &g,
                    &Options {
                        width: 64,
                        height: 64,
                        tile_size: 16,
                        cancel: Some(flag),
                        ..Options::default()
                    },
                )
            },
        );
    }

    fn square(kind: PathKind) -> CanvasPath {
        CanvasPath {
            style: PathStyle {
                kind,
                ..Default::default()
            },
            id: 0,
            channel: Channel::Color,
            brush: PathBrush(
                BrushSettings {
                    radius: 3.0,
                    spacing: 0.5,
                    ..Default::default()
                },
                pigmentra_core::PressureSwitches {
                    size: false,
                    ..pigmentra_core::PressureSwitches::default()
                },
            ),
            points: [(10.0, 10.0), (52.0, 12.0), (50.0, 50.0), (12.0, 46.0)]
                .map(|(x, y)| CanvasPoint::new(x, y, 1.0).unwrap())
                .to_vec(),
            material: None,
        }
    }

    fn plane() -> SurfaceGeometry {
        let (a, b, c, d) = (Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y);
        SurfaceGeometry::new(
            vec![
                SurfaceTriangle::new(a, b, c, Vec2::ZERO, Vec2::X, Vec2::ONE),
                SurfaceTriangle::new(a, c, d, Vec2::ZERO, Vec2::ONE, Vec2::Y),
            ],
            1,
            DEFAULT_WELD_TOLERANCE,
        )
        .unwrap()
    }

    fn plane_path(g: &SurfaceGeometry, kind: PathKind) -> SurfacePath {
        SurfacePath {
            style: PathStyle {
                kind,
                ..Default::default()
            },
            id: 0,
            channel: Channel::Color,
            brush: PathBrush(
                BrushSettings {
                    radius: 0.05,
                    spacing: 0.17,
                    ..Default::default()
                },
                pigmentra_core::PressureSwitches {
                    size: false,
                    ..pigmentra_core::PressureSwitches::default()
                },
            ),
            points: [(1, 0.2, 0.3), (0, 0.5, 0.3), (1, 0.5, 0.3), (0, 0.1, 0.6)]
                .map(|(t, u, v)| PathPoint::new(t, u, v, 1.0).unwrap())
                .to_vec(),
            model_fingerprint: fingerprint(g),
            material: None,
        }
    }

    fn ribbon() -> PathKind {
        PathKind::Ribbon(Ribbon {
            image: pigmentra_core::ImageId(7),
            mode: RibbonMode::Stretch,
            spacing: 1.0,
        })
    }

    fn options_with<'a>(flag: &'a AtomicBool, images: bool) -> Options<'a> {
        let mut o = Options {
            width: 64,
            height: 64,
            tile_size: 16,
            cancel: Some(flag),
            ..Options::default()
        };
        if images {
            o.images.insert(
                pigmentra_core::ImageId(7),
                pigmentra_core::effects::ImageInput::new(
                    2,
                    1,
                    [[255u8, 0, 0, 255], [0, 0, 255, 255]].concat(),
                    pigmentra_core::ImageColorSpace::Srgb,
                )
                .unwrap(),
            );
        }
        o
    }

    // 塗り・リボン・一覧の確認の場所。画素・ダブごとの回数は、塗りの副標本・ブラシの式で動くので固定せず、十分な数が通ることだけを見る。

    #[test]
    fn canvas_fill_cancellation_stops_at_every_check_site() {
        let path = square(PathKind::Fill);
        // 入口・Painter::new・塗る画素ごと・出口の 2 回（曲線の標本と多角形の組み立てには確認が無く、予算（標本の上限）で抑える）
        check(
            |_| vec![Exactly(1), Exactly(1), AtLeast(100), Exactly(1), Exactly(1)],
            |flag| render_canvas(&path, &options_with(flag, false)),
        );
    }

    #[test]
    fn canvas_ribbon_cancellation_stops_at_every_check_site() {
        let path = square(ribbon());
        // 入口・Painter::new・ダブごと・組のチャンネルごとの重ね（1 つ）・出口の 2 回
        check(
            |_| {
                vec![
                    Exactly(1),
                    Exactly(1),
                    AtLeast(10),
                    Exactly(1),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| render_canvas(&path, &options_with(flag, true)),
        );
    }

    #[test]
    fn surface_fill_cancellation_stops_at_every_check_site() {
        let g = plane();
        let path = plane_path(&g, PathKind::Fill);
        // 入口・Painter::new・区間ごと（点の数 - 1）・曲線の標本ごと（多角形の組み立て）・塗る画素ごと・出口の 2 回
        check(
            |r| {
                vec![
                    Exactly(1),
                    Exactly(1),
                    Exactly(3),
                    Exactly(r.samples),
                    AtLeast(100),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| render_surface(&path, &g, &options_with(flag, false)),
        );
    }

    #[test]
    fn surface_ribbon_cancellation_stops_at_every_check_site() {
        let g = plane();
        let path = plane_path(&g, ribbon());
        // 入口・Painter::new・区間ごと・ダブごと・組のチャンネルごとの重ね（1 つ）・出口の 2 回
        check(
            |_| {
                vec![
                    Exactly(1),
                    Exactly(1),
                    Exactly(3),
                    AtLeast(10),
                    Exactly(1),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| render_surface(&path, &g, &options_with(flag, true)),
        );
    }

    #[test]
    fn list_cancellation_stops_at_every_check_site_across_the_second_path() {
        let (first, mut second) = (square(PathKind::Stroke), square(PathKind::Fill));
        second.id = 1;
        let entries = vec![
            LayerPathEntry::new(LayerPath::Canvas(first)),
            LayerPathEntry::new(LayerPath::Canvas(second)),
        ];
        // 入口・Painter::new・サンプルと画素ごと（1 本目のストロークと 2 本目の塗り。真ん中は 2 本目の途中）・出口の 2 回。
        // どこで取り消しても、作業面を返さない（呼び手のレイヤーは変わらない）
        check(
            |_| {
                vec![
                    Exactly(1),
                    Exactly(1),
                    AtLeast(1000),
                    Exactly(1),
                    Exactly(1),
                ]
            },
            |flag| render_list(&entries, None, &options_with(flag, false)),
        );
    }
}

mod paths_render {
    use pigmentra_core::paths::render::*;
    use pigmentra_core::BrushSettings;
    use pigmentra_core::Channel;
    #[allow(unused_imports)]
    use {
        glam::DVec2,
        pigmentra_core::geometry::SurfaceBrushBudget,
        pigmentra_core::paths::*,
        pigmentra_core::Reason,
        pigmentra_core::{Brush, Document, LayerId, Stroke, Surface},
        std::sync::atomic::{AtomicBool, Ordering},
    };
    #[test]
    fn cancel_after_a_painted_sample_discards_the_result() {
        let cancel = AtomicBool::new(false);
        let o = Options {
            width: 64,
            height: 64,
            tile_size: 16,
            cancel: Some(&cancel),
            ..Options::default()
        };
        let b = BrushSettings::default();
        let mut painter = Painter::new(&o).unwrap();
        painter
            .begin(
                vec![ChannelPaint {
                    channel: Channel::Color,
                    color: b.color,
                }],
                &Brush::from(b),
            )
            .unwrap();
        painter.point(24.0, 24.0, 1.0).unwrap();
        assert!(painter.canvases[0].doc.allocated_bytes() > 0);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(painter.finish(1, 0, 0).unwrap_err(), Error::Canceled);
    }
}

mod paths_ribbon {
    use pigmentra_core::paths::ribbon::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, Vec3},
        pigmentra_core::effects::ImageInput,
        pigmentra_core::geometry::unity::{cross, dot, magnitude, normalized},
        pigmentra_core::paths::render::{canvas_curve, Painter},
        pigmentra_core::paths::surface::{project, surface_curve, CurvePoint},
        pigmentra_core::paths::*,
        pigmentra_core::Rgba8,
        std::collections::BTreeMap,
    };

    #[test]
    fn tiles_follow_the_image_ratio_and_stretch_splits_the_whole_image() {
        let img = ImageInput::new(
            4,
            2,
            vec![255; 4 * 2 * 4],
            pigmentra_core::brush::ImageColorSpace::Srgb,
        )
        .unwrap();
        let r = Ribbon {
            image: pigmentra_core::ImageId(1),
            mode: RibbonMode::Tile,
            spacing: 1.0,
        };
        // 幅 10・比 2 の画像: 長さ 20 のダブを 20 ずつ、全長 45 なら 3 つ
        let t = layout(45.0, 10.0, &img, r).unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].0, t[0].1), (10.0, 20.0));
        assert_eq!(t[2].0, 50.0);
        let s = layout(
            45.0,
            10.0,
            &img,
            Ribbon {
                mode: RibbonMode::Stretch,
                ..r
            },
        )
        .unwrap();
        // 幅の 1/4 = 2.5 → 18 個、区間は [i/18, (i+1)/18]
        assert_eq!(s.len(), 18);
        assert_eq!((s[0].2, s[17].3), (0.0, 1.0));
        assert!((s[5].3 - s[6].2).abs() < 1e-12);
    }

    #[test]
    fn the_sampler_reads_straight_colors_with_premultiplied_mixing() {
        // 左が不透明な赤、右が透明な緑: 真ん中は赤のまま、覆いは半分
        let img = ImageInput::new(
            2,
            1,
            vec![255, 0, 0, 255, 0, 255, 0, 0],
            pigmentra_core::brush::ImageColorSpace::Srgb,
        )
        .unwrap();
        let s = Sampler::new(&img);
        let (c, a) = s.sample(0.5, 0.5);
        assert_eq!((c.r, c.g, c.b), (255, 0, 0));
        assert!((a - 0.5).abs() < 1e-9);
        assert_eq!(s.sample(1.0, 0.5).1, 0.0);
    }
}

mod rulers {
    use pigmentra_core::rulers::*;
    #[allow(unused_imports)]
    use {
        glam::{DVec2, DVec3, Vec3},
        pigmentra_core::error::CoreError,
        pigmentra_core::geometry::{MirrorPlane, RadialSymmetry, SurfaceSymmetrySetup},
        pigmentra_core::layer::LayerId,
        pigmentra_core::symmetry::{CanvasSymmetry, SymmetryMode},
        pigmentra_core::Reason,
        std::fmt,
    };

    fn id(n: u128) -> RulerId {
        RulerId(n)
    }

    fn mirror(a: DVec2, b: DVec2) -> Ruler {
        Ruler::canvas(id(1), RulerKind::Symmetry, a, b)
    }

    #[test]
    fn directions_on_the_axes_and_diagonals_are_exact_degrees() {
        for (d, want) in [
            (DVec2::new(3.0, 0.0), 0.0),
            (DVec2::new(-3.0, 0.0), 180.0),
            (DVec2::new(0.0, 2.0), 90.0),
            (DVec2::new(0.0, -2.0), -90.0),
            (DVec2::new(5.0, 5.0), 45.0),
            (DVec2::new(-5.0, 5.0), 135.0),
            (DVec2::new(-5.0, -5.0), -135.0),
            (DVec2::new(5.0, -5.0), -45.0),
        ] {
            assert_eq!(direction_degrees(d), want, "{d:?}");
        }
        assert!((direction_degrees(DVec2::new(1.0, 2.0)) - 63.434_948_822_922_01).abs() < 1e-12);
    }

    #[test]
    fn kind_and_scope_numbers_round_trip_for_every_value() {
        for (k, kind) in RulerKind::ALL.into_iter().enumerate() {
            assert_eq!(usize::from(kind.index()), k, "{kind:?} の番号");
            assert_eq!(RulerKind::from_index(kind.index()), Some(kind));
        }
        assert_eq!(RulerKind::from_index(5), None);
        for (k, scope) in [RulerScope::All, RulerScope::Group, RulerScope::Selected]
            .into_iter()
            .enumerate()
        {
            assert_eq!(usize::from(scope.index()), k, "{scope:?} の番号");
            assert_eq!(RulerScope::from_index(scope.index()), Some(scope));
        }
        assert_eq!(RulerScope::from_index(3), None);
    }

    #[test]
    fn unit_is_idempotent_and_refuses_zero() {
        let u = unit(DVec2::new(3.0, 4.0).extend(12.0)).unwrap();
        assert!((u.length() - 1.0).abs() < 1e-15);
        assert_eq!(unit(u), Some(u), "単位のものはそのまま");
        assert_eq!(unit(DVec3::ZERO), None);
        assert_eq!(unit(DVec3::new(f64::NAN, 0.0, 1.0)), None);
    }

    #[test]
    fn validate_refuses_values_a_kind_cannot_have() {
        let line = Ruler::canvas(id(1), RulerKind::Line, DVec2::ZERO, DVec2::new(10.0, 0.0));
        assert!(line.validate().is_ok());
        let mut bad = line.clone();
        bad.snap = true;
        assert!(bad.validate().is_err(), "直線定規の snap");
        let mut bad = line.clone();
        bad.two_points = true;
        assert!(bad.validate().is_err(), "パース以外の 2 点");
        let mut bad = line.clone();
        bad.lines = 4;
        assert!(bad.validate().is_err(), "対称以外の線の本数");
        let mut bad = line.clone();
        bad.see_through = true;
        assert!(bad.validate().is_err(), "2D の見えない面にも写す");
        let mut bad = line.clone();
        bad.id = id(0);
        assert!(bad.validate().is_err(), "空の ID");
        let near = Ruler::canvas(id(1), RulerKind::Line, DVec2::ZERO, DVec2::new(0.005, 0.0));
        assert!(near.validate().is_err(), "2 点が近すぎる");
        let far = Ruler::canvas(id(1), RulerKind::Line, DVec2::ZERO, DVec2::new(2e7, 0.0));
        assert!(far.validate().is_err(), "座標が範囲の外");
        let nan = Ruler::canvas(
            id(1),
            RulerKind::Line,
            DVec2::new(f64::NAN, 0.0),
            DVec2::new(1.0, 0.0),
        );
        assert!(nan.validate().is_err(), "有限でない");

        let mut s = mirror(DVec2::ZERO, DVec2::new(0.0, 1.0));
        assert!(s.validate().is_ok());
        for lines in [0u8, 1, 17, 255] {
            s.lines = lines;
            assert!(s.validate().is_err(), "線の本数 {lines}");
        }
        s.lines = 3;
        assert!(s.validate().is_err(), "線対称は偶数だけ");
        s.line_symmetry = false;
        assert!(s.validate().is_ok(), "回転対称は奇数もよい");
        s.lines = 16;
        s.line_symmetry = true;
        assert!(s.validate().is_ok());
    }

    #[test]
    fn model_validation_checks_up_and_the_first_line() {
        let a = DVec3::new(0.0, 0.0, 0.0);
        let sym = |b: DVec3, up: DVec3| Ruler::model(id(7), RulerKind::Symmetry, a, b, up);
        assert!(sym(DVec3::X, DVec3::Y).validate().is_ok());
        assert!(sym(DVec3::X, DVec3::ZERO).validate().is_err(), "up が 0");
        assert!(
            sym(DVec3::Y * 3.0, DVec3::Y).validate().is_err(),
            "最初の線が軸と平行"
        );
        assert!(
            sym(DVec3::Y * 3.0, -DVec3::Y).validate().is_err(),
            "逆向きでも平行"
        );
        assert!(
            sym(DVec3::splat(2e6), DVec3::Y).validate().is_err(),
            "3D の座標は ±1e6"
        );
        let mut line = Ruler::model(id(7), RulerKind::Line, a, DVec3::X, DVec3::Z);
        line.see_through = true;
        assert!(line.validate().is_err(), "見えない面にも写すのは対称だけ");
    }

    /// 3D の点は a・b・up のどれが範囲（±1e6）の外でも断られ（有限でも）、a と b の間隔はちょうど最小の値なら通る。
    #[test]
    fn model_validation_checks_each_of_a_b_and_up_and_the_exact_minimum_separation() {
        let line = |a: DVec3, b: DVec3, up: DVec3| Ruler::model(id(7), RulerKind::Line, a, b, up);
        assert!(line(DVec3::ZERO, DVec3::X, DVec3::Y).validate().is_ok());
        let far = 2.0 * MAX_MODEL_COORD;
        let (fx, fy, fz) = (DVec3::X * far, DVec3::Y * far, DVec3::Z * far);
        assert!(
            line(fx, DVec3::X, DVec3::Y).validate().is_err(),
            "a だけ範囲の外"
        );
        assert!(
            line(DVec3::ZERO, fy, DVec3::Y).validate().is_err(),
            "b だけ範囲の外"
        );
        assert!(
            line(DVec3::ZERO, DVec3::X, fz).validate().is_err(),
            "up だけ範囲の外"
        );
        // 範囲の端ちょうどは通る
        let edge = MAX_MODEL_COORD;
        assert!(line(-DVec3::X * edge, DVec3::X * edge, DVec3::Y * edge)
            .validate()
            .is_ok());
        // 間隔: 最小の値ちょうどは通り、それより近いと断られる
        let exact = DVec3::X * MIN_MODEL_SEPARATION;
        assert_eq!(
            DVec3::ZERO.distance(exact),
            MIN_MODEL_SEPARATION,
            "テストの前提"
        );
        assert!(
            line(DVec3::ZERO, exact, DVec3::Y).validate().is_ok(),
            "ちょうど最小の間隔"
        );
        assert!(
            line(DVec3::ZERO, exact * 0.9, DVec3::Y).validate().is_err(),
            "最小より近い"
        );
        // 有限でない値は、a・b・up のどれか 1 つだけでも断られる
        let nan = DVec3::new(f64::NAN, 0.0, 0.0);
        let bad = |a: DVec3, b: DVec3, up: DVec3| line(a, b, up).validate().is_err();
        assert!(bad(nan, DVec3::X, DVec3::Y), "a だけ有限でない");
        assert!(bad(DVec3::ZERO, nan, DVec3::Y), "b だけ有限でない");
        assert!(bad(DVec3::ZERO, DVec3::X, nan), "up だけ有限でない");
    }

    /// 3D の対称定規の最初の線が軸と平行かは、`a` が原点でなくても `b − a` で決まる。軸に直交する成分がちょうど最小の値なら通る。
    #[test]
    fn a_3d_symmetry_first_line_is_judged_by_b_minus_a_with_an_exact_minimum() {
        let a = DVec3::new(1.0, 2.0, 3.0);
        let sym = |offset: DVec3| Ruler::model(id(7), RulerKind::Symmetry, a, a + offset, DVec3::Y);
        assert!(sym(DVec3::Y * 3.0).validate().is_err(), "軸と平行");
        assert!(sym(DVec3::X + DVec3::Y * 3.0).validate().is_ok());
        let tiny = DVec3::X * MIN_MODEL_SEPARATION + DVec3::Y * 5.0;
        let ruler = Ruler::model(id(7), RulerKind::Symmetry, DVec3::ZERO, tiny, DVec3::Y);
        assert_eq!(
            (tiny - DVec3::Y * tiny.dot(DVec3::Y)).length(),
            MIN_MODEL_SEPARATION,
            "テストの前提"
        );
        assert!(ruler.validate().is_ok(), "直交する成分がちょうど最小");
    }

    /// 2D の `a` と `b` の間隔も、最小の値ちょうどは通り、それより近いと断られる。
    #[test]
    fn canvas_validation_accepts_the_exact_minimum_separation() {
        let line = |b: DVec2| Ruler::canvas(id(7), RulerKind::Line, DVec2::ZERO, b);
        let exact = DVec2::X * MIN_CANVAS_SEPARATION;
        assert_eq!(
            DVec2::ZERO.distance(exact),
            MIN_CANVAS_SEPARATION,
            "テストの前提"
        );
        assert!(line(exact).validate().is_ok(), "ちょうど最小の間隔");
        assert!(line(exact * 0.9).validate().is_err(), "最小より近い");
    }

    #[test]
    fn normalizing_up_keeps_a_unit_vector_and_is_stable() {
        let r = Ruler::model(
            id(1),
            RulerKind::Line,
            DVec3::ZERO,
            DVec3::X,
            DVec3::new(0.0, 5.0, 0.0),
        );
        let n = r.clone().normalized();
        assert!(matches!(n.place, RulerPlace::Model { up, .. } if up == DVec3::Y));
        assert_eq!(n.clone().normalized(), n, "二度通しても同じ");
        let odd = Ruler::model(
            id(1),
            RulerKind::Line,
            DVec3::ZERO,
            DVec3::X,
            DVec3::new(1.0, 2.0, 3.0),
        )
        .normalized();
        assert_eq!(odd.clone().normalized(), odd);
    }

    #[test]
    fn a_2d_symmetry_ruler_becomes_a_canvas_symmetry() {
        let c = DVec2::new(40.0, 50.0);
        let sym = |lines: u8, toward: DVec2| {
            let mut r = mirror(c, c + toward);
            r.lines = lines;
            r.canvas_symmetry().unwrap()
        };
        // 今の縦・横・両方と同じ写しになる向きは、そのモードで返す（写しの並びまで今と同じ）
        for (lines, toward, old) in [
            (2u8, DVec2::new(0.0, 7.0), SymmetryMode::Vertical),
            (2, DVec2::new(0.0, -7.0), SymmetryMode::Vertical),
            (2, DVec2::new(5.0, 0.0), SymmetryMode::Horizontal),
            (2, DVec2::new(-5.0, 0.0), SymmetryMode::Horizontal),
            (4, DVec2::new(5.0, 0.0), SymmetryMode::Both),
            (4, DVec2::new(-5.0, 0.0), SymmetryMode::Both),
            (4, DVec2::new(0.0, 3.0), SymmetryMode::Both),
            (4, DVec2::new(0.0, -3.0), SymmetryMode::Both),
        ] {
            let got = sym(lines, toward);
            let want = CanvasSymmetry::new(old, c, 2).unwrap();
            assert_eq!(got, want, "{lines} 本 {toward:?}");
            assert_eq!(got.transforms().unwrap(), want.transforms().unwrap());
        }
        // そうでない向きと本数は線対称（最初の線の角度は度）
        let diagonal = sym(2, DVec2::new(4.0, 4.0));
        assert_eq!(diagonal.mode, SymmetryMode::Lines);
        assert_eq!(
            (diagonal.center, diagonal.count, diagonal.angle),
            (c, 2, 45.0)
        );
        for (lines, toward, angle) in [
            (4u8, DVec2::new(4.0, 4.0), 45.0),
            (6, DVec2::new(5.0, 0.0), 0.0),
            (6, DVec2::new(0.0, 5.0), 90.0),
            (8, DVec2::new(0.0, -5.0), -90.0),
            (16, DVec2::new(-5.0, 0.0), 180.0),
        ] {
            let got = sym(lines, toward);
            assert_eq!(got.mode, SymmetryMode::Lines, "{lines} 本 {toward:?}");
            assert_eq!(
                (got.center, got.count, got.angle),
                (c, u32::from(lines), angle)
            );
        }
        let oblique = sym(2, DVec2::new(1.0, 2.0));
        assert_eq!(oblique.mode, SymmetryMode::Lines);
        assert!((oblique.angle - 63.434_948_822_922_01).abs() < 1e-12);
        // 回転対称は放射状（角度は 0）
        let mut r = mirror(c, c + DVec2::new(3.0, 4.0));
        r.line_symmetry = false;
        r.lines = 6;
        let radial = r.canvas_symmetry().unwrap();
        assert_eq!(radial.mode, SymmetryMode::Radial);
        assert_eq!((radial.center, radial.count, radial.angle), (c, 6, 0.0));
        // 3D の定規と、対称でない定規は None
        assert!(Ruler::canvas(id(1), RulerKind::Line, c, c + DVec2::X)
            .canvas_symmetry()
            .is_none());
        assert!(
            Ruler::model(id(1), RulerKind::Symmetry, DVec3::ZERO, DVec3::X, DVec3::Y)
                .canvas_symmetry()
                .is_none()
        );
    }

    /// 3D の写し（鏡映を先に、軸のまわりの回転を後）の全部の像（元の点を含む）。
    fn images(setup: &SurfaceSymmetrySetup, p: Vec3) -> Vec<Vec3> {
        let mirrored: Vec<Vec3> = match &setup.mirror {
            Some(m) => vec![p, m.reflect(p)],
            None => vec![p],
        };
        let turns = setup.radial.map_or(1, |r| r.count);
        let mut out = Vec::new();
        for q in mirrored {
            for k in 0..turns {
                out.push(match &setup.radial {
                    Some(r) => r.rotate_point(q, k),
                    None => q,
                });
            }
        }
        out
    }

    fn same_points(a: &[Vec3], b: &[Vec3]) -> bool {
        a.len() == b.len()
            && a.iter()
                .all(|p| b.iter().any(|q| (*p - *q).length() < 1e-4))
    }

    /// 設計の確かめ（dihedral.py）を Rust で: 3D の対称定規（鏡 1 枚＋軸のまわりの回転）の像は、同じ定規を 2D の線対称・回転対称
    /// 〔軸に直交する面の座標（最初の線の向き d、up × d）で、角度 0 度〕で写した像と、点の集合として同じ（線対称 N 本は二面体群の N 個）。
    #[test]
    fn a_3d_symmetry_ruler_images_equal_the_2d_dihedral_group_in_the_plane_around_the_axis() {
        let a = DVec3::new(1.0, 2.0, 3.0);
        // (軸の向き, b − a)。軸が Y で最初の線が軸に直交する例と、軸が傾いて b − a が軸の向きの成分も持つ例
        let mut cases: Vec<(DVec3, DVec3)> = [0.0f64, 0.4, 1.9, -2.5]
            .into_iter()
            .map(|tilt| (DVec3::Y, DVec3::new(tilt.cos(), 0.0, tilt.sin()) * 2.0))
            .collect();
        cases.push((DVec3::new(0.3, 0.9, -0.2), DVec3::new(1.0, 0.4, 0.7)));
        cases.push((DVec3::new(-1.0, 0.5, 2.0), DVec3::new(0.2, -1.5, 0.9)));
        for (up_input, offset) in cases {
            let up = up_input.normalize();
            // 軸に直交する面の座標: e1 = b − a から軸の成分を除いた単位の向き、e2 = up × e1
            let e1 = (offset - up * offset.dot(up)).normalize();
            let e2 = up.cross(e1);
            for lines in 2..=16u8 {
                for line_symmetry in [true, false] {
                    if line_symmetry && lines % 2 != 0 {
                        continue;
                    }
                    let mut r = Ruler::model(id(5), RulerKind::Symmetry, a, a + offset, up_input);
                    r.lines = lines;
                    r.line_symmetry = line_symmetry;
                    let setup = r.surface_symmetry().unwrap();
                    let planar = if line_symmetry {
                        CanvasSymmetry::lines(DVec2::ZERO, u32::from(lines), 0.0).unwrap()
                    } else {
                        CanvasSymmetry::new(SymmetryMode::Radial, DVec2::ZERO, u32::from(lines))
                            .unwrap()
                    };
                    // 軸の上の高さ 0.7、軸からの (u, v) = (1.3, 0.4) の点
                    let (u, v, h) = (1.3f64, 0.4f64, 0.7f64);
                    let p = a + e1 * u + e2 * v + up * h;
                    let got = images(&setup, p.as_vec3());
                    let want: Vec<Vec3> = planar
                        .transforms()
                        .unwrap()
                        .iter()
                        .map(|t| {
                            let (u2, v2) = t.map(u, v);
                            (a + e1 * u2 + e2 * v2 + up * h).as_vec3()
                        })
                        .collect();
                    assert_eq!(got.len(), usize::from(lines), "写しは線の本数と同じ数");
                    assert!(
                        same_points(&got, &want),
                        "{lines} 本 線対称={line_symmetry} 軸 {up_input:?} b−a {offset:?}: {got:?} と {want:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_3d_symmetry_ruler_becomes_a_mirror_and_a_rotation() {
        let make = |lines: u8, line_symmetry: bool| {
            let mut r = Ruler::model(
                id(3),
                RulerKind::Symmetry,
                DVec3::new(1.0, 2.0, 3.0),
                DVec3::new(2.0, 2.0, 3.0),
                DVec3::Y,
            );
            r.lines = lines;
            r.line_symmetry = line_symmetry;
            r.see_through = true;
            r.surface_symmetry().unwrap()
        };
        // 線対称 2 本: 鏡 1 枚（軸 Y と向き X を含む面 = 法線 Y × X = −Z）、回転なし
        let two = make(2, true);
        let plane = two.mirror.unwrap();
        assert_eq!(plane.point, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(plane.normal, -Vec3::Z);
        assert!(two.radial.is_none() && two.ignore_visibility);
        // 線対称 6 本: 鏡 1 枚と回転 3 個
        let six = make(6, true);
        assert!(six.mirror.is_some());
        assert_eq!(six.radial.unwrap().count, 3);
        assert_eq!(six.radial.unwrap().axis, Vec3::Y);
        // 回転対称 5 本: 回転 5 個だけ
        let five = make(5, false);
        assert!(five.mirror.is_none());
        assert_eq!(five.radial.unwrap().count, 5);
        // 2D の定規は 3D の写しを持たない
        assert!(mirror(DVec2::ZERO, DVec2::X).surface_symmetry().is_none());
    }
}

mod selection_modify {
    use pigmentra_core::selection::modify::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        pigmentra_core::math::require_finite,
        pigmentra_core::selection::{ensure_working, SelectionMask, Window},
        pigmentra_core::Reason,
        rayon::prelude::*,
    };

    /// 既定の作業の予算（1 GiB）で、8192² の全面の選択範囲にどこまで入るか（selection の文書の言い分と同じ）。
    #[test]
    fn the_default_budget_fits_a_full_8192_canvas_up_to_these_radii() {
        let budget = pigmentra_core::selection::DEFAULT_WORKING_BUDGET_BYTES as u128;
        let w = Window {
            x: 0,
            y: 0,
            width: 8192,
            height: 8192,
        };
        let feather = |radius: f64| {
            let sigma = radius / 3.5;
            let b = boxes_for_gauss(sigma, 3);
            feather_bytes(w, (b[0] + b[1] + b[2] - 3) / 2)
        };
        assert!(feather(100.0) <= budget, "{}", feather(100.0));
        assert!(feather(200.0) > budget, "{}", feather(200.0));
        // 拡張・縮小は 200 まで入る（スレッドが 64 本でも）
        assert!(morphology_bytes(w, 200, 64) <= budget);
    }

    #[test]
    fn gimps_circle_for_radius_three() {
        // GIMP の compute_border: dx=0 は 3、|dx|=1,2 は rint(√(9−0.25))=3・rint(√(9−2.25))=3、|dx|=3 は rint(√(9−6.25))=2
        assert_eq!(circle(3), vec![2, 3, 3, 3, 3, 3, 2]);
    }

    #[test]
    fn column_box_blur_matches_the_line_by_line_form() {
        let (w, h, r) = (150usize, 37usize, 5usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 256) as f32).collect();
        let mut dst = vec![0f32; w * h];
        let mut blocks = Vec::new();
        box_columns(&src, &mut dst, w, h, r, &mut blocks);
        for x in 0..w {
            let mut expected = vec![0f32; h];
            box_line(|i| src[i * w + x], |i, v| expected[i] = v, h, r);
            for y in 0..h {
                assert_eq!(dst[y * w + x].to_bits(), expected[y].to_bits(), "{x},{y}");
            }
        }
    }
}

mod selection_shapes {
    use pigmentra_core::selection::shapes::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2,
        pigmentra_core::document::Document,
        pigmentra_core::error::CoreError,
        pigmentra_core::layer::{Layer, LayerId},
        pigmentra_core::math::require_finite,
        pigmentra_core::selection::{ensure_working, SelectionMask},
        pigmentra_core::types::{Channel, LayerKind, Rect, Rgba8, RowOrder, TileCoord},
        pigmentra_core::Reason,
        rayon::prelude::*,
        std::collections::HashMap,
    };

    const A: Rgba8 = Rgba8::new(255, 0, 0, 255);
    const B: Rgba8 = Rgba8::new(0, 0, 255, 255);

    /// 画素 (x, y) が A（でなければ B）の画像で、(0, 0) の種からつながる A を塗りつぶす。
    /// 返すのは、選ばれた画素の数・待ちの連の数の最大・総当たり（幅優先）の答えと同じか。
    fn fill_pattern(
        w: u32,
        h: u32,
        ts: u32,
        is_a: impl Fn(u32, u32) -> bool,
    ) -> (usize, usize, bool) {
        let mut doc = Document::with_tile_size(w, h, ts).unwrap();
        let id = doc.add_layer("a").unwrap();
        for y in 0..h {
            for x in 0..w {
                doc.set_pixel(id, x, y, if is_a(x, y) { A } else { B })
                    .unwrap();
            }
        }
        let layer = doc.layer(id).unwrap();
        let reader = Reference {
            doc: &doc,
            layer: Some(layer),
            channel: Channel::Color,
        };
        let matches = |c: Rgba8| c == A;
        let filled = fill_contiguous(
            &reader,
            &matches,
            w as usize,
            h as usize,
            ts as usize,
            (0, 0),
        )
        .unwrap();
        // 総当たり: 4 近傍の幅優先
        let (wu, hu) = (w as usize, h as usize);
        let mut seen = vec![false; wu * hu];
        let mut queue = std::collections::VecDeque::from([(0usize, 0usize)]);
        seen[0] = true;
        while let Some((x, y)) = queue.pop_front() {
            let near = [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ];
            for (nx, ny) in near {
                if nx < wu && ny < hu && !seen[ny * wu + nx] && is_a(nx as u32, ny as u32) {
                    seen[ny * wu + nx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
        let same = (0..wu * hu).all(|i| filled.selected.get(i) == seen[i]);
        let count = (0..wu * hu).filter(|&i| filled.selected.get(i)).count();
        (count, filled.peak_pending, same)
    }

    /// 縞・櫛・格子・市松の入力でも、待ちの連の列は見積もりの上限（1 行に (幅 + 1) / 2 本）を超えず、答えは総当たりと同じ。
    /// 横線の行と櫛の行が並ぶ画像は、1 つの種から待ちの連が画素数の 1/4 以上まで溜まる形（96×80 で 1881〜2492 本。連ごとに印を付ける
    /// 前の、画素の番号を重ねて入れる方式では、横線と櫛の交互で 3714 本まで伸びた）。
    #[test]
    fn the_pending_runs_stay_under_the_estimate_on_stripes_combs_and_grids() {
        let (w, h) = (96u32, 80u32);
        let bound = max_pending_runs(w as usize, h as usize) as usize;
        type Pattern = Box<dyn Fn(u32, u32) -> bool>;
        let patterns: Vec<(&str, Pattern)> = vec![
            ("横線と櫛の交互", Box::new(|x, y| y % 2 == 0 || x % 2 == 0)),
            (
                "横線と縦の櫛が 3 行ごと",
                Box::new(|x, y| y % 3 == 0 || x % 2 == 0),
            ),
            ("縦縞と下の 1 行", Box::new(|x, y| y == 0 || x % 2 == 0)),
            ("横縞", Box::new(|_, y| y % 2 == 0)),
            ("格子", Box::new(|x, y| x % 3 == 0 || y % 3 == 0)),
            ("市松", Box::new(|x, y| (x + y) % 2 == 0)),
            ("全部", Box::new(|_, _| true)),
        ];
        let mut worst = 0;
        for (name, is_a) in &patterns {
            let (count, peak, same) = fill_pattern(w, h, 16, is_a);
            assert!(same, "{name}: 総当たりと違う");
            assert!(count >= 1, "{name}");
            assert!(
                peak <= bound,
                "{name}: 待ちの連 {peak} 本が上限 {bound} を超えた"
            );
            worst = worst.max(peak);
        }
        // 溜まる形は実際に溜まる（見積もりが空論でない）。上限の 1/4 以上に届く
        assert!(worst * 4 >= bound, "最大 {worst} 本、上限 {bound}");
    }

    /// 見積もりに待ちの連の列が入っている: 画素数が同じでも、列の分だけ作業の見積もりが増え、予算で断る。
    #[test]
    fn the_estimate_counts_the_pending_runs() {
        let mut doc = Document::with_tile_size(512, 512, 128).unwrap();
        let id = doc.add_layer("a").unwrap();
        doc.set_pixel(id, 0, 0, A).unwrap();
        let magic = |budget| {
            SelectionMask::magic_wand(&doc, Some(id), Channel::Color, 0, 0, 0, true, budget)
        };
        let stack = pending_bytes(512, 512) as u64;
        assert_eq!(stack, 256 * 512 * 4 * 2);
        // 印とタイルの分だけでは足りず、列の分を足すと入る
        let base = 512u64 * 512 / 8 + 16 * (128 * 128 / 8) + 128 * 128 * 4;
        assert_eq!(contiguous_bytes(512, 512, 128), (base + stack) as u128);
        assert!(matches!(
            magic(base + stack - 1),
            Err(CoreError::WorkingBudgetExceeded)
        ));
        assert!(magic(base + stack).is_ok());
        // 既定の予算（1 GiB）は 8192² を余裕で通し、16384² は通さない（選択範囲の mod の言い分と同じ）
        let budget = pigmentra_core::selection::DEFAULT_WORKING_BUDGET_BYTES as u128;
        assert!(contiguous_bytes(8192, 8192, 128) <= budget / 3);
        assert!(contiguous_bytes(12288, 12288, 128) <= budget);
        assert!(contiguous_bytes(16384, 16384, 128) > budget);
    }
}

mod skin_influence {
    use pigmentra_core::skin::influence::*;
    use pigmentra_core::skin::{demo_figure, FigureDetail};
    #[allow(unused_imports)]
    use {pigmentra_core::skin::Rig, rayon::prelude::*};

    fn figure() -> Rig {
        demo_figure(FigureDetail::SMALL)
    }

    fn bone(rig: &Rig, name: &str) -> usize {
        rig.bones().iter().position(|b| b.name == name).unwrap()
    }

    fn mesh_range(rig: &Rig, mesh: usize) -> std::ops::Range<usize> {
        let before: usize = rig.meshes()[..mesh]
            .iter()
            .map(|m| m.mesh.triangle_count())
            .sum();
        before..before + rig.meshes()[mesh].mesh.triangle_count()
    }

    #[test]
    fn a_path_names_the_bone_from_the_root_and_resolves_back() {
        let rig = figure();
        let hand = bone(&rig, "右手");
        let path = rig.bone_path(hand);
        assert_eq!(path.first().map(String::as_str), Some("腰"));
        assert_eq!(path.last().map(String::as_str), Some("右手"));
        assert_eq!(rig.resolve_bone_path(&path), Ok(hand));
        for b in 0..rig.bones().len() {
            assert_eq!(rig.resolve_bone_path(&rig.bone_path(b)), Ok(b), "骨 {b}");
        }
    }

    #[test]
    fn a_path_needs_the_upper_bones_to_match_too() {
        let rig = figure();
        // 名前だけ合う（途中の骨が違う）道は対応させない
        assert_eq!(
            rig.resolve_bone_path(&["腰", "背骨", "右手"]),
            Err(BonePathError::NotFound { at: 2 })
        );
        assert_eq!(
            rig.resolve_bone_path(&["別の根", "背骨"]),
            Err(BonePathError::NotFound { at: 0 })
        );
        assert_eq!(
            rig.resolve_bone_path::<&str>(&[]),
            Err(BonePathError::Empty)
        );
    }

    #[test]
    fn same_named_siblings_are_ambiguous() {
        use pigmentra_core::skin::{Bone, BoneTransform, RigBudget};
        let bone = |name: &str, parent: Option<u32>| Bone {
            name: name.into(),
            parent,
            rest: BoneTransform::IDENTITY,
        };
        let rig = Rig::new(
            "同名",
            vec![
                bone("根", None),
                bone("枝", Some(0)),
                bone("枝", Some(0)),
                bone("先", Some(1)),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            &RigBudget::default(),
        )
        .unwrap();
        assert_eq!(
            rig.resolve_bone_path(&["根", "枝"]),
            Err(BonePathError::Ambiguous { at: 1 })
        );
        assert_eq!(
            rig.resolve_bone_path(&["根", "枝", "先"]),
            Err(BonePathError::Ambiguous { at: 1 })
        );
        assert_eq!(rig.resolve_bone_path(&["根"]), Ok(0));
    }

    #[test]
    fn a_subtree_is_the_bone_and_all_its_descendants() {
        let rig = figure();
        let upper = bone(&rig, "右上腕");
        let on = rig.subtree(upper);
        let names: Vec<&str> = rig
            .bones()
            .iter()
            .zip(&on)
            .filter(|(_, on)| **on)
            .map(|(b, _)| b.name.as_str())
            .collect();
        assert_eq!(names, ["右上腕", "右前腕", "右手"]);
        assert!(rig.subtree(usize::MAX).iter().all(|on| !on));
        // 根の木は全部
        assert!(rig.subtree(bone(&rig, "腰")).iter().all(|on| *on));
    }

    #[test]
    fn a_rigid_mesh_weighs_one_on_its_bone_and_zero_on_the_others() {
        let rig = figure();
        let head = bone(&rig, "頭");
        let weights = rig.triangle_bone_weights(&rig.subtree(head));
        assert_eq!(weights.len(), rig.triangle_count());
        // 頭は球（メッシュ 5）で、頭の骨に固く付く
        let sphere = mesh_range(&rig, 5);
        assert!(weights[sphere.clone()]
            .iter()
            .all(|w| (*w - 1.0).abs() < 1e-6));
        assert!(
            weights[..sphere.start].iter().all(|w| *w == 0.0),
            "筒は頭の骨に付かない"
        );
        // ほかの骨だけの組では球は 0
        let chest = rig.triangle_bone_weights(&{
            let mut on = vec![false; rig.bones().len()];
            on[bone(&rig, "胸")] = true;
            on
        });
        assert!(chest[sphere].iter().all(|w| *w == 0.0));
    }

    #[test]
    fn a_smooth_tube_blends_weights_toward_the_joint() {
        let rig = figure();
        let hand = bone(&rig, "右手");
        let only_hand = {
            let mut on = vec![false; rig.bones().len()];
            on[hand] = true;
            on
        };
        let weights = rig.triangle_bone_weights(&only_hand);
        // 右腕（メッシュ 1）: 手の側の端は 1 に近く、肩の側は 0、途中は 0 と 1 の間の面がある
        let arm = mesh_range(&rig, 1);
        let slice = &weights[arm];
        assert!(slice.iter().any(|w| *w > 0.99), "手の先は手の骨");
        assert!(slice.contains(&0.0), "肩のそばは手の骨に掛からない");
        assert!(
            slice.iter().any(|w| *w > 0.0 && *w < 1.0),
            "関節のまわりは混ざる"
        );
        assert!(weights.iter().all(|w| (0.0..=1.0 + 1e-6).contains(w)));
        // 腕全体の木（上腕から下）に広げると、手だけのときより重みは減らない
        let whole = rig.triangle_bone_weights(&rig.subtree(bone(&rig, "右上腕")));
        assert!(weights.iter().zip(&whole).all(|(a, b)| *b + 1e-6 >= *a));
    }

    #[test]
    fn no_bone_selected_weighs_nothing() {
        let rig = figure();
        let weights = rig.triangle_bone_weights(&vec![false; rig.bones().len()]);
        assert!(weights.iter().all(|w| *w == 0.0));
        // 印が短くても、足りない骨は選んでいないものとして読む
        let short = rig.triangle_bone_weights(&[]);
        assert!(short.iter().all(|w| *w == 0.0));
    }
}

mod skin_merge {
    use glam::{Quat, Vec3};
    use pigmentra_core::skin::merge::*;
    use pigmentra_core::skin::{demo_figure, FigureDetail, Pose};
    #[allow(unused_imports)]
    use {
        pigmentra_core::geometry::{ModelMesh, Submesh},
        pigmentra_core::skin::{
            BlendFrame, BlendShape, Bone, Joint, Rig, RigBudget, RigError, RigMesh, Skin,
        },
        std::ops::Range,
    };

    fn figure() -> Rig {
        demo_figure(FigureDetail::SMALL)
    }

    fn deformed(rig: &Rig, pose: &Pose) -> Vec<Vec<Vec3>> {
        rig.deform(pose)
            .unwrap()
            .into_iter()
            .map(|m| m.positions)
            .collect()
    }

    fn close(a: &[Vec<Vec3>], b: &[Vec<Vec3>], k: f32) {
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert_eq!(x.len(), y.len());
            for (p, q) in x.iter().zip(y) {
                assert!((*p * k - *q).length() < 1e-4, "{p} × {k} と {q}");
            }
        }
    }

    #[test]
    fn one_whole_part_is_the_same_rig() {
        let rig = figure();
        let merged = merge(
            "合わせ",
            &[MergePart::whole(&rig)],
            None,
            &RigBudget::default(),
        )
        .unwrap();
        let m = &merged.rig;
        assert_eq!(m.name(), rig.name());
        assert_eq!(m.bones(), rig.bones());
        assert_eq!(m.meshes(), rig.meshes());
        assert_eq!(m.materials(), rig.materials());
        assert_eq!(m.rest_pose(), rig.rest_pose());
        assert_eq!(merged.parts[0].bones, 0..rig.bones().len());
        // 何かを替えた 1 つの部分は確かめ直して作るが、形は同じ
        let renamed = MergePart {
            root_name: Some("0:人形".into()),
            ..MergePart::whole(&rig)
        };
        let again = merge("合わせ", &[renamed], None, &RigBudget::default()).unwrap();
        assert_eq!(again.rig.bones()[0].name, "0:人形");
        close(
            &deformed(&rig, &rig.rest_pose()),
            &deformed(&again.rig, &again.rig.rest_pose()),
            1.0,
        );
    }

    #[test]
    fn two_parts_line_up_bones_meshes_materials_and_poses() {
        let a = figure();
        let b = figure();
        let parts = [
            MergePart {
                root_name: Some("0:人形".into()),
                ..MergePart::whole(&a)
            },
            MergePart {
                root_name: Some("1:人形".into()),
                ..MergePart::whole(&b)
            },
        ];
        let merged = merge("二体", &parts, None, &RigBudget::default()).unwrap();
        let m = &merged.rig;
        let (nb, nm) = (a.bones().len(), a.meshes().len());
        assert_eq!(m.name(), "二体");
        assert_eq!(m.bones().len(), nb * 2);
        assert_eq!(m.meshes().len(), nm * 2);
        assert_eq!(m.materials().len(), a.materials().len() * 2);
        assert_eq!(merged.parts[1].bones, nb..nb * 2);
        assert_eq!(merged.parts[1].meshes, nm..nm * 2);
        assert_eq!(m.roots().collect::<Vec<_>>(), [0, nb]);
        assert_eq!(m.bones()[nb].name, "1:人形");
        assert_eq!(
            m.bones()[nb + 1].parent,
            a.bones()[1].parent.map(|p| p + nb as u32)
        );
        // 2 つ目のメッシュのマテリアルは、2 つ目の部分のマテリアル
        let second = &m.meshes()[nm];
        assert_eq!(
            second.mesh.submeshes[0].material,
            a.meshes()[0].mesh.submeshes[0].material + a.materials().len() as i32
        );
        assert_eq!(second.node, a.meshes()[0].node.map(|n| n + nb as u32));
        assert!(second.skin.joints.iter().all(|j| j.bone as usize >= nb));
        // 名前の道は部分ごとに別
        assert_eq!(m.resolve_bone_path(&m.bone_path(nb + 3)), Ok(nb + 3));
        // 休みのポーズは並べたもの。2 つ目の部分の骨だけ動かすと、2 つ目のメッシュだけ動く
        let rest = m.rest_pose();
        assert_eq!(rest.locals.len(), nb * 2);
        assert_eq!(rest.blend_weights.len(), nm * 2);
        let before = deformed(m, &rest);
        let mut posed = rest.clone();
        let bone = (1..nb).find(|&i| a.is_deforming(i)).unwrap();
        posed.locals[nb + bone].rotation = Quat::from_rotation_z(0.8);
        let after = deformed(m, &posed);
        assert_eq!(after[..nm], before[..nm], "1 つ目はそのまま");
        assert_ne!(after[nm..], before[nm..], "2 つ目が動く");
        // 1 つの部分の形と同じ
        close(&deformed(&a, &a.rest_pose()), &before[..nm], 1.0);
    }

    #[test]
    fn a_scale_multiplies_the_shape_in_any_pose() {
        let rig = figure();
        let k = 2.5;
        let part = MergePart {
            scale: k,
            ..MergePart::whole(&rig)
        };
        let scaled = merge("倍", &[part], None, &RigBudget::default())
            .unwrap()
            .rig;
        close(
            &deformed(&rig, &rig.rest_pose()),
            &deformed(&scaled, &scaled.rest_pose()),
            k,
        );
        // 骨を回し、移動も変えたポーズ（移動は同じ倍率）
        let bone = (1..rig.bones().len())
            .find(|&i| rig.is_deforming(i))
            .unwrap();
        let mut pose = rig.rest_pose();
        pose.locals[bone].rotation = Quat::from_rotation_x(0.6);
        pose.locals[bone].translation += Vec3::new(0.01, 0.02, 0.0);
        for w in pose.blend_weights.iter_mut().flatten() {
            *w = 70.0;
        }
        let mut big = pose.clone();
        for l in &mut big.locals {
            l.translation *= k;
        }
        close(&deformed(&rig, &pose), &deformed(&scaled, &big), k);
        let bad = MergePart {
            scale: f32::NAN,
            ..MergePart::whole(&rig)
        };
        assert!(merge("x", &[bad], None, &RigBudget::default()).is_err());
    }

    #[test]
    fn picked_meshes_get_the_given_materials_and_shapes_can_be_left_out() {
        let rig = figure();
        let last = rig.meshes().len() - 1;
        let subs = rig.meshes()[last].mesh.submeshes.len();
        let part = MergePart {
            meshes: vec![MeshPick {
                mesh: last,
                materials: vec![1; subs],
            }],
            blend_shapes: false,
            ..MergePart::whole(&rig)
        };
        let merged = merge(
            "選び",
            std::slice::from_ref(&part),
            Some(vec!["A".into(), "B".into()]),
            &RigBudget::default(),
        )
        .unwrap();
        let m = &merged.rig;
        assert_eq!(m.meshes().len(), 1);
        assert_eq!(m.materials(), ["A", "B"]);
        assert!(m.meshes()[0].mesh.submeshes.iter().all(|s| s.material == 1));
        assert!(m.meshes()[0].blend_shapes.is_empty());
        assert_eq!(m.rest_pose().blend_weights, vec![Vec::<f32>::new()]);
        assert_eq!(m.bones().len(), rig.bones().len(), "骨は全部");
        // 数の合わない付け替え・無いメッシュは断る
        let wrong = MergePart {
            meshes: vec![MeshPick {
                mesh: last,
                materials: vec![0; subs + 1],
            }],
            ..part.clone()
        };
        assert!(merge("x", &[wrong], Some(vec!["A".into()]), &RigBudget::default()).is_err());
        let missing = MergePart {
            meshes: vec![MeshPick::keep(99)],
            ..part
        };
        assert!(merge("x", &[missing], None, &RigBudget::default()).is_err());
    }
}

mod skin {
    //! スキンの試験: 既知の答えのスキニング（鎖の伝わり・混ぜ・法線）、ウェイトの正規化と fallback、4 本を超える影響、BlendShape
    //! （中間のフレーム・スキニングより先）、骨の回し方、予算と壊れた入力の拒否、並列と 1 頂点ずつの式の一致、試しの人形。

    use glam::{Mat4, Quat, Vec2, Vec3};

    use pigmentra_core::geometry::Submesh;
    use pigmentra_core::skin::*;
    #[allow(unused_imports)]
    use {glam::Mat3, pigmentra_core::geometry::ModelMesh};

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    fn assert_close(a: Vec3, b: Vec3, what: &str) {
        assert!(close(a, b), "{what}: {a} と {b}");
    }

    /// 根（原点）→ 上腕（原点）→ 前腕（x = 1）の鎖と、x 軸の上の頂点のメッシュ。
    fn arm(vertices: &[(Vec3, &[(u32, f32)])]) -> Rig {
        let bones = vec![
            Bone {
                name: "根".into(),
                parent: None,
                rest: BoneTransform::IDENTITY,
            },
            Bone {
                name: "上腕".into(),
                parent: Some(0),
                rest: BoneTransform::IDENTITY,
            },
            Bone {
                name: "前腕".into(),
                parent: Some(1),
                rest: BoneTransform {
                    translation: Vec3::X,
                    ..BoneTransform::IDENTITY
                },
            },
        ];
        let mut offsets = vec![0u32];
        let mut influences = Vec::new();
        for (_, w) in vertices {
            for &(joint, weight) in *w {
                influences.push(Influence { joint, weight });
            }
            offsets.push(influences.len() as u32);
        }
        let n = vertices.len() as u32;
        let mesh = ModelMesh {
            name: "腕".into(),
            positions: vertices.iter().map(|(p, _)| *p).collect(),
            normals: vec![Vec3::Y; vertices.len()],
            uvs: Vec::new(),
            submeshes: vec![Submesh {
                material: 0,
                indices: (0..n.saturating_sub(2))
                    .flat_map(|i| [i, i + 1, i + 2])
                    .collect(),
            }],
        };
        let skin = Skin {
            joints: vec![
                Joint {
                    bone: 1,
                    bind_inverse: Mat4::IDENTITY,
                },
                Joint {
                    bone: 2,
                    bind_inverse: Mat4::from_translation(-Vec3::X),
                },
            ],
            offsets,
            influences,
            fallback: None,
        };
        Rig::new(
            "腕",
            bones,
            vec![RigMesh {
                mesh,
                skin,
                blend_shapes: Vec::new(),
                node: None,
            }],
            vec!["肌".into()],
            Vec::new(),
            &RigBudget::default(),
        )
        .unwrap()
    }

    #[test]
    fn rest_pose_keeps_the_bind_shape() {
        let rig = arm(&[
            (Vec3::new(0.5, 0.0, 0.0), &[(0, 1.0)]),
            (Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)]),
            (Vec3::new(1.2, 0.1, 0.0), &[(0, 0.5), (1, 0.5)]),
        ]);
        let posed = rig.deform(&rig.rest_pose()).unwrap();
        assert_eq!(posed[0].positions, rig.meshes()[0].mesh.positions);
        assert_eq!(posed[0].uvs, rig.meshes()[0].mesh.uvs);
        assert_eq!(posed[0].submeshes, rig.meshes()[0].mesh.submeshes);
    }

    #[test]
    fn rotating_the_forearm_moves_only_its_vertices_and_blends_at_the_elbow() {
        let rig = arm(&[
            (Vec3::new(0.5, 0.0, 0.0), &[(0, 1.0)]),
            (Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)]),
            (Vec3::new(1.2, 0.0, 0.0), &[(0, 0.5), (1, 0.5)]),
        ]);
        let mut pose = rig.rest_pose();
        pose.locals[2].rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(
            p.positions[0],
            Vec3::new(0.5, 0.0, 0.0),
            "上腕だけの頂点は動かない",
        );
        // 前腕の原点 (1, 0, 0) のまわりに 90° 回る: 前腕の空間の (0.5, 0, 0) → (0, 0.5, 0)
        assert_close(p.positions[1], Vec3::new(1.0, 0.5, 0.0), "前腕の頂点");
        // 半々: 上腕の (1.2, 0, 0) と前腕の (1, 0.2, 0) の平均
        assert_close(p.positions[2], Vec3::new(1.1, 0.1, 0.0), "肘の頂点");
        // 法線: 前腕だけの頂点は (0, 1, 0) → (−1, 0, 0)、半々は (−1, 1, 0) を正規化
        assert_close(p.normals[0], Vec3::Y, "上腕の法線");
        assert_close(p.normals[1], -Vec3::X, "前腕の法線");
        assert_close(
            p.normals[2],
            Vec3::new(-1.0, 1.0, 0.0).normalize(),
            "肘の法線",
        );
    }

    #[test]
    fn rotating_the_upper_arm_carries_the_child_bone() {
        let rig = arm(&[
            (Vec3::new(0.5, 0.0, 0.0), &[(0, 1.0)]),
            (Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)]),
        ]);
        let mut pose = rig.rest_pose();
        // y のまわりに 90°: x 軸は −z へ
        pose.locals[1].rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let world = rig.world_matrices(&pose).unwrap();
        assert_close(
            Rig::bone_origin(&world, 2),
            Vec3::new(0.0, 0.0, -1.0),
            "前腕の原点",
        );
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(p.positions[0], Vec3::new(0.0, 0.0, -0.5), "上腕の頂点");
        assert_close(
            p.positions[1],
            Vec3::new(0.0, 0.0, -1.5),
            "前腕の頂点（親の回転が伝わる）",
        );
    }

    #[test]
    fn weights_are_normalised_and_unweighted_vertices_use_the_fallback() {
        let mut rig = arm(&[
            (Vec3::new(1.2, 0.0, 0.0), &[(0, 2.0), (1, 2.0)]),
            (Vec3::new(1.5, 0.0, 0.0), &[]),
            (Vec3::new(1.5, 0.0, 0.0), &[(0, 0.0), (1, 0.0)]),
        ]);
        let skin = &rig.meshes()[0].skin;
        assert_eq!(skin.influences_of(0)[0].weight, 0.5, "和で割る");
        assert!(skin.influences_of(2).is_empty(), "0 の影響は捨てる");
        let mut pose = rig.rest_pose();
        pose.locals[2].rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(p.positions[0], Vec3::new(1.1, 0.1, 0.0), "2 と 2 は半々");
        assert_close(
            p.positions[1],
            Vec3::new(1.5, 0.0, 0.0),
            "fallback が無ければバインドのまま",
        );
        assert_close(p.positions[2], Vec3::new(1.5, 0.0, 0.0), "和が 0 も同じ");
        // fallback を前腕にすると、ウェイトの無い頂点は前腕に付いて動く
        let mut meshes = rig.meshes().to_vec();
        meshes[0].skin.fallback = Some(1);
        rig = Rig::new(
            "腕",
            rig.bones().to_vec(),
            meshes,
            vec![],
            vec![],
            &RigBudget::default(),
        )
        .unwrap();
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(p.positions[1], Vec3::new(1.0, 0.5, 0.0), "fallback の関節");
    }

    #[test]
    fn more_than_four_influences_average_all_of_them() {
        // 8 本の骨（根の子、x = 0..7 に置いた）から 1/8 ずつ。各骨を +y へ k だけ動かすと、頂点は平均の 3.5 だけ上がる
        let mut bones = vec![Bone {
            name: "根".into(),
            parent: None,
            rest: BoneTransform::IDENTITY,
        }];
        for k in 0..8 {
            bones.push(Bone {
                name: format!("骨 {k}"),
                parent: Some(0),
                rest: BoneTransform {
                    translation: Vec3::new(k as f32, 0.0, 0.0),
                    ..BoneTransform::IDENTITY
                },
            });
        }
        let joints = (0..8)
            .map(|k| Joint {
                bone: k + 1,
                bind_inverse: Mat4::from_translation(-Vec3::new(k as f32, 0.0, 0.0)),
            })
            .collect();
        let influences: Vec<Influence> = (0..8)
            .map(|k| Influence {
                joint: k,
                weight: 1.0,
            })
            .collect();
        let rig = Rig::new(
            "八本",
            bones,
            vec![RigMesh {
                mesh: ModelMesh {
                    name: "点".into(),
                    positions: vec![Vec3::new(2.0, 0.0, 0.0)],
                    ..ModelMesh::default()
                },
                skin: Skin {
                    joints,
                    offsets: vec![0, 8],
                    influences,
                    fallback: None,
                },
                blend_shapes: Vec::new(),
                node: None,
            }],
            vec![],
            vec![],
            &RigBudget::default(),
        )
        .unwrap();
        let mut pose = rig.rest_pose();
        for k in 0..8 {
            pose.locals[k + 1].translation.y = k as f32;
        }
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(p.positions[0], Vec3::new(2.0, 3.5, 0.0), "8 本の平均");
        // 予算: 1 頂点 4 本までにすると断る
        let budget = RigBudget {
            max_influences_per_vertex: 4,
            ..RigBudget::default()
        };
        let err = Rig::new(
            "八本",
            rig.bones().to_vec(),
            rig.meshes().to_vec(),
            vec![],
            vec![],
            &budget,
        )
        .unwrap_err();
        assert!(matches!(err, RigError::TooLarge { .. }), "{err}");
    }

    fn shape_rig(frames: Vec<BlendFrame>) -> Rig {
        let mut rig = arm(&[
            (Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)]),
            (Vec3::new(0.5, 0.0, 0.0), &[(0, 1.0)]),
        ]);
        let mut meshes = rig.meshes().to_vec();
        meshes[0].blend_shapes.push(BlendShape {
            name: "伸ばす".into(),
            frames,
        });
        rig = Rig::new(
            "腕",
            rig.bones().to_vec(),
            meshes,
            vec!["肌".into()],
            vec![],
            &RigBudget::default(),
        )
        .unwrap();
        rig
    }

    fn frame(weight: f32, delta: Vec3) -> BlendFrame {
        BlendFrame {
            weight,
            vertices: vec![0],
            positions: vec![delta],
            normals: Vec::new(),
        }
    }

    #[test]
    fn blend_shapes_interpolate_in_between_frames() {
        let rig = shape_rig(vec![frame(50.0, Vec3::X), frame(100.0, Vec3::Y * 2.0)]);
        let base = Vec3::new(1.5, 0.0, 0.0);
        let at = |w: f32| {
            let mut pose = rig.rest_pose();
            pose.blend_weights[0][0] = w;
            rig.deform(&pose).unwrap()[0].positions[0]
        };
        assert_close(at(0.0), base, "0");
        assert_close(
            at(25.0),
            base + Vec3::X * 0.5,
            "最初のフレームまでは 0 からの線形",
        );
        assert_close(at(50.0), base + Vec3::X, "1 つ目のフレーム");
        assert_close(at(75.0), base + Vec3::new(0.5, 1.0, 0.0), "フレームの間");
        assert_close(at(100.0), base + Vec3::Y * 2.0, "2 つ目のフレーム");
        assert_close(
            at(150.0),
            base + Vec3::new(-1.0, 4.0, 0.0),
            "外は端の区間を延ばす",
        );
        assert_eq!(rig.rest_pose().blend_weights, vec![vec![0.0]]);
        let single = shape_rig(vec![frame(100.0, Vec3::Y)]);
        let mut pose = single.rest_pose();
        pose.blend_weights[0][0] = 30.0;
        assert_close(
            single.deform(&pose).unwrap()[0].positions[0],
            base + Vec3::Y * 0.3,
            "1 フレームは比例",
        );
    }

    #[test]
    fn blend_shapes_apply_before_skinning() {
        let rig = shape_rig(vec![frame(100.0, Vec3::Y * 0.2)]);
        let mut pose = rig.rest_pose();
        pose.blend_weights[0][0] = 100.0;
        pose.locals[2].rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        // (1.5, 0.2, 0) を前腕の原点のまわりに 90° → (1 − 0.2, 0.5, 0)
        assert_close(
            rig.deform(&pose).unwrap()[0].positions[0],
            Vec3::new(0.8, 0.5, 0.0),
            "差分も骨と一緒に回る",
        );
    }

    #[test]
    fn rotating_a_bone_around_a_world_axis_follows_the_parent_rotation() {
        let rig = arm(&[(Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)])]);
        let mut pose = rig.rest_pose();
        pose.locals[1].rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let world = rig.world_matrices(&pose).unwrap();
        let before = Rig::world_rotation(&world, 2);
        let q = Quat::from_axis_angle(Vec3::Z, 0.7);
        rig.rotate_bone_world(&mut pose, &world, 2, Vec3::Z, 0.7);
        let after = Rig::world_rotation(&rig.world_matrices(&pose).unwrap(), 2);
        assert!(after.abs_diff_eq(q * before, 1e-5) || after.abs_diff_eq(-(q * before), 1e-5));
        assert!((pose.locals[2].rotation.length() - 1.0).abs() < 1e-6);
        // 範囲外の骨・0 の軸・有限でない角度は何もしない
        let keep = pose.clone();
        rig.rotate_bone_world(&mut pose, &world, 99, Vec3::Z, 1.0);
        rig.rotate_bone_world(&mut pose, &world, 1, Vec3::ZERO, 1.0);
        rig.rotate_bone_world(&mut pose, &world, 1, Vec3::Z, f32::NAN);
        assert_eq!(pose, keep);
    }

    #[test]
    fn rigid_skin_moves_the_whole_mesh_with_its_bone() {
        let bones = vec![
            Bone {
                name: "根".into(),
                parent: None,
                rest: BoneTransform::IDENTITY,
            },
            Bone {
                name: "頭".into(),
                parent: Some(0),
                rest: BoneTransform {
                    translation: Vec3::Y,
                    ..BoneTransform::IDENTITY
                },
            },
        ];
        let mesh = ModelMesh {
            name: "箱".into(),
            positions: vec![Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.5, 1.0, 0.0)],
            ..ModelMesh::default()
        };
        let rig = Rig::new(
            "頭",
            bones,
            vec![RigMesh {
                skin: Skin::rigid(1, Mat4::from_translation(-Vec3::Y), 2),
                mesh,
                blend_shapes: vec![],
                node: None,
            }],
            vec![],
            vec![],
            &RigBudget::default(),
        )
        .unwrap();
        assert!(rig.is_deforming(1) && !rig.is_deforming(0));
        let mut pose = rig.rest_pose();
        pose.locals[1].rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        pose.locals[0].translation = Vec3::new(0.0, 0.0, 2.0);
        let p = &rig.deform(&pose).unwrap()[0];
        assert_close(p.positions[0], Vec3::new(-0.5, 1.0, 2.0), "頭の上");
        assert_close(p.positions[1], Vec3::new(0.0, 1.5, 2.0), "頭の右");
    }

    #[test]
    fn broken_rigs_and_poses_are_refused() {
        let good = arm(&[
            (Vec3::new(0.5, 0.0, 0.0), &[(0, 1.0)]),
            (Vec3::new(1.5, 0.0, 0.0), &[(1, 1.0)]),
            (Vec3::new(1.2, 0.0, 0.0), &[(0, 0.5), (1, 0.5)]),
        ]);
        let make = |bones: Vec<Bone>, meshes: Vec<RigMesh>, budget: RigBudget| {
            Rig::new("x", bones, meshes, vec![], vec![], &budget)
        };
        let (bones, meshes) = (good.bones().to_vec(), good.meshes().to_vec());
        let b = RigBudget::default();
        // 親が後ろ
        let mut bad = bones.clone();
        bad[1].parent = Some(2);
        assert_eq!(
            make(bad, meshes.clone(), b).unwrap_err(),
            RigError::BadParent { bone: 1 }
        );
        // 有限でない骨
        let mut bad = bones.clone();
        bad[2].rest.translation.x = f32::NAN;
        assert!(matches!(
            make(bad, meshes.clone(), b).unwrap_err(),
            RigError::NonFinite { .. }
        ));
        // 関節の骨が範囲外・影響の関節が範囲外・並びの数が違う・負のウェイト
        let mut bad = meshes.clone();
        bad[0].skin.joints[0].bone = 7;
        assert_eq!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::BadSkin { mesh: 0 }
        );
        let mut bad = meshes.clone();
        bad[0].skin.influences[0].joint = 5;
        assert_eq!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::BadSkin { mesh: 0 }
        );
        let mut bad = meshes.clone();
        bad[0].skin.offsets.pop();
        assert_eq!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::BadSkin { mesh: 0 }
        );
        let mut bad = meshes.clone();
        bad[0].skin.influences[0].weight = -1.0;
        assert!(matches!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::NonFinite { .. }
        ));
        // 添字が範囲外のメッシュ・有限でない位置
        let mut bad = meshes.clone();
        bad[0].mesh.submeshes[0].indices[0] = 99;
        assert_eq!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::BadMesh { mesh: 0 }
        );
        let mut bad = meshes.clone();
        bad[0].mesh.positions[0].y = f32::INFINITY;
        assert!(matches!(
            make(bones.clone(), bad, b).unwrap_err(),
            RigError::NonFinite { .. }
        ));
        // BlendShape: フレームが無い・重みが増えない・頂点が範囲外
        for frames in [
            vec![],
            vec![frame(50.0, Vec3::X), frame(50.0, Vec3::X)],
            vec![frame(0.0, Vec3::X)],
            vec![BlendFrame {
                weight: 100.0,
                vertices: vec![9],
                positions: vec![Vec3::X],
                normals: vec![],
            }],
        ] {
            let mut bad = meshes.clone();
            bad[0].blend_shapes.push(BlendShape {
                name: "壊れた".into(),
                frames,
            });
            assert_eq!(
                make(bones.clone(), bad, b).unwrap_err(),
                RigError::BadBlendShape { mesh: 0, shape: 0 }
            );
        }
        // 予算
        for budget in [
            RigBudget { max_bones: 2, ..b },
            RigBudget {
                max_vertices: 2,
                ..b
            },
            RigBudget {
                max_triangles: 0,
                ..b
            },
            RigBudget {
                max_influences: 3,
                ..b
            },
            RigBudget { max_meshes: 0, ..b },
        ] {
            assert!(matches!(
                make(bones.clone(), meshes.clone(), budget).unwrap_err(),
                RigError::TooLarge { .. }
            ));
        }
        // BlendShape の数・差分の数の予算（BlendShape が 1 つ・差分が 1 つの形で、ちょうどなら通り、1 つ少ないと断る）
        let mut with_shape = meshes.clone();
        with_shape[0].blend_shapes.push(BlendShape {
            name: "形".into(),
            frames: vec![frame(100.0, Vec3::X)],
        });
        assert!(make(bones.clone(), with_shape.clone(), b).is_ok());
        for (budget, what) in [
            (
                RigBudget {
                    max_blend_shapes: 1,
                    ..b
                },
                "BlendShape",
            ),
            (
                RigBudget {
                    max_blend_offsets: 1,
                    ..b
                },
                "BlendShape の差分",
            ),
        ] {
            assert!(
                make(bones.clone(), with_shape.clone(), budget).is_ok(),
                "{what}: ちょうど上限なら通る"
            );
        }
        assert_eq!(
            make(
                bones.clone(),
                with_shape.clone(),
                RigBudget {
                    max_blend_shapes: 0,
                    ..b
                }
            )
            .unwrap_err(),
            RigError::TooLarge {
                what: "BlendShape",
                value: 1,
                limit: 0
            }
        );
        assert_eq!(
            make(
                bones.clone(),
                with_shape,
                RigBudget {
                    max_blend_offsets: 0,
                    ..b
                }
            )
            .unwrap_err(),
            RigError::TooLarge {
                what: "BlendShape の差分",
                value: 1,
                limit: 0
            }
        );
        // ポーズの形が違う・有限でない
        let mut pose = good.rest_pose();
        pose.locals.pop();
        assert_eq!(good.deform(&pose).unwrap_err(), RigError::PoseMismatch);
        let mut pose = good.rest_pose();
        pose.blend_weights[0].push(1.0);
        assert_eq!(good.deform(&pose).unwrap_err(), RigError::PoseMismatch);
        let mut pose = good.rest_pose();
        pose.locals[1].rotation.x = f32::NAN;
        assert!(matches!(
            good.deform(&pose).unwrap_err(),
            RigError::NonFinite { .. }
        ));
    }

    /// 1 頂点ずつの素朴な式（並列の塊の境目を確かめる）。
    fn reference(rig: &Rig, pose: &Pose) -> Vec<Vec<Vec3>> {
        let world = rig.world_matrices(pose).unwrap();
        rig.meshes()
            .iter()
            .zip(&pose.blend_weights)
            .map(|(m, weights)| {
                (0..m.mesh.positions.len())
                    .map(|v| {
                        let mut p = m.mesh.positions[v];
                        for (s, &w) in m.blend_shapes.iter().zip(weights) {
                            for (f, k) in s.frame_factors(w) {
                                if k == 0.0 {
                                    continue;
                                }
                                let fr = &s.frames[f];
                                if let Some(i) = fr.vertices.iter().position(|&x| x as usize == v) {
                                    p += fr.positions[i] * k;
                                }
                            }
                        }
                        let list = m.skin.influences_of(v);
                        if list.is_empty() {
                            return match m.skin.fallback {
                                Some(f) => {
                                    let j = m.skin.joints[f as usize];
                                    (world[j.bone as usize] * j.bind_inverse).transform_point3(p)
                                }
                                None => p,
                            };
                        }
                        list.iter()
                            .map(|i| {
                                let j = m.skin.joints[i.joint as usize];
                                (world[j.bone as usize] * j.bind_inverse).transform_point3(p)
                                    * i.weight
                            })
                            .sum()
                    })
                    .collect()
            })
            .collect()
    }

    fn bent(rig: &Rig) -> Pose {
        let mut pose = rig.rest_pose();
        let find = |name: &str| rig.bones().iter().position(|b| b.name == name).unwrap();
        pose.locals[find("右上腕")].rotation = Quat::from_rotation_z(-1.2);
        pose.locals[find("右前腕")].rotation = Quat::from_rotation_y(0.9);
        pose.locals[find("左太もも")].rotation = Quat::from_rotation_x(-0.8);
        pose.locals[find("背骨")].rotation = Quat::from_rotation_x(0.3);
        pose.blend_weights[0][0] = 80.0;
        let last = pose.blend_weights.len() - 1;
        pose.blend_weights[last][0] = 75.0;
        pose
    }

    #[test]
    fn parallel_deform_matches_the_per_vertex_formula_on_the_figure() {
        let rig = demo_figure(FigureDetail {
            sides: 32,
            ring_spacing: 0.005,
            head: 12,
        });
        assert!(
            rig.meshes().iter().any(|m| m.mesh.positions.len() > 4096),
            "並列の塊をまたぐ大きさ"
        );
        let pose = bent(&rig);
        let posed = rig.deform(&pose).unwrap();
        for (m, (got, want)) in posed.iter().zip(reference(&rig, &pose)).enumerate() {
            for (v, (a, b)) in got.positions.iter().zip(&want).enumerate() {
                assert!(
                    (*a - *b).length() < 1e-5,
                    "メッシュ {m} 頂点 {v}: {a} と {b}"
                );
            }
        }
    }

    #[test]
    fn demo_figure_is_well_formed() {
        let rig = demo_figure(FigureDetail::SMALL);
        assert_eq!(rig.materials(), ["肌", "顔"]);
        assert_eq!(rig.meshes().len(), 6);
        assert_eq!(rig.blend_shape_count(), 2);
        assert!(rig.roots().eq([0]));
        let posed = rig.deform(&rig.rest_pose()).unwrap();
        for (m, p) in rig.meshes().iter().zip(&posed) {
            for (a, b) in m.mesh.positions.iter().zip(&p.positions) {
                assert!(
                    (*a - *b).length() < 1e-5,
                    "{}: 休みのポーズはバインドの形",
                    m.mesh.name
                );
            }
            // 面の法線は外（頂点の法線の向き）を向く
            for t in m.mesh.submeshes[0].indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.mesh.positions[i as usize]);
                let face = (b - a).cross(c - a);
                let n = m.mesh.normals[t[0] as usize]
                    + m.mesh.normals[t[1] as usize]
                    + m.mesh.normals[t[2] as usize];
                assert!(face.dot(n) > 0.0, "{} の面が裏返っている", m.mesh.name);
            }
            assert!(m
                .mesh
                .uvs
                .iter()
                .all(|uv| uv.cmpge(Vec2::ZERO).all() && uv.cmple(Vec2::ONE).all()));
        }
        // 7 万三角形の人形
        let big = demo_figure(FigureDetail::AVATAR);
        let n = big.triangle_count();
        assert!((65_000..75_000).contains(&n), "{n} 三角形");
    }

    #[test]
    fn the_bone_under_a_triangle_is_the_strongest_weight_of_the_nearest_corner() {
        let rig = demo_figure(FigureDetail::SMALL);
        let triangles =
            pigmentra_core::geometry::model_triangles(&rig.deform(&rig.rest_pose()).unwrap())
                .unwrap();
        let find = |name: &str| rig.bones().iter().position(|b| b.name == name).unwrap();
        // 右腕の筒の手の先の三角形は「右手」、頭の球は「頭」（固く付いた fallback）
        let torso = rig.meshes()[0].mesh.triangle_count();
        let arm = rig.meshes()[1].mesh.triangle_count();
        let tip = (torso + arm - 1) as u32;
        assert_eq!(
            rig.bone_at_triangle(tip, Vec3::new(1.0, 0.0, 0.0)),
            Some(find("右手"))
        );
        let shoulder = torso as u32;
        assert_eq!(
            rig.bone_at_triangle(shoulder, Vec3::new(0.0, 1.0, 0.0)),
            Some(find("右上腕"))
        );
        let head = (triangles.len() - 1) as u32;
        assert_eq!(
            rig.bone_at_triangle(head, Vec3::new(0.2, 0.3, 0.5)),
            Some(find("頭"))
        );
        assert_eq!(
            rig.bone_at_triangle(triangles.len() as u32, Vec3::X),
            None,
            "範囲外"
        );
    }
}

mod smart_library {
    use pigmentra_core::smart_library::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::generator::{Blend, GrungePreset, Kind, NoiseBasis, Settings},
        pigmentra_core::smart::SmartMaterial,
        pigmentra_core::{
            Channel, CoreError, Document, EffectSettings, FilterSpec, FilterTarget, Rgba8,
        },
        GrungePreset as P, NoiseBasis as B,
    };

    #[test]
    fn every_entry_builds_in_both_languages_with_only_values_and_masks() {
        let mut ids = std::collections::HashSet::new();
        for e in entries() {
            assert!(ids.insert(e.id), "{}", e.id);
            for ja in [true, false] {
                let m = e.build(e.name(ja), ja).unwrap();
                assert_eq!(m.name(), e.name(ja));
                assert!(m.layers().len() >= 2, "{}", e.id);
                assert_eq!((m.width(), m.height()), (SIZE, SIZE));
                // 画素のレイヤーを持たない（値とマスクの Generator だけ）
                assert_eq!(m.pixel_bytes(), 0, "{}: 画素が入っている", e.id);
            }
        }
        assert_eq!(ids.len(), 14);
    }
}

mod surface {
    use pigmentra_core::surface::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        pigmentra_core::tile_cache::TileCell,
        pigmentra_core::types::{Rgba8, TileCoord},
        pigmentra_core::Reason,
        std::collections::HashMap,
        std::sync::Arc,
    };

    #[test]
    fn uniform_import_is_four_bytes_and_detached() {
        // C# CoreTests: 8×8・タイル 4 の面へ全画素 (17,0,0,255) のタイルを読み込むと一様（4 バイト）、呼び手の領域を後で変えても影響しない
        let mut s = Surface::new(8, 8, 4);
        let mut bytes = vec![0u8; 64];
        for p in bytes.chunks_exact_mut(4) {
            p.copy_from_slice(&[17, 0, 0, 255]);
        }
        s.import_tile(TileCoord::new(1, 0), &bytes, Growth::UNLIMITED)
            .unwrap();
        assert_eq!(s.allocated_bytes(), 4);
        bytes[0] = 88;
        assert_eq!(s.pixel(4, 0).unwrap().r, 17);
        let mut out = vec![0u8; 64];
        assert!(s.copy_tile(TileCoord::new(1, 0), &mut out).unwrap());
        out[0] = 99;
        assert_eq!(s.pixel(4, 0).unwrap().r, 17);
    }

    #[test]
    fn edge_padding_must_be_zero() {
        // C# CoreTests: 5×5・タイル 4 の (1,1) でキャンバスの外の画素に値があると断り、何も持たない
        let mut s = Surface::new(5, 5, 4);
        let mut bytes = vec![0u8; 64];
        bytes[7] = 255; // 画素 (1,0) のアルファ = キャンバスの (5,4)、外
        assert!(s
            .import_tile(TileCoord::new(1, 1), &bytes, Growth::UNLIMITED)
            .is_err());
        assert_eq!(s.tile_count(), 0);
    }

    #[test]
    fn transparent_rgb_is_kept() {
        // 無いタイル = 全バイト 0。アルファ 0 でも RGB のあるタイルは残る
        let mut s = Surface::new(16, 16, 4);
        assert!(s
            .set_pixel(1, 1, Rgba8::new(32, 64, 128, 0), Growth::UNLIMITED)
            .unwrap());
        assert_eq!(s.tile_count(), 1);
        assert_eq!(s.pixel(1, 1).unwrap(), Rgba8::new(32, 64, 128, 0));
    }

    #[test]
    fn coordinates_are_sorted_and_empty_tiles_removed() {
        // C# CoreTests: SetPixel(12,8)・(0,0) の後、(8,4) を足し (0,0) を透明にすると、そのタイルは消える
        let mut s = Surface::new(16, 16, 4);
        let red = Rgba8::new(255, 0, 0, 255);
        s.set_pixel(12, 8, red, Growth::UNLIMITED).unwrap();
        s.set_pixel(0, 0, red, Growth::UNLIMITED).unwrap();
        let snapshot = s.tile_coords();
        s.set_pixel(8, 4, red, Growth::UNLIMITED).unwrap();
        s.set_pixel(0, 0, Rgba8::TRANSPARENT, Growth::UNLIMITED)
            .unwrap();
        assert_eq!(snapshot, vec![TileCoord::new(0, 0), TileCoord::new(3, 2)]);
        assert_eq!(
            s.tile_coords(),
            vec![TileCoord::new(2, 1), TileCoord::new(3, 2)]
        );
    }

    #[test]
    fn copy_tile_pads_with_zero_and_rejects_bad_buffers() {
        // C# ChangeTrackingTests の CopyTile
        let mut s = Surface::new(20, 20, 8);
        s.set_pixel(17, 18, Rgba8::new(10, 20, 30, 40), Growth::UNLIMITED)
            .unwrap();
        for y in 0..8 {
            for x in 0..8 {
                s.set_pixel(x, y, Rgba8::new(7, 7, 7, 7), Growth::UNLIMITED)
                    .unwrap();
            }
        }
        assert_eq!(s.allocated_bytes(), 4 + 256); // (0,0) は一様に詰め直されている
        let mut buf = vec![0u8; 256];
        assert!(s.copy_tile(TileCoord::new(2, 2), &mut buf).unwrap());
        let p = ((18 - 16) * 8 + (17 - 16)) * 4;
        assert_eq!(&buf[p..p + 4], &[10, 20, 30, 40]);
        assert!(buf[(4 * 8 * 4)..].iter().all(|&b| b == 0)); // キャンバスの外（行 20〜23）は 0
        assert!(s.copy_tile(TileCoord::new(0, 0), &mut buf).unwrap());
        assert!(buf.iter().all(|&b| b == 7));
        buf.fill(0xAB);
        assert!(!s.copy_tile(TileCoord::new(1, 1), &mut buf).unwrap());
        assert!(buf.iter().all(|&b| b == 0));
        assert!(s.copy_tile(TileCoord::new(0, 0), &mut [0u8; 4]).is_err());
        assert!(s.copy_tile(TileCoord::new(3, 0), &mut buf).is_err());
    }

    #[test]
    fn budget_refuses_growth() {
        let mut s = Surface::new(16, 16, 4);
        let g = Growth {
            budget: 64,
            others: 0,
        };
        s.set_pixel(0, 0, Rgba8::new(1, 2, 3, 4), g).unwrap();
        assert_eq!(s.allocated_bytes(), 64);
        assert_eq!(
            s.set_pixel(8, 8, Rgba8::new(1, 2, 3, 4), g),
            Err(CoreError::SourceBudgetExceeded)
        );
    }
}

mod symmetry {
    use pigmentra_core::symmetry::*;
    #[allow(unused_imports)]
    use {
        glam::DVec2, pigmentra_core::error::CoreError, pigmentra_core::math::require_finite,
        pigmentra_core::Reason,
    };

    #[test]
    fn quarter_turns_are_exact_and_others_use_the_angle() {
        let s = CanvasSymmetry::new(SymmetryMode::Radial, DVec2::new(10.0, 20.0), 4).unwrap();
        let t = s.transforms().unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(t[1].map(11.0, 20.0), (10.0, 21.0)); // 90°
        assert_eq!(t[2].map(11.0, 20.0), (9.0, 20.0));
        assert_eq!(t[3].map(11.0, 20.0), (10.0, 19.0));
        let three = CanvasSymmetry::new(SymmetryMode::Radial, DVec2::ZERO, 3).unwrap();
        let (x, y) = three.transforms().unwrap()[1].map(1.0, 0.0);
        assert!((x + 0.5).abs() < 1e-12 && (y - 0.75f64.sqrt()).abs() < 1e-12);
        for tr in &t {
            let (u, v) = tr.map(3.25, -7.5);
            let (x, y) = tr.inverse(u, v);
            assert!((x - 3.25).abs() < 1e-12 && (y + 7.5).abs() < 1e-12);
        }
    }

    /// 写しの行列（中心を引いた 2×2）を、並びによらず比べられる形にする。
    fn matrices(s: &CanvasSymmetry) -> Vec<[f64; 4]> {
        let mut v: Vec<[f64; 4]> = s
            .transforms()
            .unwrap()
            .iter()
            .map(|t| t.parts().1)
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    }

    #[test]
    fn two_lines_at_90_and_0_and_four_lines_equal_the_old_vertical_horizontal_and_both() {
        for c in [DVec2::ZERO, DVec2::new(30.5, 12.0), DVec2::new(-4.0, 99.0)] {
            let same = |lines: CanvasSymmetry, old: SymmetryMode| {
                let old = CanvasSymmetry::new(old, c, 2).unwrap();
                // 係数は正確に同じ（正確な 0・±1）で、中心も同じ
                assert_eq!(matrices(&lines), matrices(&old), "{:?}", lines.angle);
                let mut a: Vec<_> = lines
                    .transforms()
                    .unwrap()
                    .iter()
                    .map(|t| t.parts())
                    .collect();
                let mut b: Vec<_> = old
                    .transforms()
                    .unwrap()
                    .iter()
                    .map(|t| t.parts())
                    .collect();
                a.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap());
                b.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap());
                assert_eq!(a, b);
            };
            same(
                CanvasSymmetry::lines(c, 2, 90.0).unwrap(),
                SymmetryMode::Vertical,
            );
            same(
                CanvasSymmetry::lines(c, 2, 0.0).unwrap(),
                SymmetryMode::Horizontal,
            );
            same(
                CanvasSymmetry::lines(c, 4, 0.0).unwrap(),
                SymmetryMode::Both,
            );
            // 向きが逆でも、-90 度・180 度・270 度でも同じ軸
            same(
                CanvasSymmetry::lines(c, 2, -90.0).unwrap(),
                SymmetryMode::Vertical,
            );
            same(
                CanvasSymmetry::lines(c, 2, 180.0).unwrap(),
                SymmetryMode::Horizontal,
            );
            same(
                CanvasSymmetry::lines(c, 2, -180.0).unwrap(),
                SymmetryMode::Horizontal,
            );
            same(
                CanvasSymmetry::lines(c, 4, 90.0).unwrap(),
                SymmetryMode::Both,
            );
        }
    }

    #[test]
    fn lines_values_are_exact_on_multiples_of_45_degrees_and_use_the_angle_elsewhere() {
        let c = DVec2::new(10.0, 20.0);
        // 45 度の鏡: x と y を入れ替える
        let diagonal = CanvasSymmetry::lines(c, 2, 45.0)
            .unwrap()
            .transforms()
            .unwrap();
        assert_eq!(diagonal.len(), 2);
        assert_eq!(diagonal[0].map(13.0, 20.0), (13.0, 20.0), "最初は恒等");
        assert_eq!(diagonal[1].map(13.0, 20.0), (10.0, 23.0));
        assert_eq!(diagonal[1].map(10.0, 25.0), (15.0, 20.0));
        // -45 度の鏡: (dx, dy) → (−dy, −dx)
        let anti = CanvasSymmetry::lines(c, 2, -45.0)
            .unwrap()
            .transforms()
            .unwrap();
        assert_eq!(anti[1].map(13.0, 20.0), (10.0, 17.0));
        // 8 本: 回転は 90 度の倍数が正確、鏡は 22.5 度おき
        let eight = CanvasSymmetry::lines(c, 8, 0.0)
            .unwrap()
            .transforms()
            .unwrap();
        assert_eq!(eight.len(), 8);
        assert_eq!(eight[1].map(11.0, 20.0), (10.0, 21.0), "回転 90 度は正確");
        assert_eq!(eight[2].map(11.0, 20.0), (9.0, 20.0));
        // 角度つきの鏡は軸の上の点を動かさず、軸に直交する点を反対側へ
        for degrees in [10.0f64, 30.0, 77.0, -123.0, 200.0] {
            let s = CanvasSymmetry::lines(c, 2, degrees).unwrap();
            let m = s.transforms().unwrap()[1];
            let (ax, ay) = (degrees.to_radians().cos(), degrees.to_radians().sin());
            let on_axis = m.map(c.x + 5.0 * ax, c.y + 5.0 * ay);
            assert!(
                (on_axis.0 - c.x - 5.0 * ax).abs() < 1e-12
                    && (on_axis.1 - c.y - 5.0 * ay).abs() < 1e-12
            );
            let across = m.map(c.x - 3.0 * ay, c.y + 3.0 * ax);
            assert!(
                (across.0 - c.x - 3.0 * ay).abs() < 1e-12
                    && (across.1 - c.y + 3.0 * ax).abs() < 1e-12
            );
        }
    }

    #[test]
    fn lines_are_distinct_and_closed_under_composition() {
        let close = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        let mul = |a: &[f64; 4], b: &[f64; 4]| {
            [
                a[0] * b[0] + a[1] * b[2],
                a[0] * b[1] + a[1] * b[3],
                a[2] * b[0] + a[3] * b[2],
                a[2] * b[1] + a[3] * b[3],
            ]
        };
        for count in (2..=16).step_by(2) {
            for degrees in [
                0.0,
                0.3 * 180.0 / std::f64::consts::PI,
                45.0,
                90.0,
                -37.5,
                360.0,
            ] {
                let s = CanvasSymmetry::lines(DVec2::new(3.0, 4.0), count, degrees).unwrap();
                let m = matrices(&s);
                assert_eq!(m.len(), count as usize, "写しは線の本数と同じ数");
                for i in 0..m.len() {
                    for j in 0..i {
                        assert!(
                            !close(&m[i], &m[j]),
                            "{count} 本 {degrees}°: {i} と {j} が同じ"
                        );
                    }
                }
                for a in &m {
                    for b in &m {
                        let ab = mul(a, b);
                        assert!(
                            m.iter().any(|c| close(c, &ab)),
                            "{count} 本 {degrees}°: 閉じない"
                        );
                    }
                }
                // 直交（逆は転置）
                for t in s.transforms().unwrap() {
                    let (u, v) = t.map(7.25, -1.5);
                    let (x, y) = t.inverse(u, v);
                    assert!((x - 7.25).abs() < 1e-12 && (y + 1.5).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn lines_refuse_odd_counts_and_bad_angles() {
        let c = DVec2::new(5.0, 5.0);
        assert!(CanvasSymmetry::lines(c, 3, 0.0).is_err(), "奇数");
        assert!(CanvasSymmetry::lines(c, 0, 0.0).is_err());
        assert!(CanvasSymmetry::lines(c, 18, 0.0).is_err(), "17 以上");
        assert!(CanvasSymmetry::lines(c, 4, f64::NAN).is_err());
        assert!(CanvasSymmetry::lines(c, 4, 360.5).is_err());
        assert!(CanvasSymmetry::lines(c, 4, -360.0).is_ok());
        assert!(CanvasSymmetry::lines(DVec2::new(f64::INFINITY, 0.0), 4, 0.0).is_err());
        // 放射状は奇数もよく、角度は写しに効かない（0 のまま）
        let mut radial = CanvasSymmetry::new(SymmetryMode::Radial, c, 5).unwrap();
        assert_eq!(radial.transforms().unwrap().len(), 5);
        radial.angle = 400.0;
        assert!(radial.validate().is_err(), "角度はどの種類でも確かめる");
        assert!(CanvasSymmetry::lines(c, 6, 15.0).unwrap().enabled());
    }

    #[test]
    fn modes_list_their_copies_and_bad_settings_are_refused() {
        let c = DVec2::new(5.0, 5.0);
        let n = |m| {
            CanvasSymmetry::new(m, c, 2)
                .unwrap()
                .transforms()
                .unwrap()
                .len()
        };
        assert_eq!(n(SymmetryMode::None), 1);
        assert_eq!(n(SymmetryMode::Vertical), 2);
        assert_eq!(n(SymmetryMode::Horizontal), 2);
        assert_eq!(n(SymmetryMode::Both), 4);
        assert_eq!(n(SymmetryMode::Radial), 2);
        assert!(CanvasSymmetry::new(SymmetryMode::Radial, c, 1).is_err());
        assert!(CanvasSymmetry::new(SymmetryMode::Radial, c, 17).is_err());
        assert!(CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(f64::NAN, 0.0), 2).is_err());
        assert!(CanvasSymmetry::new(SymmetryMode::Vertical, DVec2::new(2e7, 0.0), 2).is_err());
    }
}

mod text_layout_rules {
    use pigmentra_core::text::layout::*;
    #[allow(unused_imports)]
    use {
        harfrust::{Direction, ShaperData, UnicodeBuffer},
        pigmentra_core::error::CoreError,
        pigmentra_core::text::{TextAlign, TextSettings},
        pigmentra_core::Reason,
        skrifa::instance::{LocationRef, Size},
        skrifa::raw::TableProvider,
        skrifa::MetadataProvider,
    };

    #[test]
    fn breaks_follow_spaces_and_cjk_but_not_kinsoku() {
        assert!(allows_break(' ', 'a'));
        assert!(!allows_break('a', ' '));
        assert!(!allows_break('a', 'b'));
        assert!(allows_break('あ', 'い'));
        assert!(allows_break('a', '漢'));
        assert!(!allows_break('あ', '。'));
        assert!(!allows_break('「', 'あ'));
        assert!(!allows_break('か', 'ッ'));
        assert!(allows_break('。', 'あ'));
    }
}

mod text {
    //! 文字の塗りが、計算の道（SIMD）とスレッドの数によらず同じバイトになること。道を固定する口（`math::simd::forced`）が crate の中に
    //! しか無いので、ここに置く（値ごとの正解との照合は `tests/reference/text.rs`）。

    use pigmentra_core::math::simd::forced;
    use pigmentra_core::text::*;
    #[allow(unused_imports)]
    use {pigmentra_core::error::CoreError, pigmentra_core::types::Rgba8, pigmentra_core::Reason};

    /// 同梱のフォント（アプリの画面のフォントと同じファイル）。
    const REGULAR: &[u8] =
        include_bytes!("../../../pigmentra-app/assets/fonts/BIZUDPGothic-Regular.ttf");

    fn settings() -> TextSettings {
        let mut s = TextSettings::new(
            "あいうえお 漢字とEnglish、混ぜた文。\n二行目は右に揃える Wrap me please",
            TextFont::Bundled("biz-udpgothic-regular".into()),
            20.5,
            230.25,
        );
        s.size = 23.5;
        s.color = Rgba8::new(200, 30, 60, 220);
        s.rotation = 17.0;
        s.letter_spacing = 0.05;
        s.wrap_width = 260.0;
        s.align = TextAlign::Center;
        s
    }

    fn paint() -> Vec<u8> {
        render(&settings(), REGULAR, 0, 300, 280, 64, u64::MAX)
            .unwrap()
            .to_canvas_bytes()
    }

    #[test]
    fn every_simd_path_and_thread_count_paints_the_same_bytes() {
        let reference = paint();
        assert!(
            reference.chunks_exact(4).filter(|p| p[3] > 0).count() > 2000,
            "文字が塗られていない"
        );
        for level in forced::supported() {
            for threads in [1, 4] {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .unwrap();
                let bytes = forced::with_level(level, || pool.install(paint));
                assert!(
                    bytes == reference,
                    "道 {level:?}・スレッド {threads} で結果が違う"
                );
            }
        }
    }

    #[test]
    fn the_tile_size_does_not_change_the_pixels() {
        let s = settings();
        let a = render(&s, REGULAR, 0, 300, 280, 8, u64::MAX).unwrap();
        let b = render(&s, REGULAR, 0, 300, 280, 512, u64::MAX).unwrap();
        assert!(a.to_canvas_bytes() == b.to_canvas_bytes());
    }
}

mod tile_cache {
    use pigmentra_core::tile_cache::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::error::CoreError,
        std::collections::HashMap,
        std::fs::File,
        std::hash::{BuildHasher, Hasher},
        std::io,
        std::path::{Path, PathBuf},
        std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, RwLock, Weak},
        std::time::Duration,
    };

    /// 試験ごとの係（全体の係と分ける。裏の書き手は持たず、逃がすのは試験が呼ぶ）。
    fn cache(disk_limit: u64) -> &'static Cache {
        let c: &'static Cache = Box::leak(Box::new(Cache::new()));
        lock(&c.store).disk_limit = disk_limit;
        c
    }

    fn cell(c: &'static Cache, value: u8) -> Arc<TileCell> {
        TileCell::new_in(c, vec![value; 64]).0
    }

    #[test]
    fn evicted_contents_come_back_from_disk_byte_for_byte() {
        let c = cache(1 << 20);
        let a = cell(c, 7);
        let mut pattern: Vec<u8> = (0..64).map(|i| (i * 13 + 5) as u8).collect();
        let b = TileCell::new_in(c, pattern.clone()).0;
        assert_eq!(c.resident.load(Relaxed), 128);
        assert_eq!(c.evict_pass(0).evicted, 2);
        assert_eq!(c.resident.load(Relaxed), 0);
        assert_eq!(
            (a.residency(), b.residency()),
            ((false, true), (false, true))
        );
        assert_eq!(*b.bytes().unwrap(), pattern);
        assert_eq!(
            b.residency(),
            (true, true),
            "読み戻した後もディスクの写しは残す"
        );
        assert_eq!(*a.bytes().unwrap(), vec![7u8; 64]);
        assert_eq!(c.resident.load(Relaxed), 128);
        // 2 度目は書かずに手放すだけ（中身は変えないので写しは正しい）
        let used = lock(&c.store).used;
        assert_eq!(c.evict_pass(0).evicted, 2);
        assert_eq!(lock(&c.store).used, used);
        pattern[0] ^= 0xFF;
        assert_ne!(*b.bytes().unwrap(), pattern);
    }

    #[test]
    fn contents_being_read_are_not_evicted() {
        let c = cache(1 << 20);
        let a = cell(c, 1);
        let held = a.bytes().unwrap();
        assert_eq!(c.evict_pass(0).evicted, 0, "読んでいる間は逃がさない");
        assert_eq!(a.residency(), (true, false));
        drop(held);
        assert_eq!(c.evict_pass(0).evicted, 1);
    }

    #[test]
    fn the_oldest_contents_go_first_and_eviction_stops_at_the_target() {
        let c = cache(1 << 20);
        let cells: Vec<_> = (0..4).map(|i| cell(c, i)).collect();
        // 0 と 2 を今使う: 1 と 3 が古い
        cells[0].bytes().unwrap();
        cells[2].bytes().unwrap();
        c.clock.fetch_add(1, Relaxed);
        cells[0].bytes().unwrap();
        cells[2].bytes().unwrap();
        assert_eq!(c.evict_pass(128).evicted, 2);
        let resident: Vec<bool> = cells.iter().map(|x| x.residency().0).collect();
        assert_eq!(resident, vec![true, false, true, false]);
    }

    #[test]
    fn a_full_disk_stops_eviction_and_keeps_the_contents_in_memory() {
        let c = cache(64 * 2);
        let cells: Vec<_> = (0..3).map(|i| cell(c, i)).collect();
        let pass = c.evict_pass(0);
        assert_eq!(
            pass,
            Pass {
                evicted: 2,
                full: true
            }
        );
        assert_eq!(c.resident.load(Relaxed), 64);
        for (i, x) in cells.iter().enumerate() {
            assert_eq!(*x.bytes().unwrap(), vec![i as u8; 64]);
        }
        // 区画を手放せば次は書ける
        drop(cells);
        assert_eq!(lock(&c.store).used, 0);
        let d = cell(c, 9);
        assert_eq!(c.evict_pass(0).evicted, 1);
        assert_eq!(*d.bytes().unwrap(), vec![9u8; 64]);
    }

    #[test]
    fn after_the_disk_is_full_cells_read_back_are_still_released() {
        let c = cache(64 * 2);
        let cells: Vec<_> = (0..3).map(|i| cell(c, i)).collect();
        // 先に使った 0・1 がディスクへ出て、最後の 2 は満杯で書けずメモリに残る
        assert_eq!(
            c.evict_pass(0),
            Pass {
                evicted: 2,
                full: true
            }
        );
        assert_eq!(c.resident.load(Relaxed), 64);
        // 読み戻すと 0・1 はメモリとディスクの両方に（新しく使った）。書けない 2 が一番古い候補になる
        for (i, x) in cells.iter().enumerate().take(2) {
            assert_eq!(*x.bytes().unwrap(), vec![i as u8; 64]);
        }
        assert_eq!(c.resident.load(Relaxed), 192);
        let used = lock(&c.store).used;
        // 2 は書けないので飛ばす。それでも写しのある 0・1 は書かずに手放す（満杯で先頭が止まって、残さない）
        assert_eq!(
            c.evict_pass(0),
            Pass {
                evicted: 2,
                full: true
            }
        );
        assert_eq!(c.resident.load(Relaxed), 64);
        assert_eq!(lock(&c.store).used, used, "書き直さない");
        let state: Vec<_> = cells.iter().map(|x| x.residency()).collect();
        assert_eq!(state, vec![(false, true), (false, true), (true, false)]);
        for (i, x) in cells.iter().enumerate() {
            assert_eq!(*x.bytes().unwrap(), vec![i as u8; 64]);
        }
    }

    #[test]
    fn freed_slots_are_reused_and_dropped_cells_release_memory() {
        let c = cache(1 << 20);
        let a = cell(c, 1);
        let b = cell(c, 2);
        c.evict_pass(0);
        let end = lock(&c.store).files[0].as_ref().unwrap().end;
        assert_eq!(end, 128);
        drop(a);
        let e = cell(c, 3);
        c.evict_pass(0);
        assert_eq!(
            lock(&c.store).files[0].as_ref().unwrap().end,
            128,
            "空いた区画を使い回す"
        );
        assert_eq!(*e.bytes().unwrap(), vec![3u8; 64]);
        assert_eq!(*b.bytes().unwrap(), vec![2u8; 64]);
        drop((b, e));
        assert_eq!(c.resident.load(Relaxed), 0);
        assert_eq!(lock(&c.store).used, 0);
    }

    #[test]
    fn an_unreadable_slot_is_an_error_not_a_blank_tile() {
        let c = cache(1 << 20);
        let a = cell(c, 5);
        c.evict_pass(0);
        a.fail_reads_for_test();
        assert_eq!(a.bytes(), Err(CoreError::TileUnreadable));
        assert_eq!(a.with(|b| b[0]), Err(CoreError::TileUnreadable));
        assert!(a.is_lost());
        assert_eq!(c.read_failures.load(Relaxed), 2);
    }

    #[test]
    fn writing_a_shared_cell_copies_and_an_unshared_one_moves() {
        let c = cache(1 << 20);
        let (a, pinned) = TileCell::new_in(c, vec![4u8; 64]);
        let ptr = pinned.as_ptr();
        let other = a.clone();
        let copied = TileCell::detach(a, pinned);
        assert_ne!(copied.as_ptr(), ptr, "共有していれば複製");
        assert_eq!(*other.bytes().unwrap(), vec![4u8; 64]);
        let pinned = other.bytes().unwrap();
        let ptr = pinned.as_ptr();
        let moved = TileCell::detach(other, pinned);
        assert_eq!(moved.as_ptr(), ptr, "自分だけなら取り出す");
        // 逃がした cell も、書くときは読み戻して取り出す
        let d = TileCell::new_in(c, vec![8u8; 64]).0;
        c.evict_pass(0);
        assert_eq!(TileCell::into_vec(d).unwrap(), vec![8u8; 64]);
        drop((copied, moved));
        assert_eq!(c.resident.load(Relaxed), 0);
        assert_eq!(lock(&c.store).used, 0);
    }

    #[test]
    fn kept_cells_are_neither_counted_nor_evicted() {
        let c = cache(1 << 20);
        let kept = TileCell::build(c, vec![6u8; 64], false).0;
        let listed = cell(c, 7);
        assert_eq!(c.resident.load(Relaxed), 64);
        assert!(!kept.evict());
        assert_eq!(c.evict_pass(0).evicted, 1);
        assert_eq!(kept.residency(), (true, false));
        drop((kept, listed));
        assert_eq!(c.resident.load(Relaxed), 0);
    }

    #[test]
    fn only_cache_files_from_other_processes_are_removed() {
        let dir = std::env::temp_dir().join(format!(
            "pigmentra-cache-stale-{}-{:x}",
            std::process::id(),
            std::collections::hash_map::RandomState::new()
                .build_hasher()
                .finish()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let own = format!("{FILE_PREFIX}{}-0123456789abcdef.bin", std::process::id());
        for name in [
            "pigmentra-cache-1-0123456789abcdef.bin",
            "pigmentra-cache-999999999-fedcba9876543210.bin",
            own.as_str(),
            "pigmentra-cache-1-short.bin",
            "pigmentra-cache-x-0123456789abcdef.bin",
            "other.bin",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert_eq!(remove_stale_files(&dir), 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut want = vec![
            own,
            "other.bin".to_string(),
            "pigmentra-cache-1-short.bin".to_string(),
            "pigmentra-cache-x-0123456789abcdef.bin".to_string(),
        ];
        want.sort();
        assert_eq!(left, want);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_cache_file_has_no_name_while_it_is_open() {
        let c = cache(1 << 20);
        let a = cell(c, 1);
        c.evict_pass(0);
        let created = lock(&c.store).created.clone();
        assert_eq!(created.len(), 1);
        assert!(!created[0].exists(), "開いたらすぐ名前を消す");
        assert_eq!(*a.bytes().unwrap(), vec![1u8; 64]);
    }

    #[cfg(windows)]
    #[test]
    fn the_cache_file_disappears_when_it_is_closed() {
        let dir =
            std::env::temp_dir().join(format!("pigmentra-cache-close-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, path) = open_cache_file(&dir).unwrap();
        write_at(&file, &[1, 2, 3, 4], 0).unwrap();
        assert!(path.exists(), "開いている間は名前がある");
        drop(file);
        assert!(!path.exists(), "閉じたら消える");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_folder_takes_new_slots_and_the_old_file_closes_when_empty() {
        let c = cache(1 << 20);
        let a = cell(c, 1);
        c.evict_pass(0);
        {
            let mut store = lock(&c.store);
            store.folder = std::env::temp_dir().join(".");
            store.current = None;
        }
        let b = cell(c, 2);
        c.evict_pass(0);
        assert_eq!(lock(&c.store).files.iter().flatten().count(), 2);
        assert_eq!(*a.bytes().unwrap(), vec![1u8; 64]);
        drop(a);
        assert_eq!(
            lock(&c.store).files.iter().flatten().count(),
            1,
            "古いファイルは閉じる"
        );
        assert_eq!(*b.bytes().unwrap(), vec![2u8; 64]);
    }
}

mod types {
    use pigmentra_core::types::*;
    #[allow(unused_imports)]
    use {pigmentra_core::Reason, std::cmp::Ordering, std::fmt};

    #[test]
    fn unit_floats_become_bytes_by_clamping_and_rounding() {
        assert_eq!(unit_f32_to_byte(-0.5), 0);
        assert_eq!(unit_f32_to_byte(0.0), 0);
        assert_eq!(unit_f32_to_byte(0.5), 128);
        assert_eq!(unit_f32_to_byte(1.0), 255);
        assert_eq!(unit_f32_to_byte(2.0), 255);
        assert_eq!(unit_f32_to_byte(f32::NAN), 0);
        assert_eq!(unit_f32_to_byte(0.4 / 255.0), 0);
        assert_eq!(unit_f32_to_byte(0.6 / 255.0), 1);
        assert_eq!(
            Rgba8::from_unit_f32([0.0, 0.5, 1.0, 2.0]),
            Rgba8::new(0, 128, 255, 255)
        );
    }

    /// 列挙だったときの書き方（定数の型の match・matches!・既定値・並び）がそのまま使える。
    #[test]
    fn channel_constants_work_like_the_old_enum() {
        assert!(matches!(
            Channel::Emission,
            Channel::Color | Channel::Emission
        ));
        let name = match Channel::Height {
            Channel::Color => "c",
            Channel::Height => "h",
            _ => "other",
        };
        assert_eq!(name, "h");
        assert_eq!(Channel::default(), Channel::Color);
        assert!(Channel::Color < Channel::Emission);
        assert_eq!(Channel::from_index(64), None);
        assert!(Channel::from_index(6).is_some_and(|c| !c.is_standard()));
    }
}

mod math_simd {
    //! レーンの演算が、スカラーの式と同じ bit を出すことの試験。AVX2・SSE4.1・NEON（この CPU が持つ道）で走らせる。
    #![allow(clippy::needless_range_loop)]

    use pigmentra_core::math::simd::*;
    use pigmentra_core::math::{to_byte as scalar_to_byte, UNIT};
    #[allow(unused_imports)]
    use std::sync::atomic::{AtomicU8, Ordering};

    pub(crate) struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        }
        /// 0〜1（端の値を多めに）。
        pub fn unit(&mut self) -> f64 {
            let r = self.next();
            match r & 15 {
                0 => 0.0,
                1 => 1.0,
                2 => 0.5,
                3 => UNIT[(r >> 8) as u8 as usize],
                _ => (r >> 11) as f64 / (1u64 << 53) as f64,
            }
        }
        pub fn byte(&mut self) -> u8 {
            let r = self.next();
            match r & 7 {
                0 => 0,
                1 => 255,
                _ => (r >> 8) as u8,
            }
        }
    }

    /// 引数に使う値の一覧（NaN・無限・符号つきのゼロ・境目）。
    fn specials() -> Vec<f64> {
        let mut v = vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.5,
            -0.5,
            255.0,
            254.999999999,
            255.0000001,
            0.5 / 255.0,
            -0.5 / 255.0,
            1e-300,
            -1e-300,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            2.0,
            1.0 - f64::EPSILON,
            1.0 + f64::EPSILON,
            // 前提（0〜255 の整数・0〜1）の外: 負の値、255 や 65535 や 2³¹ を超える値、整数に丸めたとき端になる値、f64 の端
            -255.0,
            256.0,
            65535.0,
            65536.0,
            1e10,
            2_147_483_647.0,
            2_147_483_648.0,
            -2_147_483_649.0,
            4_503_599_627_370_495.5,
            4_503_599_627_370_496.0,
            -4_503_599_627_370_495.5,
            f64::MAX,
            f64::MIN,
            -f64::MIN_POSITIVE,
            // NaN のほかの形（符号つき・ペイロードつき・シグナリング）
            f64::from_bits(0xFFF8_0000_0000_0000),
            f64::from_bits(0x7FF8_0000_0000_5EED),
            f64::from_bits(0x7FF0_0000_0000_0001),
            f64::from_bits(0x7FFF_FFFF_FFFF_FFFF),
        ];
        for b in 0..=255 {
            let u = UNIT[b];
            v.extend([u, f64::from_bits(u.to_bits() + 1)]);
            if b > 0 {
                v.push(f64::from_bits(u.to_bits() - 1));
            }
            // 0.5 を足して floor する境目
            let h = (f64::from(b as u8) + 0.5) / 255.0;
            v.extend([
                h,
                f64::from_bits(h.to_bits() + 1),
                f64::from_bits(h.to_bits() - 1),
            ]);
        }
        v
    }

    fn same(a: f64, b: f64) -> bool {
        a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
    }

    unsafe fn lanes_of<V: Lanes>(values: &[f64]) -> V::F {
        V::from_fn(|k| values[k])
    }

    unsafe fn each<V: Lanes>(v: V::F, out: &mut Vec<f64>) {
        out.clear();
        out.extend((0..V::N).map(|k| V::lane(v, k)));
    }

    unsafe fn unit_matches_the_division_for_every_byte_on<V: Lanes>() {
        let mut out = Vec::new();
        let mut b = 0usize;
        while b < 256 {
            let x = V::from_fn(|k| (b + k).min(255) as f64);
            each::<V>(V::unit(x), &mut out);
            for k in 0..V::N {
                let i = (b + k).min(255);
                assert_eq!(out[k].to_bits(), UNIT[i].to_bits(), "{i}");
            }
            b += V::N;
        }
    }

    #[test]
    fn unit_matches_the_division_for_every_byte() {
        on_each_level!(unit_matches_the_division_for_every_byte_on);
        // 定数（1/255 の上の桁と残り）は、有理数の厳密な計算で 256 通りすべて割り算と同じ bit になることを確かめて決めた。ここでは実際に
        // FMA の命令を使う道（上）で確かめる。ソフトウェアの `mul_add` は環境の libm の fma に依るので使わない（MinGW の fma は厳密でない場合がある）。
    }

    unsafe fn to_byte_matches_the_scalar_on<V: Lanes>() {
        let mut rng = Rng(11);
        let mut values = specials();
        for _ in 0..20000 {
            let r = rng.next();
            values.push(match r & 3 {
                0 => (r >> 11) as f64 / (1u64 << 53) as f64,
                1 => ((r >> 11) as f64 / (1u64 << 53) as f64) * 3.0 - 1.0,
                2 => f64::from_bits(r),
                _ => (rng.byte() as f64 + 0.5) / 255.0,
            });
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i + V::N <= values.len() {
            let x = lanes_of::<V>(&values[i..]);
            each::<V>(to_byte::<V>(x), &mut out);
            for k in 0..V::N {
                assert_eq!(
                    out[k] as u8,
                    scalar_to_byte(values[i + k]),
                    "{}",
                    values[i + k]
                );
                assert_eq!(out[k], f64::from(scalar_to_byte(values[i + k])));
            }
            i += V::N;
        }
    }

    #[test]
    fn to_byte_matches_the_scalar() {
        on_each_level!(to_byte_matches_the_scalar_on);
    }

    unsafe fn arithmetic_and_comparisons_follow_the_scalar_on<V: Lanes>() {
        let values = specials();
        let mut out = Vec::new();
        let mut check =
            |name: &str, f: &dyn Fn(f64, f64) -> f64, g: &dyn Fn(V::F, V::F) -> V::F| {
                for (i, &a) in values.iter().enumerate() {
                    let pairs: Vec<(f64, f64)> = (0..V::N)
                        .map(|k| (a, values[(i * 7 + k * 13 + 1) % values.len()]))
                        .collect();
                    let x = V::from_fn(|k| pairs[k].0);
                    let y = V::from_fn(|k| pairs[k].1);
                    each::<V>(g(x, y), &mut out);
                    for (k, &(p, q)) in pairs.iter().enumerate() {
                        let want = f(p, q);
                        assert!(same(out[k], want), "{name}({p}, {q}): {} != {want}", out[k]);
                    }
                }
            };
        check("add", &|a, b| a + b, &|a, b| V::add(a, b));
        check("sub", &|a, b| a - b, &|a, b| V::sub(a, b));
        check("mul", &|a, b| a * b, &|a, b| V::mul(a, b));
        check("div", &|a, b| a / b, &|a, b| V::div(a, b));
        check("min", &|a, b| if a < b { a } else { b }, &|a, b| {
            V::min(a, b)
        });
        check("max", &|a, b| if a > b { a } else { b }, &|a, b| {
            V::max(a, b)
        });
        let sel = |m: bool| if m { 1.0 } else { 0.0 };
        let one = || V::splat(1.0);
        let zero = || V::splat(0.0);
        check("lt", &|a, b| sel(a < b), &|a, b| {
            V::select(V::lt(a, b), one(), zero())
        });
        check("le", &|a, b| sel(a <= b), &|a, b| {
            V::select(V::le(a, b), one(), zero())
        });
        check("gt", &|a, b| sel(a > b), &|a, b| {
            V::select(V::gt(a, b), one(), zero())
        });
        check("ge", &|a, b| sel(a >= b), &|a, b| {
            V::select(V::ge(a, b), one(), zero())
        });
        check("eq", &|a, b| sel(a == b), &|a, b| {
            V::select(V::eq(a, b), one(), zero())
        });
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let not_lt = |a: f64, b: f64| sel(!(a < b));
        check("not_lt", &not_lt, &|a, b| {
            V::select(V::not(V::lt(a, b)), one(), zero())
        });
        check("and", &|a, b| sel(a < b && b < 2.0), &|a, b| {
            V::select(V::and(V::lt(a, b), V::lt(b, V::splat(2.0))), one(), zero())
        });
        check("or", &|a, b| sel(a < b || b < 0.0), &|a, b| {
            V::select(V::or(V::lt(a, b), V::lt(b, V::splat(0.0))), one(), zero())
        });
        // 選ばれなかった側が NaN でも、選んだ側の値がそのまま出る
        check(
            "select_picks_one_side",
            &|a, b| if a > 0.0 { a } else { b },
            &|a, b| V::select(V::gt(a, V::splat(0.0)), a, b),
        );
        for &a in &values {
            let x = V::splat(a);
            each::<V>(V::sqrt(x), &mut out);
            assert!(out.iter().all(|&o| same(o, a.sqrt())), "sqrt {a}");
            each::<V>(V::floor(x), &mut out);
            assert!(out.iter().all(|&o| same(o, a.floor())), "floor {a}");
            each::<V>(V::abs(x), &mut out);
            assert!(out.iter().all(|&o| same(o, a.abs())), "abs {a}");
            each::<V>(V::neg(x), &mut out);
            assert!(
                out.iter()
                    .all(|&o| o.to_bits() == (-a).to_bits() || (a.is_nan() && o.is_nan())),
                "neg {a}"
            );
        }
    }

    /// 比較と選択、符号のビットだけの演算（`min`・`max`・`select`・`abs`・`neg`）は、NaN のペイロードや符号つきのゼロも含めて、
    /// スカラーの式が選ぶ側のビットがそのまま出る（`vmin`・`vmax` の NaN・±0 の扱いと取り違えていないことの確かめ）。
    unsafe fn selection_keeps_every_bit_on<V: Lanes>() {
        const SIGN: u64 = 1 << 63;
        let values = specials();
        let mut out = Vec::new();
        for (i, &a) in values.iter().enumerate() {
            let pairs: Vec<(f64, f64)> = (0..V::N)
                .map(|k| (a, values[(i * 11 + k * 5 + 3) % values.len()]))
                .collect();
            let x = V::from_fn(|k| pairs[k].0);
            let y = V::from_fn(|k| pairs[k].1);
            each::<V>(V::min(x, y), &mut out);
            for (k, &(p, q)) in pairs.iter().enumerate() {
                let want = if p < q { p } else { q };
                assert_eq!(out[k].to_bits(), want.to_bits(), "min({p}, {q})");
            }
            each::<V>(V::max(x, y), &mut out);
            for (k, &(p, q)) in pairs.iter().enumerate() {
                let want = if p > q { p } else { q };
                assert_eq!(out[k].to_bits(), want.to_bits(), "max({p}, {q})");
            }
            each::<V>(V::select(V::lt(x, y), x, y), &mut out);
            for (k, &(p, q)) in pairs.iter().enumerate() {
                let want = if p < q { p } else { q };
                assert_eq!(out[k].to_bits(), want.to_bits(), "select({p}, {q})");
            }
            each::<V>(V::abs(x), &mut out);
            for (k, &(p, _)) in pairs.iter().enumerate() {
                assert_eq!(out[k].to_bits(), p.to_bits() & !SIGN, "abs({p})");
            }
            each::<V>(V::neg(x), &mut out);
            for (k, &(p, _)) in pairs.iter().enumerate() {
                assert_eq!(out[k].to_bits(), p.to_bits() ^ SIGN, "neg({p})");
            }
        }
    }

    #[test]
    fn selection_keeps_every_bit() {
        on_each_level!(selection_keeps_every_bit_on);
    }

    unsafe fn mask_any_all_on<V: Lanes>() {
        let all_true = V::ge(V::splat(1.0), V::splat(0.0));
        let all_false = V::lt(V::splat(1.0), V::splat(0.0));
        assert!(V::any(all_true) && V::all(all_true));
        assert!(!V::any(all_false) && !V::all(all_false));
        // 1 本だけ真
        for k in 0..V::N {
            let m = V::eq(
                V::from_fn(|i| if i == k { 5.0 } else { 0.0 }),
                V::splat(5.0),
            );
            assert!(V::any(m));
            assert_eq!(V::all(m), V::N == 1);
            assert!(!V::any(V::not(V::or(m, V::not(m)))));
        }
    }

    #[test]
    fn arithmetic_and_comparisons_follow_the_scalar() {
        on_each_level!(arithmetic_and_comparisons_follow_the_scalar_on);
    }

    #[test]
    fn mask_any_all() {
        on_each_level!(mask_any_all_on);
    }

    unsafe fn pixels_round_trip_on<V: Lanes>() {
        let mut rng = Rng(5);
        for _ in 0..2000 {
            let bytes: Vec<u8> = (0..V::N * 4).map(|_| rng.byte()).collect();
            let v = V::load(&bytes);
            for c in 0..4 {
                for k in 0..V::N {
                    assert_eq!(V::lane(v[c], k), f64::from(bytes[k * 4 + c]));
                }
            }
            let mut out = vec![0xEEu8; V::N * 4 + 3];
            V::store(&mut out, v);
            assert_eq!(&out[..V::N * 4], &bytes[..]);
            assert_eq!(&out[V::N * 4..], &[0xEE; 3], "範囲の外は書かない");
            let px = [rng.byte(), rng.byte(), rng.byte(), rng.byte()];
            let s = V::splat_px(px);
            for c in 0..4 {
                for k in 0..V::N {
                    assert_eq!(V::lane(s[c], k), f64::from(px[c]));
                }
            }
        }
    }

    #[test]
    fn pixels_round_trip() {
        on_each_level!(pixels_round_trip_on);
    }

    unsafe fn integer_loads_and_stores_on<V: Lanes>() {
        let mut rng = Rng(6);
        for _ in 0..2000 {
            let u16s: Vec<u16> = (0..V::N * 4)
                .map(|_| match rng.next() & 7 {
                    0 => 0,
                    1 => 65535,
                    _ => (rng.next() >> 8) as u16,
                })
                .collect();
            let v = V::load_u16(&u16s);
            for k in 0..V::N {
                assert_eq!(V::lane(v, k), f64::from(u16s[k]));
            }
            let mut out = vec![0xBEEFu16; V::N + 2];
            V::store_u16(&mut out, v);
            assert_eq!(&out[..V::N], &u16s[..V::N]);
            assert_eq!(&out[V::N..], &[0xBEEF; 2], "範囲の外は書かない");
            // u16 × 4 チャンネル
            let px = V::load_u16x4(&u16s);
            for c in 0..4 {
                for k in 0..V::N {
                    assert_eq!(V::lane(px[c], k), f64::from(u16s[k * 4 + c]));
                }
            }
            // u16 × 4 チャンネルの書き出し（読み出しの逆）
            let mut out = vec![0xBEEFu16; V::N * 4 + 3];
            V::store_u16x4(&mut out, px);
            assert_eq!(&out[..V::N * 4], &u16s[..V::N * 4]);
            assert_eq!(&out[V::N * 4..], &[0xBEEF; 3], "範囲の外は書かない");
            // f64
            let f64s: Vec<f64> = (0..V::N).map(|_| f64::from_bits(rng.next())).collect();
            let v = V::load_f64(&f64s);
            for k in 0..V::N {
                assert_eq!(V::lane(v, k).to_bits(), f64s[k].to_bits());
            }
            let mut out = vec![f64::from_bits(0xABCD); V::N + 1];
            V::store_f64(&mut out, v);
            for k in 0..V::N {
                assert_eq!(out[k].to_bits(), f64s[k].to_bits());
            }
            assert_eq!(out[V::N].to_bits(), 0xABCD, "範囲の外は書かない");
            // u32（2³¹ 未満）
            let u32s: Vec<u32> = (0..V::N)
                .map(|_| match rng.next() & 3 {
                    0 => 0,
                    1 => 0x7FFF_FFFF,
                    _ => (rng.next() >> 33) as u32,
                })
                .collect();
            let v = V::load_u32(&u32s);
            for k in 0..V::N {
                assert_eq!(V::lane(v, k), f64::from(u32s[k]));
            }
            let mut out = vec![0xDEAD_BEEFu32; V::N + 1];
            V::store_u32(&mut out, v);
            assert_eq!(&out[..V::N], &u32s[..]);
            assert_eq!(out[V::N], 0xDEAD_BEEF, "範囲の外は書かない");
        }
    }

    #[test]
    fn integer_loads_and_stores() {
        on_each_level!(integer_loads_and_stores_on);
    }

    #[test]
    fn load_and_store_refuse_a_short_slice() {
        unsafe fn short<V: Lanes>() {
            let bytes = vec![0u8; V::N * 4 - 1];
            let r = std::panic::catch_unwind(|| {
                let _ = V::load(&bytes);
            });
            assert!(r.is_err(), "短い読み出しは範囲外を読まずに止まる");
            let mut out = vec![0u8; V::N * 4 - 1];
            let v = V::splat_px([1, 2, 3, 4]);
            let r =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| V::store(&mut out, v)));
            assert!(r.is_err(), "短い書き込みは範囲外へ書かずに止まる");
            assert!(out.iter().all(|&b| b == 0));
        }
        on_each_level!(short);
    }

    #[test]
    fn the_chosen_level_never_exceeds_the_cpu() {
        assert!(level() <= detect());
        for l in forced::supported() {
            forced::with_level(l, || assert_eq!(level(), l));
        }
    }

    /// 別の CPU の道の名前（その CPU では知らない値）。
    #[cfg(target_arch = "x86_64")]
    const FOREIGN_NAMES: &[&str] = &["neon"];
    #[cfg(not(target_arch = "x86_64"))]
    const FOREIGN_NAMES: &[&str] = &["sse41", "avx2"];

    #[test]
    fn the_request_only_narrows_the_level() {
        for detected in Level::ALL.iter().copied() {
            assert_eq!(clamp_to_request(None, detected), detected);
            assert_eq!(clamp_to_request(Some(""), detected), detected);
            assert_eq!(clamp_to_request(Some("bogus"), detected), detected);
            assert_eq!(clamp_to_request(Some("scalar"), detected), Level::Scalar);
            for &foreign in FOREIGN_NAMES {
                assert_eq!(
                    clamp_to_request(Some(foreign), detected),
                    detected,
                    "別の CPU の道 {foreign} は知らない値として無視する"
                );
            }
            for wanted in Level::ALL.iter().copied() {
                assert_eq!(
                    clamp_to_request(Some(wanted.name()), detected),
                    wanted.min(detected),
                    "{wanted:?} を {detected:?} の CPU で"
                );
                assert_eq!(
                    clamp_to_request(Some(&wanted.name().to_uppercase()), detected),
                    detected,
                    "綴りは小文字だけ"
                );
            }
        }
    }

    #[test]
    fn the_levels_of_this_cpu_are_listed_narrow_first() {
        let all = Level::ALL;
        assert_eq!(all[0], Level::Scalar);
        assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
        let names: std::collections::HashSet<_> = all.iter().map(|l| l.name()).collect();
        assert_eq!(names.len(), all.len(), "道の名前は重ならない");
        // この CPU で使える道は、一番広い道（detect()）までの全部
        let supported = forced::supported();
        assert_eq!(supported.last(), Some(&detect()));
        assert!(supported.iter().all(|l| all.contains(l)));
        // aarch64 は NEON があるので、スカラーと NEON の 2 つ
        #[cfg(target_arch = "aarch64")]
        assert_eq!(supported, vec![Level::Scalar, Level::Neon]);
    }

    /// 環境変数 `PIGMENTRA_SIMD` の値が、プロセスで選ぶ道に反映される（値を変えて回すと、道が変わる）。
    #[test]
    fn the_environment_variable_picks_the_level() {
        let wanted = std::env::var("PIGMENTRA_SIMD").ok();
        let expected = match wanted.as_deref() {
            Some("scalar") => Level::Scalar,
            Some(name) => Level::ALL
                .iter()
                .copied()
                .find(|l| l.name() == name && *l <= detect())
                .unwrap_or(detect()),
            None => detect(),
        };
        assert_eq!(from_environment(detect()), expected, "{wanted:?}");
    }
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
mod generator_ramp {
    use pigmentra_core::generator::ramp::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::curve::{Curve, CurvePoint},
        pigmentra_core::generator::mixing::{mix, LuminanceCorrection, MixMode, StopColor},
        pigmentra_core::generator::mixing::{mix_lanes, MixLanes, StopLanes},
        pigmentra_core::generator::{unit, Error},
        pigmentra_core::math::simd::{self, Lanes},
        pigmentra_core::Reason,
        pigmentra_core::{
            math::{clamp01, to_byte},
            Rgba8,
        },
    };

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
        fn byte(&mut self) -> u8 {
            (self.next() >> 8) as u8
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }
    /// `n` 個の、間隔が 0.0001 以上で 0..1 の位置（端を含むことがある）。
    fn positions(rng: &mut Rng, n: usize) -> Vec<f64> {
        loop {
            let mut v: Vec<f64> = (0..n)
                .map(|_| (rng.unit() * 1000.).round() / 1000.)
                .collect();
            if rng.below(2) == 0 {
                v[0] = 0.;
                v[n - 1] = 1.;
            }
            v.sort_by(f64::total_cmp);
            if v.windows(2).all(|w| w[1] - w[0] >= 0.0001) {
                return v;
            }
        }
    }
    fn random_ramp(rng: &mut Rng, mode: MixMode, with_segments: bool) -> Ramp {
        let nc = 2 + rng.below(6);
        let na = 2 + rng.below(5);
        let colors = positions(rng, nc)
            .into_iter()
            .map(|position| ColorStop {
                position,
                color: Rgba8::new(rng.byte(), rng.byte(), rng.byte(), rng.byte()),
                midpoint: 0.01 + 0.98 * rng.unit(),
            })
            .collect();
        let opacities = positions(rng, na)
            .into_iter()
            .map(|position| OpacityStop {
                position,
                opacity: rng.unit(),
                midpoint: 0.01 + 0.98 * rng.unit(),
            })
            .collect();
        let curve = (rng.below(2) == 0).then(|| {
            let mut points = vec![CurvePoint {
                x: 0.,
                y: rng.unit(),
            }];
            let mut x = 0.;
            while x + 0.05 < 0.9 && points.len() < 6 {
                x += 0.05 + 0.2 * rng.unit();
                if x < 0.97 {
                    points.push(CurvePoint { x, y: rng.unit() });
                }
            }
            points.push(CurvePoint {
                x: 1.,
                y: rng.unit(),
            });
            points
        });
        let mut ramp = Ramp::new(colors, opacities, curve).unwrap();
        ramp = ramp.with_mixing(mode, LuminanceCorrection::High);
        if with_segments {
            ramp = ramp
                .with_segment_curve(0, Some(Ramp::curve_from_midpoint(0.3)))
                .unwrap();
        }
        ramp
    }

    /// SIMD の道（AVX2・SSE4.1・NEON）の N 画素ぶんのランプの色は、1 画素の式とバイトまで同じ。分岐点の数・中点・値のカーブ・混色・
    /// 混合率曲線をいろいろに変え、分岐点ちょうどの入力・両端・範囲外を通る。
    #[test]
    fn lane_ramps_equal_the_scalar_evaluation_on_every_simd_level() {
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: MixLanes>() {
            let mut rng = Rng(0x5eed);
            let mut checked = 0;
            for round in 0..120 {
                let mode = MixMode::ALL[round % 3];
                let ramp = random_ramp(&mut rng, mode, round % 7 == 6);
                let mut inputs = vec![0., 1., 0.5, -0.25, 1.75, 0.0001, 0.9999];
                for s in ramp.colors().iter().map(|c| c.position) {
                    inputs.extend([s, s - 1e-9, s + 1e-9]);
                }
                for s in ramp.opacities().iter().map(|a| a.position) {
                    inputs.extend([s, s - 1e-9, s + 1e-9]);
                }
                inputs.extend((0..400).map(|_| rng.unit()));
                for scalar in [false, true] {
                    for chunk in inputs.chunks(V::N) {
                        if chunk.len() < V::N {
                            continue;
                        }
                        let lanes = ramp.evaluate_lanes::<V>(V::load_f64(chunk), scalar);
                        let mut got = [[0.; 4]; 4];
                        for (ch, lane) in lanes.into_iter().enumerate() {
                            V::store_f64(&mut got[ch], lane);
                        }
                        for k in 0..V::N {
                            let want = ramp.evaluate_unchecked(chunk[k], scalar).to_array();
                            for ch in 0..4 {
                                assert_eq!(
                                    got[ch][k] as u8,
                                    want[ch],
                                    "round {round} {mode:?} scalar {scalar} 入力 {} チャンネル {ch}",
                                    chunk[k]
                                );
                                assert_eq!(got[ch][k], f64::from(want[ch]));
                            }
                            checked += 1;
                        }
                    }
                }
            }
            assert!(checked > 20_000, "{checked}");
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }

    /// 端の色の組（同じ色どうし・黒と白・0 と 255 の成分・補色）と透明な不透明度の分岐点で、混色 3 種 × 輝度の補正 5 段階 × 混合率曲線の
    /// 有無のレーンの結果が 1 画素の式とバイトまで同じ。入力は両端・分岐点ちょうど・範囲の外と、区間をまたぐ組を含む密な掃引。
    #[test]
    fn lane_mixing_equals_the_scalar_mixing_at_the_edges() {
        #[allow(clippy::needless_range_loop)]
        unsafe fn check<V: MixLanes>() {
            let pairs = [
                ([90, 90, 90], [90, 90, 90]),
                ([200, 10, 60], [200, 10, 60]),
                ([0, 0, 0], [255, 255, 255]),
                ([255, 0, 255], [0, 255, 0]),
                ([20, 40, 220], [250, 230, 30]),
                ([0, 0, 1], [1, 0, 0]),
            ];
            let mut checked = 0;
            for (first, last) in pairs {
                let stop = |position, rgb: [u8; 3]| ColorStop {
                    position,
                    color: Rgba8::new(rgb[0], rgb[1], rgb[2], 255),
                    midpoint: 0.37,
                };
                let opacity = |position, opacity| OpacityStop {
                    position,
                    opacity,
                    midpoint: 0.5,
                };
                let base = Ramp::new(
                    vec![stop(0.0, first), stop(0.5, [128, 64, 32]), stop(1.0, last)],
                    vec![opacity(0.0, 0.0), opacity(0.6, 1.0), opacity(1.0, 0.0)],
                    None,
                )
                .unwrap();
                for mode in MixMode::ALL {
                    for correction in LuminanceCorrection::ALL {
                        for curved in [false, true] {
                            let mut ramp = base.with_mixing(mode, correction);
                            if curved {
                                ramp = ramp
                                    .with_segment_curve(1, Some(Ramp::curve_from_midpoint(0.8)))
                                    .unwrap();
                            }
                            let mut inputs = vec![-0.5, 0.0, 1.0, 1.5, 0.5, 0.6];
                            inputs.extend([0.5 - 1e-12, 0.5 + 1e-12, 1e-300, 1.0 - 1e-16]);
                            inputs.extend((0..=257).map(|k| f64::from(k) / 257.0));
                            for chunk in inputs.chunks(V::N) {
                                if chunk.len() < V::N {
                                    continue;
                                }
                                for scalar in [false, true] {
                                    let lanes =
                                        ramp.evaluate_lanes::<V>(V::load_f64(chunk), scalar);
                                    let mut got = [[0.; 4]; 4];
                                    for (ch, lane) in lanes.into_iter().enumerate() {
                                        V::store_f64(&mut got[ch], lane);
                                    }
                                    for k in 0..V::N {
                                        let want =
                                            ramp.evaluate_unchecked(chunk[k], scalar).to_array();
                                        for ch in 0..4 {
                                            assert_eq!(
                                                got[ch][k],
                                                f64::from(want[ch]),
                                                "{first:?}→{last:?} {mode:?} {correction:?} 曲線 {curved} 入力 {} チャンネル {ch}",
                                                chunk[k]
                                            );
                                        }
                                        checked += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            assert!(checked > 40_000, "{checked}");
        }
        pigmentra_core::math::simd::on_each_level!(check);
    }
}
