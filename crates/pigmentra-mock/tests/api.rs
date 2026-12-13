//! 公開の API だけで試す（もとはソースの中の試験）。

mod args {
    use pigmentra_mock::args::*;
    #[allow(unused_imports)]
    use {
        pigmentra_app::app::Tab, pigmentra_app::lang::Lang, pigmentra_mock::scene::Scene,
        pigmentra_mock::sketches, std::path::PathBuf,
    };

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn show(list: &[&str]) -> Options {
        match parse(&args(list)).unwrap() {
            Command::Show(options) => options,
            Command::List => panic!("list"),
        }
    }

    #[test]
    fn list_needs_no_target() {
        assert_eq!(parse(&args(&["--list"])), Ok(Command::List));
    }

    #[test]
    fn panel_alone_uses_the_defaults() {
        assert_eq!(
            show(&["--panel", "layers"]),
            Options {
                target: Target::Panel(Tab::Layers),
                png: None,
                lang: Lang::Ja,
                size: [360.0, 720.0],
                scale: 1.0,
                scene: Scene::Layers,
            }
        );
    }

    #[test]
    fn every_option_is_read() {
        assert_eq!(
            show(&[
                "--panel",
                "tool_properties",
                "--png",
                "out.png",
                "--lang",
                "en",
                "--size",
                "400x800",
                "--scale",
                "1.5",
                "--scene",
                "empty",
            ]),
            Options {
                target: Target::Panel(Tab::ToolProperties),
                png: Some(PathBuf::from("out.png")),
                lang: Lang::En,
                size: [400.0, 800.0],
                scale: 1.5,
                scene: Scene::Empty,
            }
        );
    }

    #[test]
    fn every_listed_panel_name_is_accepted() {
        for tab in Tab::ALL {
            assert_eq!(show(&["--panel", tab.key()]).target, Target::Panel(tab));
        }
    }

    #[test]
    fn every_registered_sketch_name_is_accepted() {
        for sketch in sketches::SKETCHES {
            let options = show(&["--sketch", sketch.name]);
            assert_eq!(options.target, Target::Sketch(sketch.name));
            assert_eq!(options.size, [360.0, 720.0]);
        }
    }

    #[test]
    fn the_sketch_options_are_read() {
        let options = show(&[
            "--sketch", "layers-c", "--png", "out.png", "--lang", "en", "--size", "300x600",
            "--scale", "2",
        ]);
        assert_eq!(
            options,
            Options {
                target: Target::Sketch("layers-c"),
                png: Some(PathBuf::from("out.png")),
                lang: Lang::En,
                size: [300.0, 600.0],
                scale: 2.0,
                scene: Scene::Layers,
            }
        );
    }

    #[test]
    fn the_gallery_is_wider_than_a_panel_by_default() {
        assert_eq!(
            show(&["--gallery", "--png", "out.png"]),
            Options {
                target: Target::Gallery,
                png: Some(PathBuf::from("out.png")),
                lang: Lang::Ja,
                size: [640.0, 900.0],
                scale: 1.0,
                scene: Scene::Layers,
            }
        );
        assert_eq!(
            show(&["--gallery", "--size", "800x500"]).size,
            [800.0, 500.0]
        );
    }

