//! 公開の API だけで試す（もとはソースの中の試験）。

mod client {
    use pigmentra_mcp::client::*;
    #[allow(unused_imports)]
    use {
        bytes::Bytes,
        http_body_util::{BodyExt, Full},
        hyper::header::{ACCEPT, CONTENT_TYPE, HOST},
        hyper::Request,
        hyper_util::rt::TokioIo,
        pigmentra_mcp::PATH,
        pigmentra_ops::value::base64_encode,
        pigmentra_ops::{CommandSpec, ErrorCode, OpError, Reply},
        serde_json::{json, Value},
        std::io,
        std::net::Ipv4Addr,
    };

    #[test]
    fn headers_follow_the_version_of_each_message() {
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}});
        assert!(
            mcp_headers(&init, None).is_empty(),
            "initialize は本文でバージョンを言う"
        );
        let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
        assert!(
            mcp_headers(&list, None).is_empty(),
            "バージョンが分からなければ付けない"
        );
        assert_eq!(
            mcp_headers(&list, Some("2025-11-25")),
            [(HEADER_PROTOCOL_VERSION.to_owned(), "2025-11-25".to_owned())]
        );
        let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "layer_get", "arguments": {}, "_meta": {META_PROTOCOL_VERSION: "2026-07-28"}}});
        assert_eq!(
            mcp_headers(&call, Some("2025-11-25")),
            [
                (HEADER_PROTOCOL_VERSION.to_owned(), "2026-07-28".to_owned()),
                (HEADER_METHOD.to_owned(), "tools/call".to_owned()),
                (HEADER_NAME.to_owned(), "layer_get".to_owned()),
            ],
            "_meta のバージョンが先"
        );
        let read = json!({"jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": {"uri": "pigmentra://docs/ガイド"}});
        let headers = mcp_headers(&read, Some("2026-07-28"));
        assert_eq!(headers[2].0, HEADER_NAME);
        assert!(
            headers[2].1.starts_with("=?base64?"),
            "ASCII の外は base64 で包む"
        );
    }

    #[test]
    fn json_and_event_stream_bodies_give_their_messages() {
        let json_reply = Exchange {
            status: 200,
            content_type: Some("application/json".into()),
            body: Bytes::from_static(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#),
        };
        assert_eq!(
            messages(&json_reply).unwrap(),
            [json!({"jsonrpc":"2.0","id":1,"result":{}})]
        );
        let sse = Exchange {
            status: 200,
            content_type: Some("text/event-stream".into()),
            body: Bytes::from_static(
                b"retry: 3000\r\n\r\nevent: message\r\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"n\"}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\r\ndata: \"id\":2,\"result\":{}}\n\n",
            ),
        };
        assert_eq!(
            messages(&sse).unwrap(),
            [
                json!({"jsonrpc":"2.0","method":"n"}),
                json!({"jsonrpc":"2.0","id":2,"result":{}})
            ]
        );
        let accepted = Exchange {
            status: 202,
            content_type: None,
            body: Bytes::new(),
        };
        assert!(messages(&accepted).unwrap().is_empty());
    }
}

mod docs {
    use pigmentra_mcp::docs::*;
    #[allow(unused_imports)]
    use pigmentra_ops::Lang;

    #[test]
    fn names_resolve_with_and_without_a_language() {
        let (doc, lang, _) = find("guide").unwrap();
        assert_eq!(
            (doc.name, lang),
            ("guide", Lang::En),
            "英語があれば既定は英語"
        );
        assert_eq!(find("guide.ja").unwrap().1, Lang::Ja);
        assert_eq!(find("psd").unwrap().1, Lang::Ja, "日本語だけの文書は日本語");
        assert!(find("psd.en").is_none());
        assert!(find("nothing").is_none());
        assert!(find("guide.fr").is_none());
        assert!(find("../guide").is_none());
    }

