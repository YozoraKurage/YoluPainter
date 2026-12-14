//! MCP サーバーの試験。本物の HTTP の受け口（127.0.0.1 の空いた番号）を、画面なしのホスト（起動中のアプリの代わり）を相手に立て、
//! 本物の HTTP の客で話す。2025-11-25 の `initialize` の流れと、2026-07-28 の `server/discover`・要求ごとの `_meta` の流れの両方、
//! ツールの一覧・呼び出し・画像の返事・資料の一覧と読み・誤りの形・structuredContent が出力の schema に合うことを確かめる。

mod common;

use common::*;
use pigmentra_ops::command_spec_by_tool;
use serde_json::{json, Value};

fn served(fx: &Fixture) -> Served {
    fx.project("a.pgt");
    Served::start(fx.host("a.pgt"))
}

// ───────── structuredContent は outputSchema に合う ─────────

fn violations(root: &Value, schema: &Value, value: &Value, path: &str, out: &mut Vec<String>) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let target = reference
            .strip_prefix('#')
            .and_then(|p| root.pointer(p))
            .unwrap_or_else(|| panic!("{reference} を引けない"));
        return violations(root, target, value, path, out);
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(members) = schema.get(key).and_then(Value::as_array) {
            let matched = members.iter().any(|m| {
                let mut inner = Vec::new();
                violations(root, m, value, path, &mut inner);
                inner.is_empty()
            });
            if !matched {
                out.push(format!("{path}: {key} のどれにも合わない: {value}"));
            }
            return;
        }
    }
    if let Some(members) = schema.get("allOf").and_then(Value::as_array) {
        for m in members {
            violations(root, m, value, path, out);
        }
    }
    if let Some(expected) = schema.get("const") {
        if expected != value {
            out.push(format!("{path}: {expected} のはずが {value}"));
        }
        return;
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        if !options.contains(value) {
            out.push(format!("{path}: 選択肢に無い {value}"));
        }
    }
    if let Some(ty) = schema.get("type") {
        let types: Vec<&str> = match ty {
            Value::String(t) => vec![t.as_str()],
            Value::Array(ts) => ts.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let fits = |t: &&str| match *t {
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            "number" => value.is_number(),
            "integer" => {
                value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|f| f.fract() == 0.0)
            }
            "array" => value.is_array(),
            "object" => value.is_object(),
            _ => true,
        };
        if !types.iter().any(fits) {
            out.push(format!("{path}: 型 {types:?} に合わない {value}"));
            return;
        }
    }
    if let Some(map) = value.as_object() {
        for r in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !map.contains_key(r) {
                out.push(format!("{path}: 必須の {r} が無い"));
            }
        }
        let props = schema.get("properties").and_then(Value::as_object);
        for (k, v) in map {
            match props.and_then(|p| p.get(k)) {
                Some(s) => violations(root, s, v, &format!("{path}.{k}"), out),
                None => match schema.get("additionalProperties") {
                    Some(Value::Bool(false)) => out.push(format!("{path}: 知らない欄 {k}")),
                    Some(extra) if extra.is_object() => {
                        violations(root, extra, v, &format!("{path}.{k}"), out)
                    }
                    _ => {}
                },
            }
        }
    }
    if let (Some(items), Some(list)) = (schema.get("items"), value.as_array()) {
        for (i, v) in list.iter().enumerate() {
            violations(root, items, v, &format!("{path}[{i}]"), out);
        }
    }
}

#[test]
fn structured_results_conform_to_the_output_schemas() {
    let fx = Fixture::new("schema");
    let server = served(&fx);
    let (mut mcp, _) = Mcp::legacy(server.port);
    let list = mcp.result("tools/list", json!({}));
    let schemas: std::collections::BTreeMap<String, Value> = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["name"].as_str().unwrap().to_owned(),
                t["outputSchema"].clone(),
            )
        })
        .collect();
    let path = fx.path("a.pgt").display().to_string();
    let steps: Vec<(&str, Value)> = vec![
        ("doc_info", json!({})),
        ("doc_open", json!({"path": path, "confirm": true})),
        ("set_info", json!({})),
        ("layer_get", json!({"layer": "Base"})),
        (
            "layer_add",
            json!({"kind": "fill", "name": "Wash", "fill": {"Color": "#336699"}}),
        ),
        (
            "layer_add",
            json!({"kind": "adjustment", "name": "Inv", "adjustment": {"kind": "invert"}}),
        ),
        ("layer_get", json!({"layer": "Inv"})),
        (
            "layer_set",
            json!({"layer": "Wash", "opacity": 0.5, "locks": {"pixels": true}}),
        ),
        ("layer_set", json!({"layer": "Wash", "opacity": 0.5})),
        ("layer_move", json!({"layer": "Wash", "index": 0})),
        ("mask_add", json!({"layer": "Tint"})),
        ("mask_set", json!({"layer": "Tint", "density": 0.5})),
        (
            "effect_add",
            json!({"layer": "Base", "kind": "blur", "values": {"radius": 2}}),
        ),
        ("effect_get", json!({"layer": "Base"})),
        ("layer_get", json!({"layer": "Base"})),
        ("layer_get", json!({"layer": "Tint"})),
        (
            "action_run",
            json!({"commands": [
                {"command": "layer.add", "args": {"kind": "paint", "name": "Act"}},
                {"command": "mask.add", "args": {"layer": "$created:1"}}
            ]}),
        ),
        ("effect_list_kinds", json!({})),
        ("history_info", json!({})),
        ("undo", json!({})),
        ("redo", json!({})),
        ("preview", json!({"max_edge": 16})),
        (
            "export_channels",
            json!({"dir": "out", "channels": ["Color"], "confirm": true}),
        ),
        ("export_textures", json!({"dir": "tex", "confirm": true})),
        (
            "export_psd",
            json!({"path": "x.psd", "mode": "flat", "confirm": true}),
        ),
        ("save", json!({"confirm": true})),
        ("save_as", json!({"path": "copy.pgt", "confirm": true})),
        ("mask_delete", json!({"layer": "Tint", "confirm": true})),
        ("layer_delete", json!({"layer": "Wash", "confirm": true})),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (tool, args) in steps {
        let result = mcp.call(tool, args.clone());
        assert_eq!(result["isError"], false, "{tool} {args}: {result}");
        let schema = &schemas[tool];
        let mut problems = Vec::new();
        violations(
            schema,
            schema,
            &result["structuredContent"],
            "$",
            &mut problems,
        );
        assert!(
            problems.is_empty(),
            "{tool} の structuredContent が outputSchema に合わない: {problems:#?}\n{}",
            result["structuredContent"]
        );
        // 客は、どの結果も命令の返事に戻せる
        let spec = command_spec_by_tool(tool).unwrap();
        pigmentra_mcp::client::reply_of(spec, &result)
            .unwrap_or_else(|e| panic!("{tool} の結果を返事に戻せない: {e:?}"));
        seen.insert(tool);
    }
    assert!(seen.len() >= 20, "{seen:?}");
}
