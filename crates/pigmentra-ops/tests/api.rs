//! 公開の API だけで試す（もとはソースの中の試験）。

mod file_host {
    use pigmentra_ops::file_host::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::{Document, EffectInputs, ImageId, ImageInput},
        pigmentra_io::{
            composite_pngs, BackupKeep, DocumentSource, Limits, Project, SaveTarget, SetSpec,
            WriterInfo,
        },
        pigmentra_ops::doc_ops::{inactive_texts, SetFacts},
        pigmentra_ops::error::{ErrorCode, OpError},
        pigmentra_ops::host::{read_only_error, OpHost, SaveJob, SetView},
        pigmentra_ops::path::PathPolicy,
        pigmentra_ops::reply::*,
        pigmentra_ops::text::Text,
        serde_json::json,
        std::collections::HashSet,
        std::path::{Path, PathBuf},
        std::sync::Arc,
    };

    /// 保存の返事の知らせは、.pgt を開く Unity のパッケージ（0.4.x まで。0.5.0 からは .pgt を開かない）が開けない版のセットだけに付き、
    /// 日英とも読み手を「0.4.x までの Unity 版」と言う（古い 0.2.0 や「Rust 版」とは言わない）。
    #[test]
    fn the_newer_version_note_names_the_unity_versions_that_cannot_open_the_file() {
        assert!(newer_version_note("Body", pigmentra_io::UNITY_NATIVE_VERSION).is_none());
        let note = newer_version_note("Body", pigmentra_io::UNITY_NATIVE_VERSION + 1).unwrap();
        for text in [&note.ja, &note.en] {
            assert!(text.contains("Body") && text.contains("0.4.x"), "{text}");
            assert!(
                !text.contains("0.2.0") && !text.contains("Rust") && !text.contains("this editor"),
                "{text}"
            );
        }
        assert!(note.ja.contains("Unity ブリッジ") && note.en.contains("Unity version"));
    }

    #[test]
    fn the_same_file_is_recognized_however_the_path_is_written() {
        let dir =
            std::env::temp_dir().join(format!("pigmentra-ops-samefile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let file = dir.join("a.pgt");
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(dir.join("b.pgt"), b"x").unwrap();
        assert!(is_same_file(&file, &file));
        assert!(is_same_file(
            &dir.join("sub").join("..").join("a.pgt"),
            &file
        ));
        assert!(is_same_file(&file, &dir.join(".").join("a.pgt")));
        assert!(
            !is_same_file(&dir.join("b.pgt"), &file),
            "中身が同じでも別のファイル"
        );
        assert!(!is_same_file(&dir.join("c.pgt"), &file), "まだ無いファイル");
        // まだ無いファイルどうしも、上のフォルダの書き方の違いは畳む
        assert!(is_same_file(
            &dir.join("sub").join("..").join("gone.pgt"),
            &dir.join("gone.pgt")
        ));
        assert!(!is_same_file(
            &dir.join("sub").join("gone.pgt"),
            &dir.join("gone.pgt")
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, dir.join("dirlink")).unwrap();
            std::os::unix::fs::symlink(&file, dir.join("filelink.pgt")).unwrap();
            std::fs::hard_link(&file, dir.join("hard.pgt")).unwrap();
            assert!(is_same_file(&dir.join("dirlink").join("a.pgt"), &file));
            assert!(is_same_file(&dir.join("filelink.pgt"), &file));
            assert!(is_same_file(&dir.join("hard.pgt"), &file));
        }
        #[cfg(windows)]
        assert!(is_same_file(
            &PathBuf::from(file.to_string_lossy().to_uppercase()),
            &file
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod path {
    use pigmentra_ops::path::*;
    #[allow(unused_imports)]
    use {
        pigmentra_ops::error::{ErrorCode, OpError},
        serde_json::json,
        std::path::{Component, Path, PathBuf},
    };

    fn policy() -> PathPolicy {
        PathPolicy::new(std::env::temp_dir().join("pigmentra-ops-policy")).unwrap()
    }

    #[test]
    fn relative_paths_start_at_the_working_folder() {
        let p = policy();
        assert_eq!(
            p.resolve("a/b.pgt").unwrap(),
            p.base().join("a").join("b.pgt")
        );
        assert_eq!(p.resolve("./a.pgt").unwrap(), p.base().join("a.pgt"));
        // 中で .. を使って戻っても、外へ出なければよい
        assert_eq!(p.resolve("a/../b.pgt").unwrap(), p.base().join("b.pgt"));
    }

    #[test]
    fn climbing_out_of_the_working_folder_is_refused_with_a_reason() {
        let p = policy();
        for bad in ["../x.pgt", "a/../../x.pgt", "..", "a/../.."] {
            let e = p.resolve(bad).unwrap_err();
            assert_eq!(e.code, ErrorCode::PathRefused, "{bad}");
            assert!(
                e.message.ja.contains("外へ出ます") && e.message.en.contains("leaves"),
                "{bad}"
            );
        }
    }

    #[test]
    fn absolute_paths_are_allowed_as_given_and_odd_forms_are_refused() {
        let p = policy();
        let abs = std::env::temp_dir().join("elsewhere").join("x.pgt");
        assert_eq!(p.resolve(abs.to_str().unwrap()).unwrap(), abs);
        for bad in ["", ".", "./", "a\0b"] {
            assert_eq!(
                p.resolve(bad).unwrap_err().code,
                ErrorCode::PathRefused,
                "{bad:?}"
            );
        }
    }
}

mod preview {
    use pigmentra_ops::preview::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::{Channel, Document},
        pigmentra_ops::command::PreviewArgs,
        pigmentra_ops::error::{ErrorCode, OpError},
        pigmentra_ops::host::SetView,
        pigmentra_ops::refs::{channel_name, resolve_channel},
        pigmentra_ops::reply::{PreviewInfo, Reply},
        pigmentra_ops::value::Bytes,
        serde_json::json,
    };

    #[test]
    fn the_size_fits_the_longest_side_and_never_enlarges() {
        assert_eq!(fit(100, 50, 200), (100, 50));
        assert_eq!(fit(100, 50, 100), (100, 50));
        assert_eq!(fit(1000, 500, 100), (100, 50));
        assert_eq!(fit(500, 1000, 100), (50, 100));
        assert_eq!(fit(1000, 3, 100), (100, 1));
        assert_eq!(fit(1024, 1024, 1), (1, 1));
    }

    #[test]
    fn a_whole_number_shrink_is_the_plain_average() {
        // 4x2 → 2x1: 左の 2x2 の平均と右の 2x2 の平均（不透明）
        let mut src = Vec::new();
        for y in 0..2u8 {
            for x in 0..4u8 {
                src.extend_from_slice(&[x * 10 + y, 100, 200, 255]);
            }
        }
        let out = shrink(&src, 4, 2, 2, 1);
        // R: (0 + 10 + 1 + 11) / 4 = 5.5 → 6、(20 + 30 + 21 + 31) / 4 = 25.5 → 26
        assert_eq!(out, vec![6, 100, 200, 255, 26, 100, 200, 255]);
    }

    #[test]
    fn transparent_pixels_do_not_darken_the_color_of_an_edge() {
        // 2x1 → 1x1: 不透明の赤と、透明（RGB は 0）
        let src = [255, 0, 0, 255, 0, 0, 0, 0];
        let out = shrink(&src, 2, 1, 1, 1);
        assert_eq!(out, vec![255, 0, 0, 128]);
        // 全部透明なら RGB は 0
        assert_eq!(
            shrink(&[9, 9, 9, 0, 9, 9, 9, 0], 2, 1, 1, 1),
            vec![0, 0, 0, 0]
        );
    }

    #[test]
    fn a_fractional_shrink_weights_the_edge_pixels_by_their_overlap() {
        // 3x1 → 2x1: 出力の 0 番は元の [0, 1.5)、1 番は [1.5, 3)
        let px = |v: u8| [v, v, v, 255];
        let src: Vec<u8> = [px(0), px(90), px(180)].concat();
        let out = shrink(&src, 3, 1, 2, 1);
        // 0 番: (0 * 1 + 90 * 0.5) / 1.5 = 30、1 番: (90 * 0.5 + 180 * 1) / 1.5 = 150
        assert_eq!(out[0], 30);
        assert_eq!(out[4], 150);
    }

    #[test]
    fn png_round_trips_and_stores_the_top_row_first() {
        let (w, h) = (3u32, 2u32);
        let bottom_up: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 + 3) as u8).collect();
        let png = encode_png(&bottom_up, w, h).unwrap();
        let (dw, dh, back) = decode_png(&png).unwrap();
        assert_eq!((dw, dh), (w, h));
        assert_eq!(back, bottom_up);
    }
}

mod refs {
    use pigmentra_ops::refs::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::effects::FilterId,
        pigmentra_core::{BlendMode, Channel, Document, LayerId, LayerKind},
        pigmentra_ops::command::Command,
        pigmentra_ops::error::{ErrorCode, Noun, OpError},
        pigmentra_ops::reply::Reply,
        serde_json::json,
    };

    fn doc() -> Document {
        let mut doc = Document::new(8, 8).unwrap();
        doc.add_layer("a").unwrap();
        doc.add_layer("b").unwrap();
        doc.add_layer("b").unwrap();
        doc
    }

    #[test]
    fn layers_resolve_by_id_then_name_and_ambiguity_lists_candidates() {
        let doc = doc();
        let a = doc.layers()[0].id();
        assert_eq!(resolve_layer(&doc, &a.to_string()).unwrap(), a);
        assert_eq!(resolve_layer(&doc, "a").unwrap(), a);
        let e = resolve_layer(&doc, "b").unwrap_err();
        assert_eq!(e.code, ErrorCode::Ambiguous);
        assert_eq!(e.data.unwrap()["candidates"].as_array().unwrap().len(), 2);
        assert_eq!(
            resolve_layer(&doc, "zzz").unwrap_err().code,
            ErrorCode::NotFound
        );
        // 32 桁の 16 進でも、その ID のレイヤーが無ければ名前として探す
        assert_eq!(
            resolve_layer(&doc, &"1".repeat(32)).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn channels_resolve_by_name_case_insensitive_and_number() {
        let doc = doc();
        assert_eq!(resolve_channel(&doc, "Color").unwrap(), Channel::Color);
        assert_eq!(
            resolve_channel(&doc, "roughness").unwrap(),
            Channel::Roughness
        );
        assert_eq!(resolve_channel(&doc, "4").unwrap(), Channel::Normal);
        let e = resolve_channel(&doc, "Gloss").unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
        assert!(e.data.unwrap()["channels"].as_array().unwrap().len() >= 6);
        assert_eq!(
            resolve_channel(&doc, "40").unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn blend_modes_accept_name_variants() {
        assert_eq!(parse_blend("Multiply").unwrap(), BlendMode::Multiply);
        assert_eq!(parse_blend("color_dodge").unwrap(), BlendMode::ColorDodge);
        assert_eq!(parse_blend("pass through").unwrap(), BlendMode::PassThrough);
        assert_eq!(
            parse_blend("nope").unwrap_err().code,
            ErrorCode::InvalidValue
        );
    }

    #[test]
    fn names_and_ids_are_checked() {
        assert!(check_layer_name("ok").is_ok());
        assert!(check_layer_name("").is_err());
        assert!(check_layer_name("a\nb").is_err());
        assert!(check_layer_name(&"x".repeat(257)).is_err());
        assert!(parse_id(&"a".repeat(32)).is_some());
        assert!(parse_id(&"0".repeat(32)).is_none());
        assert!(parse_id("xyz").is_none());
        assert!(parse_filter_id("xyz").is_err());
    }
}

mod text {
    use pigmentra_ops::text::*;
    #[allow(unused_imports)]
    use {
        schemars::JsonSchema,
        serde::{Deserialize, Serialize},
    };

    fn vars(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    /// 環境変数の言語は、上書き → `LC_ALL` → `LC_MESSAGES` → `LANG` の順で、読めない値は飛ばす。
    #[test]
    fn variables_are_read_in_order_and_unreadable_values_are_skipped() {
        assert_eq!(Lang::from_vars(vars(&[])), None);
        assert_eq!(
            Lang::from_vars(vars(&[("LANG", "ja_JP.UTF-8")])),
            Some(Lang::Ja)
        );
        assert_eq!(
            Lang::from_vars(vars(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")])),
            Some(Lang::En)
        );
        assert_eq!(
            Lang::from_vars(vars(&[("LC_MESSAGES", "ja"), ("LANG", "en")])),
            Some(Lang::Ja)
        );
        assert_eq!(
            Lang::from_vars(vars(&[("PIGMENTRA_LANG", "en"), ("LC_ALL", "ja_JP")])),
            Some(Lang::En)
        );
        // `C`・空・知らない言語は手がかりにならず、次の変数へ進む
        for unknown in ["C", "C.UTF-8", "POSIX", "", "fr_FR.UTF-8"] {
            let get = |name: &str| match name {
                "LC_ALL" => Some(unknown.to_owned()),
                "LANG" => Some("ja_JP".to_owned()),
                _ => None,
            };
            assert_eq!(Lang::from_vars(get), Some(Lang::Ja), "{unknown:?}");
        }
        assert_eq!(Lang::from_vars(vars(&[("LANG", "C.UTF-8")])), None);
    }

    /// 上書きだけ・ロケールだけを分けて読める（Windows は上書きのあと、OS の表示言語を見て、ロケールの変数は見ない）。
    #[test]
    fn the_override_and_the_locale_variables_can_be_read_apart() {
        let both = &[("PIGMENTRA_LANG", "en"), ("LANG", "ja_JP.UTF-8")];
        assert_eq!(Lang::from_override(vars(both)), Some(Lang::En));
        assert_eq!(Lang::from_locale_vars(vars(both)), Some(Lang::Ja));
        assert_eq!(Lang::from_override(vars(&[("LANG", "ja_JP")])), None);
        assert_eq!(
            Lang::from_locale_vars(vars(&[("PIGMENTRA_LANG", "ja")])),
            None
        );
    }
}

mod value {
    use pigmentra_ops::value::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::effects::catalog::ParamValue,
        pigmentra_core::Rgba8,
        schemars::{json_schema, JsonSchema, Schema, SchemaGenerator},
        serde::{Deserialize, Deserializer, Serialize, Serializer},
        std::borrow::Cow,
    };

    #[test]
    fn base64_round_trips_every_tail_length() {
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let text = base64_encode(&data);
            assert_eq!(text.len() % 4, 0);
            assert_eq!(base64_decode(&text).unwrap(), data, "{len}");
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
        assert!(base64_decode("TQ=").is_none());
        assert!(base64_decode("T===").is_none());
        assert!(base64_decode("TQ==TQ==").is_none());
        assert!(base64_decode("T!==").is_none());
    }

    #[test]
    fn colors_parse_and_print() {
        assert_eq!(parse_color("#ff8000"), Some(Rgba8::new(255, 128, 0, 255)));
        assert_eq!(parse_color("FF800040"), Some(Rgba8::new(255, 128, 0, 64)));
        assert_eq!(format_color(Rgba8::new(255, 128, 0, 255)), "#ff8000");
        assert_eq!(format_color(Rgba8::new(1, 2, 3, 4)), "#01020304");
        for bad in ["", "#fff", "#12345", "#gg0000", "#1234567", "red"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn values_keep_integers_as_integers_and_refuse_other_json() {
        assert_eq!(serde_json::to_string(&Value::Number(4.0)).unwrap(), "4");
        assert_eq!(serde_json::to_string(&Value::Number(0.25)).unwrap(), "0.25");
        assert_eq!(serde_json::to_string(&Value::Bool(true)).unwrap(), "true");
        assert_eq!(
            serde_json::from_str::<Value>("\"x\"").unwrap(),
            Value::Text("x".into())
        );
        assert_eq!(
            serde_json::from_str::<Value>("3").unwrap(),
            Value::Number(3.0)
        );
        for bad in ["null", "[1]", "{}"] {
            assert!(serde_json::from_str::<Value>(bad).is_err(), "{bad}");
        }
    }
}
