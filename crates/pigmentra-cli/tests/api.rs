//! 公開の API だけで試す（もとはソースの中の試験）。

mod args {
    use pigmentra_cli::args::*;
    #[allow(unused_imports)]
    use {
        pigmentra_ops::{command_spec, command_spec_by_tool, commands, CommandSpec, Lang, OpError},
        serde_json::{json, Map, Value},
        std::collections::BTreeSet,
    };

    fn no_source(_: &str) -> Result<String, OpError> {
        Err(usage_error("読めません", "cannot read"))
    }

    fn run(tokens: &[&str]) -> Result<Invocation, OpError> {
        let tokens: Vec<String> = tokens.iter().map(|t| (*t).to_owned()).collect();
        parse(&tokens, &no_source)
    }

    fn args_of(tokens: &[&str]) -> Value {
        match run(tokens).unwrap().action {
            Action::Run { args, .. } => Value::Object(args),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn flags_follow_the_schema_types() {
        // 数の欄は数、文字列の欄は数字でも文字列、真偽の欄は値なしで真
        let v = args_of(&[
            "layer.set",
            "--layer",
            "123",
            "--opacity",
            "0.5",
            "--visible",
        ]);
        assert_eq!(v, json!({"layer": "123", "opacity": 0.5, "visible": true}));
        let v = args_of(&[
            "layer.set",
            "--layer",
            "A",
            "--visible",
            "false",
            "--clipping=true",
        ]);
        assert_eq!(v, json!({"layer": "A", "visible": false, "clipping": true}));
        let v = args_of(&["layer.delete", "--layer", "A", "--confirm"]);
        assert_eq!(v, json!({"layer": "A", "confirm": true}));
        let v = args_of(&["layer.delete", "--layer", "A", "--no-confirm"]);
        assert_eq!(v, json!({"layer": "A", "confirm": false}));
    }

    #[test]
    fn nested_fields_use_dots_and_values_guess_their_type() {
        let v = args_of(&[
            "effect.add",
            "--layer",
            "A",
            "--kind",
            "blur",
            "--values.radius",
            "4",
            "--values.monochrome",
            "true",
            "--values.preset",
            "rust",
        ]);
        assert_eq!(
            v,
            json!({"layer": "A", "kind": "blur", "values": {"radius": 4, "monochrome": true, "preset": "rust"}})
        );
        let v = args_of(&[
            "layer.add",
            "--kind",
            "fill",
            "--fill.Color",
            "#ff0000",
            "--fill.Roughness",
            "#808080",
        ]);
        assert_eq!(
            v["fill"],
            json!({"Color": "#ff0000", "Roughness": "#808080"})
        );
        // JSON の塊でも渡せて、点の道と混ぜられる
        let v = args_of(&[
            "effect.add",
            "--layer",
            "A",
            "--kind",
            "blur",
            "--values",
            r#"{"radius": 2}"#,
            "--values.seed",
            "7",
        ]);
        assert_eq!(v["values"], json!({"radius": 2, "seed": 7}));
        // 色の文字列を取る欄の null（値を外す）
        let v = args_of(&["layer.set", "--layer", "A", "--fill.Color", "null"]);
        assert_eq!(v["fill"], json!({"Color": null}));
    }

    #[test]
    fn arrays_take_repeats_commas_or_json() {
        let v = args_of(&[
            "export.channels",
            "--dir",
            "out",
            "--channels",
            "Color",
            "--channels",
            "Normal,Height",
        ]);
        assert_eq!(v["channels"], json!(["Color", "Normal", "Height"]));
        let v = args_of(&[
            "export.channels",
            "--dir",
            "out",
            "--channels",
            r#"["Color"]"#,
        ]);
        assert_eq!(v["channels"], json!(["Color"]));
    }

    #[test]
    fn json_positional_and_flags_merge_with_flags_winning() {
        let v = args_of(&[
            "layer.set",
            r#"{"layer":"A","opacity":0.1}"#,
            "--opacity",
            "0.9",
        ]);
        assert_eq!(v, json!({"layer": "A", "opacity": 0.9}));
        let v = args_of(&[
            "layer.set",
            "--args",
            r#"{"layer":"A","opacity":0.1}"#,
            "--opacity",
            "0.9",
        ]);
        assert_eq!(v, json!({"layer": "A", "opacity": 0.9}));
    }

    #[test]
    fn tool_style_names_and_dashes_are_accepted() {
        let inv = run(&["layer_set", "--layer", "A", "--blend-mode", "Multiply"]).unwrap();
        assert!(
            matches!(&inv.action, Action::Run { name, args } if name == "layer.set" && args["blend_mode"] == "Multiply")
        );
    }

    #[test]
    fn mistakes_are_refused_with_a_reason() {
        for bad in [
            vec!["layer.set", "--layr", "A"],
            vec!["layer.set", "--opacity", "high", "--layer", "A"],
            vec!["layer.set", "--visible", "maybe"],
            vec!["layer.set", "--layer"],
            vec!["no.such.command"],
            vec!["--layer", "A"],
            vec!["layer.set", "{}", "{}"],
            vec!["layer.set", "[1]"],
            vec!["--file", "a.pgt", "--live", "doc.info"],
            vec!["--save", "doc.info"],
            vec!["--lang", "fr", "doc.info"],
            vec!["--timeout", "0", "doc.info"],
            vec!["commands", "extra"],
            vec!["mcp", "--file"],
            vec!["--port", "80", "doc.info"],
            vec!["--port", "abc", "doc.info"],
        ] {
            let e = run(&bad).unwrap_err();
            assert!(
                matches!(
                    e.code,
                    pigmentra_ops::ErrorCode::InvalidRequest
                        | pigmentra_ops::ErrorCode::UnknownCommand
                ),
                "{bad:?}: {e:?}"
            );
            assert!(
                !e.message.ja.is_empty() && !e.message.en.is_empty(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn globals_work_before_and_after_the_command() {
        let a = run(&["--file", "a.pgt", "--pretty", "doc.info"]).unwrap();
        let b = run(&["doc.info", "--file", "a.pgt", "--pretty"]).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.global.file.as_deref(), Some("a.pgt"));
        assert!(a.global.pretty);
        assert_eq!(run(&["--version"]).unwrap().action, Action::Version);
        assert_eq!(run(&[]).unwrap().action, Action::Help);
        assert_eq!(
            run(&["schema", "layer.set"]).unwrap().action,
            Action::Schema {
                name: Some("layer.set".into()),
                tools: false
            }
        );
        assert_eq!(
            run(&["schema", "--tools"]).unwrap().action,
            Action::Schema {
                name: None,
                tools: true
            }
        );
        assert_eq!(
            run(&["batch", "-"]).unwrap().action,
            Action::Batch {
                source: Some("-".into())
            }
        );
        assert_eq!(run(&["mcp"]).unwrap().action, Action::Mcp);
    }

    #[test]
    fn no_command_argument_uses_a_reserved_name() {
        for spec in commands() {
            let schema = spec.args_schema();
            let props = effective(&schema, &schema)
                .get("properties")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for key in props.keys() {
                assert!(
                    !RESERVED.contains(&key.as_str()),
                    "{} の引数 {key} が CLI の予約名と重なる",
                    spec.name
                );
            }
        }
    }
}