    #[test]
    fn every_bundled_doc_is_embedded_and_nothing_else() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let left_out = ["DEVELOPMENT.md", "RELEASING.md"];
        let mut on_disk: Vec<String> = Vec::new();
        for (dir, prefix) in [(docs.clone(), ""), (docs.join("en"), "en/")] {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_file() {
                    let name = entry.file_name().into_string().unwrap();
                    if !left_out.contains(&name.as_str()) {
                        on_disk.push(format!("{prefix}{name}"));
                    }
                }
            }
        }
        let mut embedded: Vec<String> = Vec::new();
        for doc in all() {
            let file = doc.name.to_ascii_uppercase().replace('-', "_");
            if doc.ja.is_some() {
                embedded.push(format!("{file}.md"));
            }
            if doc.en.is_some() {
                embedded.push(format!("en/{file}.md"));
            }
        }
        on_disk.sort();
        embedded.sort();
        assert_eq!(on_disk, embedded, "docs/ の文書（開発用を除く）と埋め込みの一覧が合わない。crates/pigmentra-mcp/src/docs.rs に足す");
    }

    #[test]
    fn titles_come_from_the_first_heading() {
        assert_eq!(title_of("text\n# Title \nmore"), "Title");
        for doc in all() {
            let (text, _) = doc.default_text();
            assert_ne!(title_of(text), "Pigmentra", "{} に見出しがある", doc.name);
        }
    }
}

mod http {
    use hyper::header::HeaderValue;
    use pigmentra_mcp::http::*;
    #[allow(unused_imports)]
    use {
        bytes::Bytes,
        http_body_util::combinators::BoxBody,
        http_body_util::{BodyExt, Full},
        hyper::body::Incoming,
        hyper::header::{HeaderMap, CONNECTION, CONTENT_TYPE, HOST, ORIGIN},
        hyper::{Request, Response, StatusCode, Uri},
        hyper_util::rt::{TokioIo, TokioTimer},
        pigmentra_mcp::server::PigmentraMcp,
        pigmentra_mcp::PATH,
        rmcp::transport::streamable_http_server::session::never::NeverSessionManager,
        rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService},
        std::convert::Infallible,
        std::io,
        std::net::{Ipv4Addr, SocketAddr, TcpListener as StdListener},
        std::sync::atomic::{AtomicUsize, Ordering},
        std::sync::Arc,
        std::time::Duration,
        tokio::task::JoinSet,
        tokio_util::sync::CancellationToken,
    };

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                hyper::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    fn path() -> Uri {
        Uri::from_static("/mcp")
    }

    #[test]
    fn only_this_servers_host_and_origin_pass() {
        let port = 17347;
        for host in ["127.0.0.1:17347", "localhost:17347", "LocalHost:17347"] {
            assert_eq!(
                check(&headers(&[("host", host)]), &path(), port),
                Ok(()),
                "{host}"
            );
        }
        for host in [
            "127.0.0.1",
            "localhost",
            "127.0.0.1:17348",
            "evil.example:17347",
            "localhost.evil.example:17347",
            "[::1]:17347",
            "0.0.0.0:17347",
            "127.0.0.2:17347",
            "localhost:017347",
        ] {
            assert_eq!(
                check(&headers(&[("host", host)]), &path(), port),
                Err(Refusal::Host),
                "{host}"
            );
        }
        assert_eq!(
            check(&headers(&[]), &path(), port),
            Err(Refusal::Host),
            "Host が無い"
        );
        assert_eq!(
            check(
                &headers(&[("host", "127.0.0.1:17347"), ("host", "evil.example:17347")]),
                &path(),
                port
            ),
            Err(Refusal::Host),
            "Host が 2 つ"
        );
        // 絶対の形の URI の権限も確かめる
        let absolute = Uri::from_static("http://evil.example:17347/mcp");
        assert_eq!(
            check(&headers(&[("host", "127.0.0.1:17347")]), &absolute, port),
            Err(Refusal::Host)
        );
        for origin in [
            "http://127.0.0.1:17347",
            "http://localhost:17347",
            "HTTP://LOCALHOST:17347",
        ] {
            assert_eq!(
                check(
                    &headers(&[("host", "localhost:17347"), ("origin", origin)]),
                    &path(),
                    port
                ),
                Ok(()),
                "{origin}"
            );
        }
        for origin in [
            "null",
            "https://localhost:17347",
            "http://evil.example",
            "http://evil.example:17347",
            "http://localhost:3000",
            "http://localhost",
            "http://127.0.0.1:17347/",
            "",
        ] {
            assert_eq!(
                check(
                    &headers(&[("host", "localhost:17347"), ("origin", origin)]),
                    &path(),
                    port
                ),
                Err(Refusal::Origin),
                "{origin}"
            );
        }
    }
}