    #[test]
    fn unknown_names_and_arguments_are_refused() {
        for bad in [
            &["--panel", "nope"][..],
            &["--sketch", "nope"],
            &["--panel", "layers", "--lang", "fr"],
            &["--panel", "layers", "--scene", "model"],
            &["--panel", "layers", "--bogus"],
            &["--gallery", "--bogus"],
            &["layers"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn two_targets_at_once_are_refused() {
        for bad in [
            &["--panel", "layers", "--gallery"][..],
            &["--gallery", "--sketch", "example-layers-a"],
            &["--panel", "layers", "--sketch", "example-layers-a"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
        // 同じ物を 2 度言うのは、そのまま
        assert!(parse(&args(&["--gallery", "--gallery"])).is_ok());
    }

    #[test]
    fn a_missing_value_or_target_is_refused() {
        for bad in [
            &[][..],
            &["--png", "out.png"],
            &["--panel"],
            &["--sketch"],
            &["--panel", "layers", "--png"],
            &["--panel", "layers", "--size"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_size_times_scale_over_the_gpu_limit_is_refused() {
        assert!(parse(&args(&[
            "--panel", "layers", "--size", "3000x200", "--scale", "8"
        ]))
        .is_err());
        assert!(parse(&args(&[
            "--panel", "layers", "--size", "1024x200", "--scale", "8"
        ]))
        .is_ok());
    }

    #[test]
    fn bad_sizes_and_scales_are_refused() {
        for size in [
            "360",
            "360x",
            "x720",
            "0x720",
            "-1x720",
            "axb",
            "360x720x1",
            "99999x720",
            "nanx5",
        ] {
            assert!(
                parse(&args(&["--panel", "layers", "--size", size])).is_err(),
                "{size}"
            );
        }
        for scale in ["0", "-1", "abc", "inf", "NaN", "100"] {
            assert!(
                parse(&args(&["--panel", "layers", "--scale", scale])).is_err(),
                "{scale}"
            );
        }
    }
}

mod gallery_icons {
    use pigmentra_mock::gallery::icons::*;
    #[allow(unused_imports)]
    use {
        egui::{pos2, vec2, Rect, Ui},
        pigmentra_app::ui::theme as t,
        pigmentra_app::ui::widgets as w,
        pigmentra_mock::gallery::{Entry, Section},
        pigmentra_mock::page::SketchCtx,
    };

    #[test]
    fn the_height_grows_as_the_width_shrinks() {
        assert!(height_at(300.0) > height_at(600.0));
        assert!(height_at(600.0) >= height_at(1200.0));
        assert!(height_at(10.0).is_finite());
    }

    #[test]
    fn names_match_the_icons_the_app_loads() {
        let source = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../pigmentra-app/src/ui/icons.rs"
        ))
        .expect("pigmentra-app の ui/icons.rs が読めない");
        let start = source.find("icon_files!(").expect("icon_files! が無い");
        let body = &source[start..];
        let end = body.find("\n);").expect("icon_files! の終わりが無い");
        let loaded: Vec<&str> = body[..end]
            .lines()
            .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
            .collect();
        assert_eq!(loaded, NAMES);
    }
}

mod gallery {
    use pigmentra_mock::gallery::*;
    #[allow(unused_imports)]
    use {
        egui::{pos2, vec2, Rect, Sense, Ui, UiBuilder},
        pigmentra_app::ui::theme as t,
        pigmentra_app::ui::widgets::{self as w, Align},
        pigmentra_mock::page::SketchCtx,
    };

    #[test]
    fn entry_names_are_unique_and_every_section_has_entries() {
        let mut seen = std::collections::HashSet::new();
        for section in sections() {
            assert!(!section.entries.is_empty(), "{}", section.title.0);
            for entry in &section.entries {
                assert!(seen.insert(entry.name), "名前が重なる: {}", entry.name);
                assert!(entry.height > 0.0, "{}", entry.name);
                assert!(!entry.note.0.is_empty() && !entry.note.1.is_empty());
            }
        }
    }

    /// 用途は見本の上の 1 行（幅 300 点）に収める。日本語は 26 字、英語は 52 字まで。
    #[test]
    fn notes_fit_one_line() {
        for section in sections() {
            for entry in &section.entries {
                assert!(entry.note.0.chars().count() <= 26, "{}", entry.name);
                assert!(entry.note.1.chars().count() <= 52, "{}", entry.name);
            }
        }
    }

    #[test]
    fn the_sections_are_the_ones_the_gallery_promises() {
        let titles: Vec<_> = sections().iter().map(|s| s.title.0).collect();
        for want in [
            "色と文字",
            "ボタンと切り替え",
            "数の入力とスライダー",
            "選びとメニュー",
            "一覧とサムネイル",
            "ウィンドウ",
            "曲線とランプ",
            "アイコン",
        ] {
            assert!(titles.contains(&want), "{want}");
        }
    }
}

mod page {
    use pigmentra_mock::page::*;
    #[allow(unused_imports)]
    use {
        egui::{Id, Rect},
        egui_dock::{DockState, TabViewer},
        pigmentra_app::app::{dock_area, dock_style, PigmentraApp, Tab},
        pigmentra_app::lang::Lang,
        pigmentra_app::state::AppState,
        pigmentra_app::ui::theme as t,
        pigmentra_mock::args::Options,
        pigmentra_mock::scene::scene_state,
        pigmentra_mock::shoot::Fit,
        std::collections::HashMap,
        std::path::Path,
    };

    #[test]
    fn values_start_at_the_default_and_keep_what_was_set() {
        let mut values = Values::default();
        assert!(values.bool("a", true));
        assert_eq!(values.float("b", 3.0), 3.0);
        assert_eq!(values.index("c", 2), 2);
        assert_eq!(values.text("d", "x"), "x");
        values.set_bool("a", false);
        values.set_float("b", 7.5);
        values.set_index("c", 0);
        values.set_text("d", "y");
        assert!(!values.bool("a", true));
        assert_eq!(values.float("b", 3.0), 7.5);
        assert_eq!(values.index("c", 2), 0);
        assert_eq!(values.text("d", "x"), "y");
        // 名前が同じでも、型の違う読みは既定に戻る（別の値を壊さない）
        assert_eq!(values.float("a", 1.0), 1.0);
    }
}

mod sketches {
    #[allow(unused_imports)]
    use pigmentra_mock::page::Draw;
    use pigmentra_mock::sketches::*;

    #[test]
    fn names_are_unique_and_callable() {
        for (i, a) in SKETCHES.iter().enumerate() {
            assert!(!a.name.is_empty() && !a.name.contains(char::is_whitespace));
            assert!(
                SKETCHES[i + 1..].iter().all(|b| b.name != a.name),
                "{}",
                a.name
            );
            assert_eq!(find(a.name).map(|s| s.name), Some(a.name));
        }
        assert!(find("nope").is_none());
    }

    #[test]
    fn the_names_do_not_collide_with_the_panel_names() {
        for sketch in SKETCHES {
            assert!(pigmentra_app::app::Tab::from_key(sketch.name).is_none());
        }
    }
}