mod reach {
    use pigmentra_mcp::reach::*;
    #[allow(unused_imports)]
    use {
        pigmentra_ops::{ErrorCode, OpError},
        serde_json::json,
        std::time::Duration,
    };

    #[test]
    fn the_busy_status_is_the_one_the_listener_answers_with() {
        assert_eq!(hyper::StatusCode::SERVICE_UNAVAILABLE.as_u16(), BUSY_STATUS);
        let error = too_many_connections();
        assert_eq!(error.code, ErrorCode::Busy);
        assert!(
            !is_unreachable(&error),
            "つながれないのではなく、混んでいる"
        );
    }
}

mod tools {
    use pigmentra_mcp::tools::*;
    #[allow(unused_imports)]
    use {
        pigmentra_ops::{commands, CommandSpec},
        serde_json::{json, Value},
    };

    #[test]
    fn every_command_is_a_tool_with_annotations() {
        let list = tools();
        assert_eq!(list.len(), commands().len());
        for t in &list {
            let name = t["name"].as_str().unwrap();
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
                "{name}"
            );
            assert_eq!(t["inputSchema"]["type"], "object", "{name}");
            assert_eq!(t["outputSchema"]["type"], "object", "{name}");
            assert!(
                t["inputSchema"]["properties"].get("file").is_none(),
                "{name}: ファイルを直に開く引数は無い"
            );
            let a = &t["annotations"];
            assert!(
                a["readOnlyHint"].is_boolean()
                    && a["idempotentHint"].is_boolean()
                    && a["openWorldHint"] == false,
                "{name}"
            );
            assert!(!t["description"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn destructive_hints_match_the_danger_marks() {
        for spec in commands().iter() {
            let t = tool(spec);
            let a = &t["annotations"];
            if spec.read_only {
                assert_eq!(a["readOnlyHint"], true);
                assert!(
                    a.get("destructiveHint").is_none(),
                    "{}: 読むだけのツールに壊す印は付けない",
                    spec.name
                );
            } else {
                assert_eq!(a["readOnlyHint"], false);
                assert_eq!(a["destructiveHint"], spec.destructive(), "{}", spec.name);
            }
            // 壊す命令は確認の引数を持つ（列を当てる action_run は、列の中の壊す命令がそれぞれ持つ）
            if spec.danger == pigmentra_ops::Danger::PerCommand {
                assert!(t["inputSchema"]["properties"]["commands"].is_object());
            } else if spec.destructive() {
                assert!(
                    t["inputSchema"]["properties"]["confirm"].is_object(),
                    "{} に confirm",
                    spec.name
                );
            }
        }
        let names: Vec<String> = tools()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        for destructive in [
            "layer_delete",
            "mask_delete",
            "effect_delete",
            "save",
            "action_run",
        ] {
            let t = tools()
                .into_iter()
                .find(|t| t["name"] == destructive)
                .unwrap();
            assert_eq!(
                t["annotations"]["destructiveHint"], true,
                "{destructive} {names:?}"
            );
        }
        let get = tools()
            .into_iter()
            .find(|t| t["name"] == "layer_get")
            .unwrap();
        assert_eq!(get["annotations"]["readOnlyHint"], true);
    }

    #[test]
    fn the_preview_output_does_not_declare_the_image_bytes() {
        let t = tools()
            .into_iter()
            .find(|t| t["name"] == "preview")
            .unwrap();
        assert!(t["outputSchema"]["properties"].get("png").is_none());
        assert!(!t["outputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "png"));
        assert!(t["outputSchema"]["properties"]["width"].is_object());
    }
}
