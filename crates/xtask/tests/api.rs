//! 公開の API だけで試す（もとはソースの中の試験）。

mod root {
    use pigmentra_update::{LINUX_ARCHIVE, LINUX_ARM_ARCHIVE};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use xtask::*;
    #[allow(unused_imports)]
    use {
        ed25519_dalek::{Signer, SigningKey},
        pigmentra_update::{
            asset_name, asset_url, check_public_key, is_archive_target, is_beta_version, sha256,
            Asset, Envelope, Manifest, Transport, UpdateClient, MACOS_ARCHIVE, MAX_ASSET,
            MAX_METADATA, RELEASE_BASE, TARGETS, UPDATER_FILE, UPDATER_SCHEMA, WINDOWS_ARCHIVE,
            WINDOWS_INSTALLER,
        },
        semver::Version,
        std::{
            env,
            error::Error,
            fs::{self, File, OpenOptions},
            io::{Read, Write},
            path::{Path, PathBuf},
            process::Command,
        },
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let p = root().join("target/xtask-tests").join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    /// 配布物の名前ごとに、名前そのものを中身にした試験用の元ファイル（`dir/src` の下。`docs/en/…` のフォルダも作る）。
    fn fake_payload(dir: &Path, target: &str) -> Vec<(String, PathBuf)> {
        fake_files(dir, payload_names(target))
    }
    fn fake_files(dir: &Path, names: Vec<String>) -> Vec<(String, PathBuf)> {
        names
            .into_iter()
            .map(|name| {
                let source = dir.join("src").join(&name);
                fs::create_dir_all(source.parent().unwrap()).unwrap();
                fs::write(&source, &name).unwrap();
                (name, source)
            })
            .collect()
    }
    #[test]
    fn zip_preserves_files_and_contents() {
        let d = Scratch::new();
        let entries = fake_payload(&d.0, WINDOWS_ARCHIVE);
        let p = d.0.join("test.zip");
        archive(&p, &entries, true).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(p).unwrap()).unwrap();
        assert_eq!(zip.len(), entries.len());
        for (name, _) in entries {
            let mut s = String::new();
            zip.by_name(&name).unwrap().read_to_string(&mut s).unwrap();
            assert_eq!(s, name);
        }
        // 文書はフォルダつきの名前で入る（README からの相対のリンクがそのまま効く）。
        assert!(zip.by_name("docs/GUIDE.md").is_ok() && zip.by_name("docs/en/GUIDE.md").is_ok());
        assert!(zip.by_name("README.ja.md").is_ok() && zip.by_name("README.zh-TW.md").is_ok());
    }
    #[test]
    fn tar_preserves_executable_mode() {
        let d = Scratch::new();
        let exe = d.0.join("exe");
        fs::write(&exe, b"fixture").unwrap();
        let p = d.0.join("test.tar.gz");
        archive(&p, &[("pigmentra".into(), exe)], false).unwrap();
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(p).unwrap()));
        let mut entries = tar.entries().unwrap();
        let mut entry = entries.next().unwrap().unwrap();
        assert_eq!(entry.header().mode().unwrap(), 0o755);
        assert_eq!(entry.path().unwrap(), Path::new("pigmentra"));
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        assert_eq!(content, b"fixture");
    }
    fn disposable_key() -> SigningKey {
        SigningKey::from_bytes(&[42; 32])
    }
    fn no_key() -> Result<SigningKey> {
        Err("鍵なし".into())
    }
    fn exec(list: &[&str]) -> Result<()> {
        execute(
            list.iter()
                .map(|item| item.to_string())
                .collect::<Vec<_>>()
                .into_iter(),
        )
    }
    fn asset_path(dir: &Path, version: &Version, target: usize) -> PathBuf {
        dir.join(asset_name(version, TARGETS[target]).unwrap())
    }
    fn assert_no_metadata(dir: &Path) {
        assert!(!dir.join(UPDATER_FILE).exists());
        assert!(!dir.join(format!("{UPDATER_FILE}.tmp")).exists());
    }
    /// 一覧どおりの中身の（`drop` を除き、`add` を足した）本物のアーカイブのバイト列。macOS の zip は、最上位のフォルダつきの名前で作る。
    fn fake_archive(version: &Version, target: &str, drop: &[&str], add: &[&str]) -> Vec<u8> {
        let d = Scratch::new();
        let names = if target == MACOS_ARCHIVE {
            macos::archive_names(version)
        } else {
            payload_names(target)
        };
        let mut entries = fake_files(&d.0, names);
        let prefix = if target == MACOS_ARCHIVE {
            format!("{}/", macos::folder_name(version))
        } else {
            String::new()
        };
        entries.retain(|(name, _)| {
            !drop
                .iter()
                .any(|dropped| format!("{prefix}{dropped}") == *name)
        });
        for name in add {
            let source = d.0.join("extra");
            fs::write(&source, name).unwrap();
            // ditto の `__MACOSX/…` は、束のフォルダの外（zip の最上位）に入る
            let entry = if name.starts_with("__MACOSX/") {
                (*name).to_owned()
            } else {
                format!("{prefix}{name}")
            };
            entries.push((entry, source));
        }
        let path = d.0.join("fake-archive");
        archive(
            &path,
            &entries,
            target == WINDOWS_ARCHIVE || target == MACOS_ARCHIVE,
        )
        .unwrap();
        fs::read(path).unwrap()
    }
    /// 使い捨ての鍵で署名した配布物の置き場。公開鍵の hex も返す。
    fn signed_dist(version: &Version, targets: &[usize]) -> (Scratch, String) {
        signed_dist_with(version, targets, |_, bytes| bytes)
    }
    /// `alter` で、対象ごとのアーカイブのバイト列を（署名の前に）作り替えられる。
    fn signed_dist_with(
        version: &Version,
        targets: &[usize],
        alter: impl Fn(usize, Vec<u8>) -> Vec<u8>,
    ) -> (Scratch, String) {
        let d = Scratch::new();
        for &t in targets {
            fs::write(
                asset_path(&d.0, version, t),
                alter(t, fake_archive(version, TARGETS[t], &[], &[])),
            )
            .unwrap();
            if t == 0 {
                // zip はインストーラーと並べて出す。
                fs::write(asset_path(&d.0, version, 2), "installer").unwrap();
            }
        }
        updater(version.clone(), &d.0, true, || Ok(disposable_key())).unwrap();
        (d, hex::encode(disposable_key().verifying_key().to_bytes()))
    }
    #[test]
    fn generated_manifest_is_accepted_by_update_client() {
        struct Fake {
            metadata: Vec<u8>,
        }
        impl pigmentra_update::Transport for Fake {
            fn get(
                &self,
                url: &str,
                _: usize,
            ) -> std::result::Result<Vec<u8>, pigmentra_update::Error> {
                Ok(if url.ends_with(UPDATER_FILE) {
                    self.metadata.clone()
                } else {
                    b"archive".to_vec()
                })
            }
        }
        let d = Scratch::new();
        let v = Version::new(1, 2, 3);
        fs::write(d.0.join(asset_name(&v, TARGETS[0]).unwrap()), b"archive").unwrap();
        fs::write(
            d.0.join(asset_name(&v, WINDOWS_INSTALLER).unwrap()),
            b"setup",
        )
        .unwrap();
        let keys = Scratch::new();
        let path = keys.0.join("disposable.hex");
        fs::write(&path, hex::encode([42; 32])).unwrap();
        updater(v, &d.0, true, || signing_key_from(Some(&path), None)).unwrap();
        let key = disposable_key();
        let c = pigmentra_update::UpdateClient::with_public_key(
            Fake {
                metadata: fs::read(d.0.join(UPDATER_FILE)).unwrap(),
            },
            key.verifying_key().to_bytes(),
        )
        .unwrap();
        let update = c
            .check(
                &format!("https://example.invalid/{UPDATER_FILE}"),
                &Version::new(1, 0, 0),
                TARGETS[0],
                false,
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            c.download(update.approve_download()).unwrap().bytes(),
            b"archive"
        );
    }
    #[test]
    fn stale_metadata_removed_on_invalid_assets() {
        let d = Scratch::new();
        fs::write(d.0.join(UPDATER_FILE), "stale").unwrap();
        fs::write(d.0.join("unexpected.zip"), "x").unwrap();
        assert!(updater(Version::new(1, 0, 0), &d.0, false, no_key).is_err());
        assert!(!d.0.join(UPDATER_FILE).exists());
    }
    #[test]
    fn empty_assets_rejected() {
        let d = Scratch::new();
        assert!(updater(Version::new(1, 0, 0), &d.0, false, no_key).is_err());
    }
    #[test]
    fn asset_of_wrong_type_or_size_rejected() {
        let v = Version::new(1, 0, 0);
        type Make = fn(&Path, &Path);
        let kinds: [(&str, Make); 4] = [
            ("directory", |_, asset| fs::create_dir(asset).unwrap()),
            ("empty", |_, asset| fs::write(asset, b"").unwrap()),
            ("oversized", |_, asset| {
                // 疎なファイルなので実際のディスクは使わない。
                File::create(asset).unwrap().set_len(MAX_ASSET + 1).unwrap();
            }),
            ("symlink", |outside, asset| {
                #[cfg(unix)]
                {
                    fs::write(outside.join("real"), b"archive").unwrap();
                    std::os::unix::fs::symlink(outside.join("real"), asset).unwrap();
                }
                #[cfg(not(unix))]
                {
                    let _ = outside;
                    fs::create_dir(asset).unwrap();
                }
            }),
        ];
        for (kind, make) in kinds {
            let d = Scratch::new();
            let outside = Scratch::new();
            fs::write(d.0.join(UPDATER_FILE), "stale").unwrap();
            make(&outside.0, &asset_path(&d.0, &v, 0));
            assert!(updater(v.clone(), &d.0, false, no_key).is_err(), "{kind}");
            assert_no_metadata(&d.0);
        }
    }
    #[test]
    fn signing_failure_leaves_no_metadata() {
        let v = Version::new(1, 0, 0);
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 0), b"archive").unwrap();
        fs::write(d.0.join(UPDATER_FILE), "stale").unwrap();
        assert!(updater(v, &d.0, true, no_key).is_err());
        assert_no_metadata(&d.0);
    }
    #[test]
    fn invalid_private_keys_rejected() {
        let d = Scratch::new();
        let file = |text: &str| {
            let path = d.0.join("key.hex");
            fs::write(&path, text).unwrap();
            path
        };
        for bad in ["zz", "", &"ab".repeat(31), &"ab".repeat(33)] {
            assert!(signing_key_from(Some(&file(bad)), None).is_err(), "{bad:?}");
            assert!(signing_key_from(None, Some(bad.into())).is_err(), "{bad:?}");
        }
        assert!(signing_key_from(None, None).is_err());
        assert!(signing_key_from(Some(&d.0.join("missing.hex")), None).is_err());
        // 改行つきでも読め、ファイルを指定したときは環境変数の値を見ない。
        let good = format!("{}\n", hex::encode([42; 32]));
        assert!(signing_key_from(Some(&file(&good)), Some("zz".into())).is_ok());
        assert!(signing_key_from(None, Some(good)).is_ok());
    }
    #[test]
    fn command_line_rejections() {
        let d = Scratch::new();
        let v = Version::new(1, 0, 0);
        fs::write(asset_path(&d.0, &v, 0), b"archive").unwrap();
        let dir = d.0.to_str().unwrap();
        for list in [
            vec![
                "updater-json",
                "--version",
                "1.0.0",
                "--assets",
                dir,
                "--key-file",
                "k",
            ],
            vec![
                "updater-json",
                "--version",
                "1.0.0",
                "--assets",
                dir,
                "--unknown",
            ],
            vec!["updater-json", "--assets", dir],
            vec!["updater-json", "--version", "1.0.0"],
            vec![
                "updater-json",
                "--version",
                "1.0.0",
                "--assets",
                dir,
                "--sign",
                "--target",
                "t",
            ],
            vec!["build", "--target", TARGETS[0]],
            vec!["build", "--target", "aarch64-apple-darwin", "--release"],
            vec!["bundle"],
            vec!["bundle", "--target", "aarch64-apple-darwin"],
            // PDB の付属物は Windows だけ（組まずに断る）
            vec!["symbols"],
            vec!["symbols", "--target", LINUX_ARCHIVE],
            vec!["symbols", "--target", "aarch64-apple-darwin"],
            vec!["verify", "--version", "1.0.0", "--assets", dir],
            vec!["verify", "--version", "1.0.0", "--public-key", "00"],
            vec!["pubkey"],
            vec!["keygen"],
            // 試験版の置き場: 必要な引数が揃わない・ほかの命令に --existing
            vec![
                "beta-channel",
                "--version",
                "1.0.0-rc.1",
                "--assets",
                dir,
                "--public-key",
                "00",
            ],
            vec![
                "beta-channel",
                "--version",
                "1.0.0-rc.1",
                "--assets",
                dir,
                "--output",
                dir,
            ],
            vec![
                "beta-channel",
                "--assets",
                dir,
                "--public-key",
                "00",
                "--output",
                dir,
            ],
            vec![
                "updater-json",
                "--version",
                "1.0.0",
                "--assets",
                dir,
                "--existing",
                "x",
            ],
            vec!["unknown"],
            vec![],
        ] {
            assert!(exec(&list).is_err(), "{list:?}");
            assert_no_metadata(&d.0);
        }
    }
    /// 付属物の PDB の zip の組み立て: PDB だけを `pigmentra.pdb` の名前で持ち、無い・空・大きすぎる PDB は、何も置かずに断る。
    #[test]
    fn the_symbols_archive_holds_only_the_pdb_and_refuses_a_missing_or_empty_one() {
        let d = Scratch::new();
        let v = Version::new(0, 3, 1);
        assert_eq!(
            symbols_name(&v),
            "pigmentra-0.3.1-x86_64-pc-windows-msvc-pdb.zip"
        );
        // 更新の対象の名前とは別（更新情報の鍵にも、更新の対象の配布物の名前にもならない）
        assert!(TARGETS
            .iter()
            .all(|t| asset_name(&v, t).unwrap() != symbols_name(&v)));
        let pdb = d.0.join("anything-built.pdb");
        fs::write(&pdb, b"pdb-bytes").unwrap();
        let destination = d.0.join(symbols_name(&v));
        symbols_archive(&pdb, &destination).unwrap();
        check_symbols_archive(&destination).unwrap();
        let bytes = fs::read(&destination).unwrap();
        assert_eq!(archive_names(WINDOWS_ARCHIVE, &bytes).unwrap(), [PDB_FILE]);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut content = Vec::new();
        zip.by_name(PDB_FILE)
            .unwrap()
            .read_to_end(&mut content)
            .unwrap();
        assert_eq!(content, b"pdb-bytes");
        // 無い・空の PDB は断り、前回の付属物も一時ファイルも残さない（前のビルドの PDB を今回の物と取り違えない）
        fs::write(d.0.join("empty.pdb"), b"").unwrap();
        for bad in ["missing.pdb", "empty.pdb"] {
            assert!(
                destination.exists(),
                "{bad}: 前回の付属物がある状態から始める"
            );
            let error = symbols_archive(&d.0.join(bad), &destination)
                .unwrap_err()
                .to_string();
            assert!(error.contains("PDB"), "{bad}: {error}");
            assert!(
                !destination.exists() && !destination.with_extension("tmp").exists(),
                "{bad}: 前回の付属物が残った"
            );
            // 次の成功は、また前の物を置き換える
            symbols_archive(&pdb, &destination).unwrap();
            check_symbols_archive(&destination).unwrap();
        }
        // 前の付属物がある所へ成功の組み直しをしても、置き換わって 1 つだけ
        symbols_archive(&pdb, &destination).unwrap();
        check_symbols_archive(&destination).unwrap();
        assert!(!destination.with_extension("tmp").exists());
    }
    /// 付属物の PDB は更新の対象ではない: 更新情報に載せず、ほかの見知らぬファイルは今までどおり断る。形のおかしい付属物は断る。
    #[test]
    fn updater_leaves_the_symbols_archive_out_of_the_manifest_and_still_refuses_strangers() {
        let v = Version::new(1, 2, 3);
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 0), b"archive").unwrap();
        fs::write(asset_path(&d.0, &v, 2), b"setup").unwrap();
        let symbols = d.0.join(symbols_name(&v));
        fs::write(&symbols, b"pdb zip").unwrap();
        updater(v.clone(), &d.0, true, || Ok(disposable_key())).unwrap();
        let envelope: Envelope =
            serde_json::from_slice(&fs::read(d.0.join(UPDATER_FILE)).unwrap()).unwrap();
        let manifest: Manifest = serde_json::from_str(&envelope.payload).unwrap();
        let mut targets: Vec<_> = manifest.assets.iter().map(|a| a.target.as_str()).collect();
        targets.sort();
        assert_eq!(targets, [WINDOWS_ARCHIVE, WINDOWS_INSTALLER]);
        assert!(manifest.assets.iter().all(|a| !a.name.contains("pdb")));
        // 別の版の PDB・名前の違うファイルは、今までどおり「予期しない配布物」
        for stranger in [
            "pigmentra-9.9.9-x86_64-pc-windows-msvc-pdb.zip",
            "pigmentra.pdb",
            "notes.txt",
        ] {
            fs::write(d.0.join(stranger), b"x").unwrap();
            assert!(
                updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err(),
                "{stranger}"
            );
            assert_no_metadata(&d.0);
            fs::remove_file(d.0.join(stranger)).unwrap();
        }
        // 付属物が空・フォルダ・大きすぎるときは断る
        fs::write(&symbols, b"").unwrap();
        assert!(updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err());
        fs::remove_file(&symbols).unwrap();
        fs::create_dir(&symbols).unwrap();
        assert!(updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err());
        fs::remove_dir(&symbols).unwrap();
        File::create(&symbols)
            .unwrap()
            .set_len(MAX_ASSET + 1)
            .unwrap();
        assert!(updater(v, &d.0, true, || Ok(disposable_key())).is_err());
        assert_no_metadata(&d.0);
    }
    /// `verify` は、付属物があれば PDB 1 つだけの zip であることを見る（無くても通る。更新の確かめは今までどおり）。
    #[test]
    fn verify_checks_the_shape_of_the_symbols_archive_when_there_is_one() {
        let v = Version::new(1, 2, 3);
        let verify_with = |dir: &Path, public: &str| {
            exec(&[
                "verify",
                "--version",
                "1.2.3",
                "--assets",
                dir.to_str().unwrap(),
                "--public-key",
                public,
            ])
        };
        // 付属物があっても、署名つきの更新情報を作り直さずに通る
        let (d, public) = signed_dist(&v, &[0, 1]);
        verify_with(&d.0, &public).unwrap();
        let pdb = d.0.join("pdb-source");
        fs::write(&pdb, b"pdb").unwrap();
        symbols_archive(&pdb, &d.0.join(symbols_name(&v))).unwrap();
        fs::remove_file(&pdb).unwrap();
        verify_with(&d.0, &public).unwrap();
        // zip でない・別のファイルが入っている・PDB の名前でない付属物は断る
        fs::write(d.0.join(symbols_name(&v)), b"not a zip").unwrap();
        assert!(verify_with(&d.0, &public).is_err());
        let wrong = fake_archive(&Version::new(1, 0, 0), WINDOWS_ARCHIVE, &[], &[]);
        fs::write(d.0.join(symbols_name(&v)), wrong).unwrap();
        assert!(verify_with(&d.0, &public).is_err());
        let mut zip = zip::ZipWriter::new(File::create(d.0.join(symbols_name(&v))).unwrap());
        zip.start_file("other.pdb", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"pdb").unwrap();
        zip.finish().unwrap();
        assert!(verify_with(&d.0, &public).is_err());
    }
    /// .mcpb の試験用の組み立て: 本物の manifest と、名前を中身にしたファイルを、`drop` を除き `add` を足して zip にする。
    fn fake_mcpb(
        version: &Version,
        drop: &[&str],
        add: &[&str],
        manifest: Option<serde_json::Value>,
    ) -> Vec<u8> {
        let d = Scratch::new();
        let mut entries = Vec::new();
        for name in MCPB_FILES {
            if drop.contains(name) {
                continue;
            }
            let source = d.0.join(name.replace('/', "_"));
            if *name == "manifest.json" {
                let manifest = manifest.clone().unwrap_or_else(|| mcpb_manifest(version));
                fs::write(&source, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
            } else {
                fs::write(&source, name).unwrap();
            }
            entries.push(((*name).to_owned(), source));
        }
        for name in add {
            let source = d.0.join("extra");
            fs::write(&source, name).unwrap();
            entries.push(((*name).to_owned(), source));
        }
        let path = d.0.join("fake.mcpb");
        archive(&path, &entries, true).unwrap();
        fs::read(path).unwrap()
    }
    /// Claude Desktop の拡張の manifest: binary のサーバーで、実行ファイルは拡張の中の 1 つ、引数は mcp と設定の番号（既定はアプリの既定）、Windows だけ。
    #[test]
    fn the_mcpb_manifest_names_the_binary_server_and_only_windows() {
        let v = Version::parse("0.4.0-rc.1").unwrap();
        let manifest = mcpb_manifest(&v);
        check_mcpb_manifest(&manifest, &v).unwrap();
        assert_eq!(manifest["manifest_version"], "0.3");
        assert_eq!(manifest["version"], "0.4.0-rc.1");
        assert_eq!(manifest["server"]["type"], "binary");
        assert_eq!(
            manifest["server"]["entry_point"],
            "server/pigmentra-cli.exe"
        );
        assert_eq!(
            manifest["server"]["mcp_config"]["command"],
            "${__dirname}/server/pigmentra-cli.exe"
        );
        assert_eq!(
            manifest["server"]["mcp_config"]["args"],
            serde_json::json!(["mcp", "--port", "${user_config.port}"])
        );
        assert_eq!(manifest["user_config"]["port"]["default"], 17347);
        assert_eq!(
            manifest["compatibility"]["platforms"],
            serde_json::json!(["win32"])
        );
        assert_eq!(
            MCPB_SERVER,
            format!("server/{}", cli_exe_name(WINDOWS_ARCHIVE))
        );
        assert_eq!(
            mcpb_name(&v),
            "pigmentra-0.4.0-rc.1-x86_64-pc-windows-msvc.mcpb"
        );
        // 更新の対象の名前とは別（更新情報の鍵にも、更新の対象の配布物の名前にもならない）
        assert!(TARGETS
            .iter()
            .all(|t| asset_name(&v, t).unwrap() != mcpb_name(&v)));
        // 版が違う・形が違う manifest は断る
        assert!(check_mcpb_manifest(&manifest, &Version::new(0, 4, 1)).is_err());
        for (pointer, value) in [
            ("/server/type", serde_json::json!("node")),
            ("/server/entry_point", serde_json::json!("server/other.exe")),
            (
                "/server/mcp_config/command",
                serde_json::json!("pigmentra-cli.exe"),
            ),
            ("/server/mcp_config/args", serde_json::json!(["serve"])),
            ("/server/mcp_config/args", serde_json::json!(["mcp"])),
            ("/user_config/port/type", serde_json::json!("string")),
            (
                "/compatibility/platforms",
                serde_json::json!(["win32", "linux"]),
            ),
            ("/manifest_version", serde_json::json!("0.2")),
            ("/name", serde_json::json!("other")),
            ("/icon", serde_json::json!("logo.png")),
            ("/description", serde_json::json!("")),
        ] {
            let mut broken = manifest.clone();
            *broken.pointer_mut(pointer).unwrap() = value;
            assert!(check_mcpb_manifest(&broken, &v).is_err(), "{pointer}");
        }
    }
    /// .mcpb の中身: 一覧のファイルだけ（欠けも余りも断る）で、manifest が今の版。
    #[test]
    fn the_mcpb_archive_holds_exactly_the_listed_files_and_a_matching_manifest() {
        let v = Version::new(1, 2, 3);
        check_mcpb_archive(&fake_mcpb(&v, &[], &[], None), &v).unwrap();
        // 一覧は、manifest・アイコン・許諾・実行ファイル（フォルダつきの名前）
        assert!(MCPB_FILES.contains(&"manifest.json") && MCPB_FILES.contains(&MCPB_SERVER));
        for missing in MCPB_FILES {
            let error = check_mcpb_archive(&fake_mcpb(&v, &[missing], &[], None), &v).err();
            assert!(error.is_some(), "{missing} が無くても通った");
        }
        assert!(check_mcpb_archive(&fake_mcpb(&v, &[], &["notes.txt"], None), &v).is_err());
        assert!(
            check_mcpb_archive(&fake_mcpb(&v, &[], &[], None), &Version::new(9, 9, 9)).is_err()
        );
        let mut wrong = mcpb_manifest(&v);
        wrong["server"]["entry_point"] = serde_json::json!("server/other.exe");
        assert!(check_mcpb_archive(&fake_mcpb(&v, &[], &[], Some(wrong)), &v).is_err());
        assert!(check_mcpb_archive(b"not a zip", &v).is_err());
    }
    /// .mcpb は更新の対象ではない: 更新情報に載せず、別の版の .mcpb やほかの見知らぬファイルは今までどおり断る。形のおかしい物は断る。
    #[test]
    fn updater_leaves_the_mcpb_out_of_the_manifest_and_still_refuses_strangers() {
        let v = Version::new(1, 2, 3);
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 0), b"archive").unwrap();
        fs::write(asset_path(&d.0, &v, 2), b"setup").unwrap();
        let extension = d.0.join(mcpb_name(&v));
        fs::write(&extension, b"mcpb zip").unwrap();
        updater(v.clone(), &d.0, true, || Ok(disposable_key())).unwrap();
        let envelope: Envelope =
            serde_json::from_slice(&fs::read(d.0.join(UPDATER_FILE)).unwrap()).unwrap();
        let manifest: Manifest = serde_json::from_str(&envelope.payload).unwrap();
        assert!(manifest.assets.iter().all(|a| !a.name.contains("mcpb")));
        assert_eq!(manifest.assets.len(), 2);
        for stranger in [
            "pigmentra-9.9.9-x86_64-pc-windows-msvc.mcpb",
            "pigmentra.mcpb",
            "pigmentra-1.2.3-x86_64-unknown-linux-gnu.mcpb",
        ] {
            fs::write(d.0.join(stranger), b"x").unwrap();
            assert!(
                updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err(),
                "{stranger}"
            );
            assert_no_metadata(&d.0);
            fs::remove_file(d.0.join(stranger)).unwrap();
        }
        fs::write(&extension, b"").unwrap();
        assert!(updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err());
        fs::remove_file(&extension).unwrap();
        fs::create_dir(&extension).unwrap();
        assert!(updater(v.clone(), &d.0, true, || Ok(disposable_key())).is_err());
        assert_no_metadata(&d.0);
    }
    /// `verify` は、.mcpb があれば中身の形（一覧のファイル・今の版の manifest）を見る（無くても通る）。
    #[test]
    fn verify_checks_the_shape_of_the_mcpb_when_there_is_one() {
        let v = Version::new(1, 2, 3);
        let verify_with = |dir: &Path, public: &str| {
            exec(&[
                "verify",
                "--version",
                "1.2.3",
                "--assets",
                dir.to_str().unwrap(),
                "--public-key",
                public,
            ])
        };
        let (d, public) = signed_dist(&v, &[0, 1]);
        verify_with(&d.0, &public).unwrap();
        let extension = d.0.join(mcpb_name(&v));
        fs::write(&extension, fake_mcpb(&v, &[], &[], None)).unwrap();
        verify_with(&d.0, &public).unwrap();
        fs::write(&extension, fake_mcpb(&v, &[MCPB_SERVER], &[], None)).unwrap();
        assert!(
            verify_with(&d.0, &public).is_err(),
            "実行ファイルが入っていない .mcpb"
        );
        fs::write(
            &extension,
            fake_mcpb(&Version::new(9, 9, 9), &[], &[], None),
        )
        .unwrap();
        assert!(
            verify_with(&d.0, &public).is_err(),
            "バージョンの違う manifest"
        );
        fs::write(&extension, b"not a zip").unwrap();
        assert!(verify_with(&d.0, &public).is_err());
    }
    /// 実行ファイルの一覧: アプリとコマンドラインの 2 つ。どちらも tar では実行できる印、zip の名前は .exe。
    #[test]
    fn both_executables_are_listed_and_the_cli_keeps_its_executable_mode_in_a_tar() {
        assert_eq!(
            executables(WINDOWS_ARCHIVE),
            ["pigmentra.exe", "pigmentra-cli.exe"]
        );
        assert_eq!(executables(LINUX_ARCHIVE), ["pigmentra", "pigmentra-cli"]);
        let d = Scratch::new();
        let exe = d.0.join("exe");
        fs::write(&exe, b"fixture").unwrap();
        let p = d.0.join("test.tar.gz");
        archive(
            &p,
            &[
                ("pigmentra-cli".into(), exe.clone()),
                (LINUX_DESKTOP_SCRIPT.into(), exe.clone()),
                ("docs/CLI.md".into(), exe),
            ],
            false,
        )
        .unwrap();
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(p).unwrap()));
        let modes: Vec<(String, u32)> = tar
            .entries()
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (
                    e.path().unwrap().to_string_lossy().into_owned(),
                    e.header().mode().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            modes,
            [
                ("pigmentra-cli".to_owned(), 0o755),
                (LINUX_DESKTOP_SCRIPT.to_owned(), 0o755),
                ("docs/CLI.md".to_owned(), 0o644)
            ]
        );
    }
    /// ビルドはアプリとコマンドラインを同じ命令で組み、許諾の照合はコマンドラインの依存を含める。
    #[test]
    fn the_build_and_the_license_check_cover_the_cli_too() {
        let build = fs::read_to_string(root().join("crates/xtask/src/lib.rs"))
            .unwrap()
            .replace("\r\n", "\n");
        assert!(
            build.contains("\"-p\",\n        \"pigmentra-cli\","),
            "build が pigmentra-cli を組む"
        );
        let command = third_party(&root(), WINDOWS_ARCHIVE);
        let args: Vec<String> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--include-cli".to_owned()), "{args:?}");
        let cli = third_party_cli(&root(), WINDOWS_ARCHIVE);
        let args: Vec<String> = cli
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.windows(2).any(|w| w == ["--package", "pigmentra-cli"])
                && args.contains(&"--bundle".to_owned()),
            "{args:?}"
        );
        // .mcpb の exe は `-p pigmentra-app -p pigmentra-cli` の組みの物なので、その組みの木で数える
        assert!(
            args.windows(2)
                .any(|w| w == ["--built-with", "pigmentra-app"]),
            "{args:?}"
        );
    }
    /// `mcpb` は Windows だけ。
    #[test]
    fn mcpb_is_for_windows_only() {
        let error = exec(&["mcpb", "--target", LINUX_ARCHIVE])
            .unwrap_err()
            .to_string();
        assert!(error.contains("Windows"), "{error}");
        assert!(exec(&["mcpb"]).is_err());
        assert!(exec(&["mcpb", "--target", "aarch64-apple-darwin"]).is_err());
    }
    #[test]
    fn archive_replaces_atomically_and_cleans_up_on_failure() {
        let d = Scratch::new();
        let destination = d.0.join("dist.zip");
        let temporary = d.0.join("dist.tmp");
        let source = d.0.join("LICENSE");
        fs::write(&source, "license").unwrap();
        let entries = vec![("LICENSE".to_owned(), source)];
        // 前回の失敗で残った一時ファイルがあっても、成功すれば置き換わって残らない。
        fs::write(&temporary, "partial").unwrap();
        write_archive(&destination, &entries, true).unwrap();
        assert!(destination.is_file() && !temporary.exists());
        // 失敗したら、旧い配布物も一時ファイルも残さない。
        let broken = vec![
            entries[0].clone(),
            ("missing".to_owned(), d.0.join("missing")),
        ];
        assert!(write_archive(&destination, &broken, true).is_err());
        assert!(!destination.exists() && !temporary.exists());
        let tar = d.0.join("dist.tar.gz");
        fs::write(&tar, "old").unwrap();
        assert!(write_archive(&tar, &broken, false).is_err());
        assert!(!tar.exists() && !d.0.join("dist.tar.tmp").exists());
    }
    #[test]
    fn license_tool_runs_with_utf8_output() {
        let command = python(&root());
        let envs: Vec<_> = command
            .get_envs()
            .map(|(k, v)| (k.to_str().unwrap(), v.and_then(|v| v.to_str())))
            .collect();
        assert!(envs.contains(&("PYTHONUTF8", Some("1"))));
        assert!(envs.contains(&("PYTHONIOENCODING", Some("utf-8"))));
    }
    #[test]
    fn windows_zip_needs_its_installer_and_both_are_listed() {
        let v = Version::new(1, 0, 0);
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 0), b"zip").unwrap();
        fs::write(d.0.join(UPDATER_FILE), "stale").unwrap();
        // zip だけの版は、更新情報を作らず、前の更新情報も残さない。
        let error = updater(v.clone(), &d.0, false, no_key).unwrap_err();
        assert!(error.to_string().contains("インストーラー"), "{error}");
        assert_no_metadata(&d.0);
        // 並べれば、どちらも載る。
        fs::write(asset_path(&d.0, &v, 2), b"setup").unwrap();
        updater(v.clone(), &d.0, false, no_key).unwrap();
        let envelope: Envelope =
            serde_json::from_slice(&fs::read(d.0.join(UPDATER_FILE)).unwrap()).unwrap();
        let manifest: Manifest = serde_json::from_str(&envelope.payload).unwrap();
        let targets: Vec<_> = manifest.assets.iter().map(|a| a.target.as_str()).collect();
        assert_eq!(targets, [WINDOWS_ARCHIVE, WINDOWS_INSTALLER]);
        assert_eq!(manifest.schema, UPDATER_SCHEMA);
        // Linux だけの配布は、インストーラーを要らない。
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 1), b"tar").unwrap();
        updater(v, &d.0, false, no_key).unwrap();
    }
    #[test]
    fn installer_alone_is_listed_but_stray_files_are_still_refused() {
        let v = Version::new(1, 0, 0);
        let d = Scratch::new();
        fs::write(asset_path(&d.0, &v, 2), b"setup").unwrap();
        fs::write(d.0.join("pigmentra-1.0.0-setup.exe"), b"x").unwrap();
        assert!(updater(v, &d.0, false, no_key).is_err());
    }
    #[test]
    fn installer_and_build_accept_only_archive_targets() {
        for list in [
            vec!["build", "--target", WINDOWS_INSTALLER, "--release"],
            vec!["bundle", "--target", WINDOWS_INSTALLER],
            vec!["installer", "--target", WINDOWS_INSTALLER],
            vec!["installer", "--target", "aarch64-apple-darwin"],
            vec!["installer"],
            vec!["installer", "--target", TARGETS[1]],
            vec!["updater-json", "--target", WINDOWS_ARCHIVE],
            vec!["bundle", "--target", TARGETS[0], "--require-update-key"],
        ] {
            assert!(exec(&list).is_err(), "{list:?}");
        }
    }
    #[test]
    fn update_public_key_is_normalised_and_validated() {
        let good = hex::encode(disposable_key().verifying_key().to_bytes());
        // 未設定・空・空白だけは「無し」。GitHub の未設定の変数は空文字で渡る。
        for unset in [None, Some(String::new()), Some("  \n".into())] {
            assert_eq!(update_public_key(unset.clone(), false).unwrap(), None);
            assert!(update_public_key(unset, true).is_err());
        }
        assert_eq!(
            update_public_key(Some(format!(" {good}\n")), true).unwrap(),
            Some(good)
        );
        // 入っているのに使えない鍵は、更新なしのビルドにせず断る（必須でなくても）。
        let weak = format!("01{}", "00".repeat(31));
        for bad in ["zz", &"ab".repeat(31), &"ab".repeat(33), weak.as_str()] {
            assert!(update_public_key(Some(bad.into()), false).is_err(), "{bad}");
        }
    }
    #[test]
    fn nsis_receives_numeric_and_full_versions_and_every_path() {
        let v = Version::parse("1.2.3-rc.1+build5").unwrap();
        assert_eq!(numeric_version(&v).unwrap(), "1.2.3.0");
        assert!(numeric_version(&Version::new(0, 65536, 0)).is_err());
        assert_eq!(
            numeric_version(&Version::new(0, 65535, 1)).unwrap(),
            "0.65535.1.0"
        );
        let icon = root().join(LOGO_ICON);
        assert!(icon.is_file(), "ロゴの .ico が無い");
        let args: Vec<String> = nsis_args(&v, Path::new("/s"), Path::new("/o.exe"), &icon)
            .unwrap()
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for expected in [
            "-DVERSION=1.2.3-rc.1+build5",
            "-DVERSION_NUMERIC=1.2.3.0",
            "-DSTAGE=/s",
            "-DOUTFILE=/o.exe",
            &format!("-DICON={}", icon.display()),
            "-WX",
        ] {
            assert!(args.iter().any(|a| a == expected), "{expected}: {args:?}");
        }
        // 日本語の文字列を BOM の有無によらず読む。
        assert_eq!(&args[..2], ["-INPUTCHARSET", "UTF8"]);
    }
    #[test]
    fn nsis_script_compiles_with_the_arguments_xtask_passes() {
        // makensis が無い環境（開発機・Windows の CI）では確かめない。CI の Linux は入れて走らせる。
        if makensis().arg("-VERSION").output().is_err() {
            eprintln!("makensis が無いので、インストーラーのスクリプトのテストを飛ばす");
            return;
        }
        let d = Scratch::new();
        let stage = d.0.join("stage");
        // xtask の一覧のとおりの段（スクリプトが一覧に無いファイルを入れようとすると、makensis が断る）。
        stage_payload(&fake_payload(&d.0, WINDOWS_ARCHIVE), &stage).unwrap();
        fs::copy(root().join("LICENSE"), stage.join("LICENSE")).unwrap();
        let output = d.0.join("pigmentra-test.exe.tmp");
        let version = Version::parse("1.2.3-rc.1").unwrap();
        let args = nsis_args(&version, &stage, &output, &root().join(LOGO_ICON)).unwrap();
        let status = makensis()
            .current_dir(root())
            .args(args)
            .arg(root().join("installer/pigmentra.nsi"))
            .status()
            .unwrap();
        assert!(status.success());
        let bytes = fs::read(&output).unwrap();
        assert_eq!(&bytes[..2], b"MZ");
        // 製品名と版のバージョン情報（UTF-16）が入っている。
        let find = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        let product: Vec<u8> = "Pigmentra"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let version_text: Vec<u8> = "1.2.3-rc.1"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(find(&product) && find(&version_text));
    }
    #[test]
    fn keygen_does_not_overwrite_and_limits_permissions() {
        let d = Scratch::new();
        let path = d.0.join("disposable.hex");
        let public = keygen(&path).unwrap();
        let original = fs::read(&path).unwrap();
        assert_eq!(original.len(), 65);
        // pubkey は同じ秘密鍵から同じ公開鍵を導く。
        let derived = signing_key_from(Some(&path), None).unwrap();
        assert_eq!(hex::encode(derived.verifying_key().to_bytes()), public);
        assert!(exec(&["pubkey", "--key-file", path.to_str().unwrap()]).is_ok());
        assert!(keygen(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    #[test]
    fn public_key_argument_rejections() {
        for bad in ["", "  ", "zz", &"ab".repeat(31), &"ab".repeat(33)] {
            assert!(public_key_bytes(bad).is_err(), "{bad:?}");
        }
        assert!(public_key_bytes(&format!("{}\n", "ab".repeat(32))).is_ok());
    }
    #[test]
    fn verify_accepts_signed_assets_with_the_public_key() {
        let v = Version::new(1, 2, 3);
        let (d, public) = signed_dist(&v, &[0, 1]);
        let dir = d.0.to_str().unwrap();
        exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &public,
        ])
        .unwrap();
        // 片方の対象だけの配布でも通る。
        let (d, public) = signed_dist(&v, &[1]);
        let dir = d.0.to_str().unwrap();
        exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &public,
        ])
        .unwrap();
    }
    #[test]
    fn verify_rejects_wrong_key_version_tampering_and_missing_files() {
        let v = Version::new(1, 2, 3);
        let (d, public) = signed_dist(&v, &[0, 1]);
        let dir = d.0.to_str().unwrap();
        let verify_with = |version: &str, key: &str| {
            exec(&[
                "verify",
                "--version",
                version,
                "--assets",
                dir,
                "--public-key",
                key,
            ])
        };
        verify_with("1.2.3", &public).unwrap();
        // secret に別の鍵を入れた場合
        let other = hex::encode(SigningKey::from_bytes(&[43; 32]).verifying_key().to_bytes());
        assert!(verify_with("1.2.3", &other).is_err());
        assert!(verify_with("1.2.4", &public).is_err());
        // 同じ大きさで中身だけ変わった配布物
        let tampered = asset_path(&d.0, &v, 1);
        fs::write(&tampered, "archive-X").unwrap();
        assert!(verify_with("1.2.3", &public).is_err());
        // 更新情報に載っているのに無い配布物
        fs::remove_file(&tampered).unwrap();
        assert!(verify_with("1.2.3", &public).is_err());
        // 署名のない更新情報と、更新情報そのものの欠落
        let (d, public) = signed_dist(&v, &[0]);
        let dir = d.0.to_str().unwrap();
        updater(v.clone(), &d.0, false, no_key).unwrap();
        assert!(exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &public
        ])
        .is_err());
        fs::remove_file(d.0.join(UPDATER_FILE)).unwrap();
        assert!(exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &public
        ])
        .is_err());
        // 弱い公開鍵
        let weak = format!("01{}", "00".repeat(31));
        assert!(exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &weak
        ])
        .is_err());
    }
    #[test]
    fn verify_follows_no_symlinks_and_needs_assets() {
        let v = Version::new(1, 2, 3);
        let (d, public) = signed_dist(&v, &[0]);
        let dir = d.0.to_str().unwrap();
        let archive = asset_path(&d.0, &v, 0);
        #[cfg(unix)]
        {
            let outside = Scratch::new();
            fs::write(outside.0.join("real"), "archive-0").unwrap();
            fs::remove_file(&archive).unwrap();
            std::os::unix::fs::symlink(outside.0.join("real"), &archive).unwrap();
            assert!(exec(&[
                "verify",
                "--version",
                "1.2.3",
                "--assets",
                dir,
                "--public-key",
                &public
            ])
            .is_err());
        }
        fs::remove_file(&archive).ok();
        assert!(exec(&[
            "verify",
            "--version",
            "1.2.3",
            "--assets",
            dir,
            "--public-key",
            &public
        ])
        .is_err());
    }
    /// 配布物の文書の一覧と docs/ の中身が合う（`payload` も実行時に同じ確かめをする）。
    #[test]
    fn every_file_in_docs_is_bundled_or_deliberately_left_out() {
        check_docs_listed(&root()).unwrap();
        // 一覧そのものの整合: 重複なし・ASCII の名前（インストーラーの記録が ANSI のため）・docs/ の下。
        let mut names: Vec<_> = BUNDLED_DOCS.iter().chain(LEFT_OUT_DOCS).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "同じ文書が二重に載っている");
        for name in names {
            assert!(name.is_ascii() && name.starts_with("docs/"), "{name}");
        }
        // 入れる文書は全部 .md。インストーラーの更新は、前の版にだけあった文書を .md の名前で消す（RemoveOldDocs）ので、
        // .md でない物（画像など）を入れる必要が出たら、installer/pigmentra.nsi の掃除の絞り込みも直す。
        for name in BUNDLED_DOCS {
            assert!(
                name.ends_with(".md"),
                "{name}: .md 以外は installer/pigmentra.nsi の RemoveOldDocs も直してから入れる"
            );
        }
        // 開発・リリースの手順は配布物に入れない。英語の文書（docs/en/ の .md）は全部入る。
        assert!(
            LEFT_OUT_DOCS.contains(&"docs/DEVELOPMENT.md")
                && LEFT_OUT_DOCS.contains(&"docs/RELEASING.md")
        );
        let english: Vec<String> = docs_files(&root())
            .unwrap()
            .into_iter()
            .filter(|file| file.starts_with("docs/en/") && file.ends_with(".md"))
            .collect();
        assert!(!english.is_empty(), "docs/en/ に文書が無い");
        for file in english {
            assert!(
                BUNDLED_DOCS.contains(&file.as_str()),
                "{file}: 英語の文書は配布物に入れる"
            );
        }
    }
    #[test]
    fn unlisted_missing_and_doubly_listed_docs_are_refused() {
        // 実際の一覧どおりの docs/ の写し。
        let write_docs = |root: &Path| {
            for name in BUNDLED_DOCS.iter().chain(LEFT_OUT_DOCS) {
                let path = root.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, name).unwrap();
            }
        };
        let d = Scratch::new();
        write_docs(&d.0);
        check_docs_listed(&d.0).unwrap();
        // 載せ忘れ（.md でも画像でも）は名前つきで断る。
        for stray in ["docs/NEW.md", "docs/en/NEW.md", "docs/images/screen.png"] {
            let path = d.0.join(stray);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "x").unwrap();
            let error = check_docs_listed(&d.0).unwrap_err().to_string();
            assert!(error.contains(stray), "{stray}: {error}");
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(d.0.join("docs/images")).unwrap();
        check_docs_listed(&d.0).unwrap();
        // 一覧にあるのに無い文書（消した・名前を変えた）も断る。
        fs::remove_file(d.0.join("docs/PSD.md")).unwrap();
        let error = check_docs_listed(&d.0).unwrap_err().to_string();
        assert!(error.contains("docs/PSD.md"), "{error}");
    }
    #[test]
    fn payload_lists_root_files_and_docs_for_each_target() {
        for (target, exe, cli) in [
            (WINDOWS_ARCHIVE, "pigmentra.exe", "pigmentra-cli.exe"),
            (LINUX_ARCHIVE, "pigmentra", "pigmentra-cli"),
            (LINUX_ARM_ARCHIVE, "pigmentra", "pigmentra-cli"),
        ] {
            let names = payload_names(target);
            let mut sorted = names.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), names.len(), "{target}: 名前が重複している");
            assert!(names.iter().all(|n| !n.contains('\\')), "{target}");
            for expected in [
                exe,
                cli,
                "LICENSE",
                "README.md",
                "README.ja.md",
                "README.zh-TW.md",
                "THIRD_PARTY.md",
                "DEPENDENCIES.md",
                "THIRD_PARTY_LICENSES.txt",
                "docs/GUIDE.md",
                "docs/CLI.md",
                "docs/MCP.md",
                "docs/en/CLI.md",
                "docs/en/MCP.md",
                "docs/BRUSH_IMPORT.md",
                "docs/GRADIENT_MAP.md",
                "docs/en/GUIDE.md",
                "docs/en/BUILDING.md",
            ] {
                assert!(names.iter().any(|n| n == expected), "{target}: {expected}");
            }
            for left_out in ["docs/DEVELOPMENT.md", "docs/RELEASING.md"] {
                assert!(!names.iter().any(|n| n == left_out), "{target}: {left_out}");
            }
            // メニューに登録する台本とアイコンは Linux だけ
            for linux in LINUX_FILES {
                assert_eq!(
                    names.iter().any(|n| n == linux),
                    target.contains("linux"),
                    "{target}: {linux}"
                );
            }
        }
    }
    #[test]
    fn payload_sources_are_the_repository_files_the_build_and_the_license_bundle() {
        let root = root();
        let license_dir = Path::new("/licenses");
        for target in [WINDOWS_ARCHIVE, LINUX_ARCHIVE, LINUX_ARM_ARCHIVE] {
            let entries = payload_entries(&root, target, license_dir);
            let source = |name: &str| {
                entries
                    .iter()
                    .find(|(n, _)| n == name)
                    .unwrap_or_else(|| panic!("{name}"))
                    .1
                    .clone()
            };
            // アプリとコマンドラインの実行ファイルは、どちらもビルドの出力（`build` が同じ組みで作る）
            for built in executables(target) {
                assert_eq!(
                    source(built),
                    root.join("target").join(target).join("release").join(built)
                );
            }
            assert_eq!(
                source("DEPENDENCIES.md"),
                license_dir.join("THIRD_PARTY.md")
            );
            assert_eq!(
                source("THIRD_PARTY_LICENSES.txt"),
                license_dir.join("THIRD_PARTY_LICENSES.txt")
            );
            // 文書と README は、配布物の中と同じ相対の場所のリポジトリのファイル（建てなくても在る）。
            for (name, path) in &entries {
                if executables(target).contains(&name.as_str())
                    || name.starts_with("DEPENDENCIES")
                    || name.starts_with("THIRD_PARTY_L")
                {
                    continue;
                }
                // Linux の台本とアイコンは、別の場所のリポジトリのファイル（アイコンはアプリのロゴの PNG）
                if LINUX_FILES.contains(&name.as_str()) {
                    let expected = match name.as_str() {
                        LINUX_DESKTOP_SCRIPT => {
                            root.join("installer/linux/install-desktop-entry.sh")
                        }
                        _ => root.join("crates/pigmentra-app/assets/logo/pigmentra-256.png"),
                    };
                    assert_eq!(path, &expected);
                    assert!(path.is_file(), "{name} が無い");
                    continue;
                }
                assert_eq!(path, &root.join(name));
                assert!(path.is_file(), "{name} が無い");
            }
        }
    }
    #[test]
    fn a_missing_source_is_refused_by_name() {
        let d = Scratch::new();
        let mut entries = fake_payload(&d.0, WINDOWS_ARCHIVE);
        require_sources(&entries).unwrap();
        fs::remove_file(&entries[9].1).unwrap();
        let error = require_sources(&entries).unwrap_err().to_string();
        assert!(error.contains(&entries[9].0), "{error}");
        // フォルダは通常のファイルではない。
        let folder = d.0.join("folder");
        fs::create_dir_all(&folder).unwrap();
        entries[9].1 = folder;
        assert!(require_sources(&entries).is_err());
    }
    /// Markdown の中の、配布物の外へ出る・外にある物へのリンクの先（`](先)` と `[名]: 先`）。コードのかたまりと `コード` の中は読まない。
    fn markdown_link_targets(text: &str) -> Vec<String> {
        let mut targets = Vec::new();
        let mut in_fence = false;
        for line in text.lines() {
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let mut plain = String::new();
            let mut in_code = false;
            for c in line.chars() {
                if c == '`' {
                    in_code = !in_code;
                } else if !in_code {
                    plain.push(c);
                }
            }
            let mut rest = plain.as_str();
            while let Some(at) = rest.find("](") {
                let after = &rest[at + 2..];
                let Some(end) = after.find(')') else { break };
                targets.extend(after[..end].split_whitespace().next().map(str::to_owned));
                rest = &after[end + 1..];
            }
            let trimmed = plain.trim_start();
            if trimmed.starts_with('[') {
                if let Some(at) = trimmed.find("]:") {
                    targets.extend(
                        trimmed[at + 2..]
                            .split_whitespace()
                            .next()
                            .map(str::to_owned),
                    );
                }
            }
        }
        targets
    }
    /// `from`（配布物の中の名前）から見た相対の `target` が指す、配布物の中の名前（`..` をたどる。根より上へ出れば None）。
    fn resolve_in_bundle(from: &str, target: &str) -> Option<String> {
        let mut parts: Vec<&str> = from.split('/').collect();
        parts.pop();
        for part in target.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                part => parts.push(part),
            }
        }
        Some(parts.join("/"))
    }
    #[test]
    fn markdown_link_scanner_and_resolver() {
        let text = "[a](x.md) と [`b`](../y.md#h \"題\") と `[c](skip.md)` と ![i](img/p.png)\n\
                    ```\n[d](skip2.md)\n```\n[ref]: docs/z.md\n[e](https://example.invalid/q) <https://x>";
        assert_eq!(
            markdown_link_targets(text),
            [
                "x.md",
                "../y.md#h",
                "img/p.png",
                "docs/z.md",
                "https://example.invalid/q"
            ]
        );
        assert_eq!(
            resolve_in_bundle("docs/en/GUIDE.md", "../../LICENSE").unwrap(),
            "LICENSE"
        );
        assert_eq!(
            resolve_in_bundle("docs/GUIDE.md", "en/GUIDE.md").unwrap(),
            "docs/en/GUIDE.md"
        );
        assert_eq!(
            resolve_in_bundle("README.md", "docs/./GUIDE.md").unwrap(),
            "docs/GUIDE.md"
        );
        // 配布物の根より上へ出るリンクは、どこにも解決できない。
        assert!(resolve_in_bundle("README.md", "../x.md").is_none());
        assert!(resolve_in_bundle("docs/GUIDE.md", "../../x.md").is_none());
    }
    /// 配布物に入れる文書の相対のリンクが、配布物の中で切れない（開発の文書・crates/ の README などへは GitHub の URL で張る）。
    #[test]
    fn links_in_bundled_documents_resolve_inside_the_bundle() {
        let names = payload_names(WINDOWS_ARCHIVE);
        let mut broken = Vec::new();
        let mut checked = 0;
        for name in &names {
            // 許諾の束は `tools/third-party.py` が作る（リポジトリには無い）。
            if !name.ends_with(".md") || name == "DEPENDENCIES.md" {
                continue;
            }
            let text = fs::read_to_string(root().join(name)).unwrap();
            for target in markdown_link_targets(&text) {
                if target.starts_with('#')
                    || target.contains("://")
                    || target.starts_with("mailto:")
                {
                    continue;
                }
                let path = target.split(['#', '?']).next().unwrap();
                let resolved = resolve_in_bundle(name, path);
                checked += 1;
                if !resolved.is_some_and(|r| names.contains(&r)) {
                    broken.push(format!("{name} -> {target}"));
                }
            }
        }
        assert!(checked > 40, "リンクの走査が空に近い: {checked}");
        assert!(
            broken.is_empty(),
            "配布物の中で切れるリンク:\n{}",
            broken.join("\n")
        );
    }
    #[test]
    fn stage_keeps_folders_and_drops_the_previous_stage() {
        let d = Scratch::new();
        let stage = d.0.join("stage");
        fs::create_dir_all(stage.join("docs")).unwrap();
        fs::write(stage.join("docs/OLD.md"), "old").unwrap();
        let entries = fake_payload(&d.0, WINDOWS_ARCHIVE);
        stage_payload(&entries, &stage).unwrap();
        assert!(!stage.join("docs/OLD.md").exists(), "前回の段が残っている");
        for name in payload_names(WINDOWS_ARCHIVE) {
            assert_eq!(fs::read_to_string(stage.join(&name)).unwrap(), name);
        }
        assert!(stage.join("docs/en/GUIDE.md").is_file());
        // 元が無ければ断る（中途半端な段を渡さない）。
        let broken = vec![("docs/x/y.md".to_owned(), d.0.join("missing"))];
        assert!(stage_payload(&broken, &stage).is_err());
    }
    #[test]
    fn archive_contents_must_match_the_payload_list() {
        let v = Version::new(1, 2, 3);
        for target in [
            WINDOWS_ARCHIVE,
            LINUX_ARCHIVE,
            LINUX_ARM_ARCHIVE,
            MACOS_ARCHIVE,
        ] {
            check_archive_contents(target, &v, &fake_archive(&v, target, &[], &[])).unwrap();
            // 文書が 1 つ欠けても、README が欠けても断る（名前つきで）。
            for missing in [
                "docs/en/GUIDE.md",
                "docs/PSD.md",
                "README.ja.md",
                "README.zh-TW.md",
            ] {
                let error =
                    check_archive_contents(target, &v, &fake_archive(&v, target, &[missing], &[]))
                        .unwrap_err()
                        .to_string();
                assert!(
                    error.contains("足りない") && error.contains(missing),
                    "{target}: {error}"
                );
            }
            // 入れない文書・一覧に無いファイルが紛れても断る。
            for extra in [
                "docs/DEVELOPMENT.md",
                "docs/RELEASING.md",
                "docs/NEW.md",
                "stray.txt",
            ] {
                let error =
                    check_archive_contents(target, &v, &fake_archive(&v, target, &[], &[extra]))
                        .unwrap_err()
                        .to_string();
                assert!(
                    error.contains("余計") && error.contains(extra),
                    "{target}: {error}"
                );
            }
            // アーカイブでないものは中身を読めずに断る。
            assert!(check_archive_contents(target, &v, b"archive").is_err());
        }
        // 同じ名前が 2 回入っている tar.gz（zip は作る時点で断られる）。
        let d = Scratch::new();
        let mut entries = fake_payload(&d.0, LINUX_ARCHIVE);
        entries.push(entries[3].clone());
        let path = d.0.join("dup.tar.gz");
        archive(&path, &entries, false).unwrap();
        let error = check_archive_contents(LINUX_ARCHIVE, &v, &fs::read(path).unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("重複") && error.contains(&entries[3].0),
            "{error}"
        );
    }
    /// macOS の zip は最上位のフォルダの名前が版を含む: 別の版のフォルダ名・フォルダの無い平らな zip・`__MACOSX` の項目は断る。
    #[test]
    fn the_macos_archive_must_sit_in_the_folder_of_its_own_version() {
        let v = Version::new(1, 2, 3);
        let other = Version::new(1, 2, 4);
        let bytes = fake_archive(&v, MACOS_ARCHIVE, &[], &[]);
        check_archive_contents(MACOS_ARCHIVE, &v, &bytes).unwrap();
        let error = check_archive_contents(MACOS_ARCHIVE, &other, &bytes)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("足りない") && error.contains("1.2.4"),
            "{error}"
        );
        // フォルダの無い（Windows と同じ平らな）zip
        let flat = fake_archive(&v, WINDOWS_ARCHIVE, &[], &[]);
        assert!(check_archive_contents(MACOS_ARCHIVE, &v, &flat).is_err());
        // ditto が足し得る、リソースフォークの AppleDouble の項目（実際の形: 最上位の `__MACOSX/<束のフォルダ>/._…`）
        let folder = macos::folder_name(&v);
        let stray_name = format!("__MACOSX/{folder}/._pigmentra");
        let stray = fake_archive(&v, MACOS_ARCHIVE, &[], &[stray_name.as_str()]);
        let error = check_archive_contents(MACOS_ARCHIVE, &v, &stray)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("余計") && error.contains(&stray_name),
            "{error}"
        );
    }
    #[test]
    fn verify_refuses_archives_whose_contents_differ_from_the_list() {
        let v = Version::new(1, 2, 3);
        let run = |dir: &Path, public: &str| {
            exec(&[
                "verify",
                "--version",
                "1.2.3",
                "--assets",
                dir.to_str().unwrap(),
                "--public-key",
                public,
            ])
        };
        let (d, public) = signed_dist(&v, &[0, 1]);
        run(&d.0, &public).unwrap();
        // 署名も大きさも SHA-256 も正しいが、文書が欠けた配布物 / 余計なファイルのある配布物は断る。
        for (target, name) in [(0, "docs/GUIDE.md"), (1, "docs/en/UNITY.md")] {
            let d = Scratch::new();
            fs::write(
                asset_path(&d.0, &v, target),
                fake_archive(&v, TARGETS[target], &[name], &[]),
            )
            .unwrap();
            if target == 0 {
                fs::write(asset_path(&d.0, &v, 2), "installer").unwrap();
            }
            updater(v.clone(), &d.0, true, || Ok(disposable_key())).unwrap();
            let public = hex::encode(disposable_key().verifying_key().to_bytes());
            let error = run(&d.0, &public).unwrap_err().to_string();
            assert!(
                error.contains(name) && error.contains("足りない"),
                "{error}"
            );
            assert!(
                error.contains(&asset_name(&v, TARGETS[target]).unwrap()),
                "{error}"
            );
        }
        for target in [0, 1] {
            let d = Scratch::new();
            fs::write(
                asset_path(&d.0, &v, target),
                fake_archive(&v, TARGETS[target], &[], &["docs/DEVELOPMENT.md"]),
            )
            .unwrap();
            if target == 0 {
                fs::write(asset_path(&d.0, &v, 2), "installer").unwrap();
            }
            updater(v.clone(), &d.0, true, || Ok(disposable_key())).unwrap();
            let public = hex::encode(disposable_key().verifying_key().to_bytes());
            let error = run(&d.0, &public).unwrap_err().to_string();
            assert!(
                error.contains("docs/DEVELOPMENT.md") && error.contains("余計"),
                "{error}"
            );
        }
    }
    /// インストーラーのスクリプト（`File`・`Delete`・`RMDir` と `DocFiles`）が、xtask の配布物の一覧と同じファイルを入れて消す。
    #[test]
    fn installer_script_installs_and_removes_exactly_the_payload() {
        use std::collections::BTreeSet;
        let script = fs::read_to_string(root().join("installer/pigmentra.nsi")).unwrap();
        let script = script.trim_start_matches('\u{feff}');
        let (mut installed, mut deleted, mut docs, mut folders) = (
            BTreeSet::new(),
            BTreeSet::new(),
            BTreeSet::new(),
            BTreeSet::new(),
        );
        let name = |rest: &str| {
            rest.trim_end_matches('"')
                .replace("${EXE}", "pigmentra.exe")
                .replace("${CLI_EXE}", "pigmentra-cli.exe")
                .replace("${UNINSTALLER}", "uninstall.exe")
        };
        for line in script.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("File \"${STAGE}\\") {
                installed.insert(name(rest));
            } else if let Some(rest) = line.strip_prefix("Delete \"$INSTDIR\\") {
                deleted.insert(name(rest));
            } else if let Some(rest) = line.strip_prefix("RMDir \"$INSTDIR\\") {
                folders.insert(name(rest));
            } else if let Some(rest) = line.strip_prefix("!insertmacro ${ACTION} ") {
                let quoted: Vec<_> = rest.split('"').skip(1).step_by(2).collect();
                assert_eq!(quoted.len(), 2, "{line}");
                docs.insert(format!("{}/{}", quoted[0].replace('\\', "/"), quoted[1]));
            }
        }
        // マクロの本体（`${DIR}\${NAME}`・`$R1`）は一覧ではない。
        installed.retain(|n| !n.contains('$'));
        deleted.retain(|n| !n.contains('$'));
        let names = payload_names(WINDOWS_ARCHIVE);
        let root_files: BTreeSet<String> =
            names.iter().filter(|n| !n.contains('/')).cloned().collect();
        let doc_files: BTreeSet<String> =
            names.iter().filter(|n| n.contains('/')).cloned().collect();
        assert_eq!(installed, root_files, "File の一覧が配布物の一覧と違う");
        assert_eq!(docs, doc_files, "DocFiles の一覧が配布物の一覧と違う");
        let mut expected_deleted = root_files.clone();
        expected_deleted.insert("uninstall.exe".into());
        assert_eq!(
            deleted, expected_deleted,
            "アンインストールで消すファイルが入れるファイルと違う"
        );
        // 文書のフォルダは、空になったら消す（`RMDir` は空のときだけ消す。`/r` は使わない）。
        let expected_folders: BTreeSet<String> = doc_files
            .iter()
            .flat_map(|n| {
                let parts: Vec<_> = n.split('/').collect();
                (1..parts.len()).map(move |i| parts[..i].join("\\"))
            })
            .collect();
        assert_eq!(folders, expected_folders);
        assert!(
            !script.contains("RMDir /r \"$INSTDIR"),
            "入れ先を丸ごとは消さない"
        );
    }

    // ───────── 試験版の置き場（beta-channel） ─────────

    /// 試験版 `version`（zip・インストーラー）を、使い捨ての鍵で署名した置き場と、その公開鍵。
    fn beta_dist(version: &str) -> (Scratch, String) {
        signed_dist(&Version::parse(version).unwrap(), &[0])
    }
    fn channel_args<'a>(
        version: &'a str,
        assets: &'a Path,
        key: &'a str,
        output: &'a Path,
        existing: Option<&'a Path>,
    ) -> Vec<&'a str> {
        let mut list = vec![
            "beta-channel",
            "--version",
            version,
            "--assets",
            assets.to_str().unwrap(),
            "--public-key",
            key,
            "--output",
            output.to_str().unwrap(),
        ];
        if let Some(path) = existing {
            list.extend(["--existing", path.to_str().unwrap()]);
        }
        list
    }
    #[test]
    fn beta_channel_copies_the_signed_manifest_unchanged_and_the_app_accepts_it_at_the_beta_url() {
        let (dist, key) = beta_dist("1.2.0-rc.1");
        let out = Scratch::new();
        exec(&channel_args("1.2.0-rc.1", &dist.0, &key, &out.0, None)).unwrap();
        // 原本のバイト列のまま（再署名しない）。一時ファイルは残らない
        let original = fs::read(dist.0.join(UPDATER_FILE)).unwrap();
        assert_eq!(fs::read(out.0.join(UPDATER_FILE)).unwrap(), original);
        assert_eq!(fs::read_dir(&out.0).unwrap().count(), 1);
        // 写した物を試験版の置き場の URL で返す偽の口に置くと、同じ鍵で検証を通り、試験版が見つかる
        struct Place(Vec<u8>);
        impl Transport for Place {
            fn get(
                &self,
                url: &str,
                _: usize,
            ) -> std::result::Result<Vec<u8>, pigmentra_update::Error> {
                if url == pigmentra_update::BETA_UPDATER_URL {
                    Ok(self.0.clone())
                } else {
                    Err(pigmentra_update::Error("通信できません".into()))
                }
            }
        }
        let client = UpdateClient::with_public_key(
            Place(fs::read(out.0.join(UPDATER_FILE)).unwrap()),
            public_key_bytes(&key).unwrap(),
        )
        .unwrap();
        let found = client
            .check_channels(
                pigmentra_update::UPDATER_URL,
                Some(pigmentra_update::BETA_UPDATER_URL),
                &Version::new(1, 1, 0),
                TARGETS[0],
            )
            .unwrap()
            .unwrap();
        assert_eq!(found.version().to_string(), "1.2.0-rc.1");
        // 別の鍵を信じるアプリは受けない
        let other = UpdateClient::with_public_key(
            Place(fs::read(out.0.join(UPDATER_FILE)).unwrap()),
            SigningKey::from_bytes(&[43; 32]).verifying_key().to_bytes(),
        )
        .unwrap();
        assert!(other
            .check(
                pigmentra_update::BETA_UPDATER_URL,
                &Version::new(1, 1, 0),
                TARGETS[0],
                true
            )
            .is_err());
    }
    #[test]
    fn beta_channel_refuses_versions_that_are_not_beta_and_leaves_no_file() {
        for version in ["1.2.0", "1.2.0-preview.1", "1.2.0-rc1", "1.2.0-rc"] {
            let (dist, key) = beta_dist(version);
            let out = Scratch::new();
            // 前の実行の残りも消す（古い置き場の物を、今回の成果として渡さない）
            fs::write(out.0.join(UPDATER_FILE), "stale").unwrap();
            assert!(
                exec(&channel_args(version, &dist.0, &key, &out.0, None)).is_err(),
                "{version}"
            );
            assert_no_metadata(&out.0);
        }
    }
    #[test]
    fn beta_channel_checks_the_signature_and_the_assets_before_copying() {
        let (dist, key) = beta_dist("1.2.0-rc.1");
        let version = Version::parse("1.2.0-rc.1").unwrap();
        // 別の鍵
        let out = Scratch::new();
        let other = hex::encode(SigningKey::from_bytes(&[43; 32]).verifying_key().to_bytes());
        assert!(exec(&channel_args("1.2.0-rc.1", &dist.0, &other, &out.0, None)).is_err());
        assert_no_metadata(&out.0);
        // 版が違う（更新情報は 1.2.0-rc.1 のもの）
        assert!(exec(&channel_args("1.2.0-rc.2", &dist.0, &key, &out.0, None)).is_err());
        assert_no_metadata(&out.0);
        // 公開後に配布物が差し替えられた（大きさ・SHA-256 が合わない）
        fs::write(
            asset_path(&dist.0, &version, 0),
            b"replaced after the draft",
        )
        .unwrap();
        assert!(exec(&channel_args("1.2.0-rc.1", &dist.0, &key, &out.0, None)).is_err());
        assert_no_metadata(&out.0);
        // 署名の無い更新情報
        let (unsigned, key) = beta_dist("1.2.0-rc.1");
        fs::write(
            unsigned.0.join(UPDATER_FILE),
            serde_json::to_vec(&Envelope {
                payload: serde_json::to_string(&Manifest {
                    schema: UPDATER_SCHEMA,
                    version: version.to_string(),
                    assets: vec![],
                })
                .unwrap(),
                signature: None,
            })
            .unwrap(),
        )
        .unwrap();
        assert!(exec(&channel_args("1.2.0-rc.1", &unsigned.0, &key, &out.0, None)).is_err());
        assert_no_metadata(&out.0);
    }
    #[test]
    fn beta_channel_never_moves_the_place_back_to_an_older_or_the_same_beta() {
        let written = |out: &Scratch| out.0.join(UPDATER_FILE).exists();
        let (dist, key) = beta_dist("1.2.0-rc.2");
        let place = Scratch::new();
        let held = |version: &str| {
            let (d, _) = beta_dist(version);
            let path = place.0.join(format!("held-{version}.json"));
            fs::copy(d.0.join(UPDATER_FILE), &path).unwrap();
            path
        };
        // 置き場の版が同じ・新しい（rc.10 は rc.2 より新しい。辞書順ではない）: 置き換えない（成功で、何も書かない）
        for older_or_same in ["1.2.0-rc.2", "1.2.0-rc.10", "1.3.0-beta.1"] {
            let out = Scratch::new();
            let existing = held(older_or_same);
            exec(&channel_args(
                "1.2.0-rc.2",
                &dist.0,
                &key,
                &out.0,
                Some(&existing),
            ))
            .unwrap();
            assert!(!written(&out), "{older_or_same}");
        }
        // 置き場の版が古い・置き場が空・壊れている・まだ無い: 置く
        let garbage = place.0.join("garbage.json");
        fs::write(&garbage, "not json").unwrap();
        for existing in [
            held("1.2.0-rc.1"),
            held("1.2.0-beta.7"),
            garbage,
            place.0.join("absent.json"),
        ] {
            let out = Scratch::new();
            exec(&channel_args(
                "1.2.0-rc.2",
                &dist.0,
                &key,
                &out.0,
                Some(&existing),
            ))
            .unwrap();
            assert!(written(&out), "{existing:?}");
        }
    }
}

mod macos {
    use xtask::macos::*;
    #[allow(unused_imports)]
    use {
        pigmentra_update::{asset_name, MACOS_ARCHIVE, MACOS_TRIPLES},
        semver::Version,
        std::{
            ffi::OsString,
            fs,
            path::{Path, PathBuf},
            process::{Command, Stdio},
        },
        xtask::{
            check_archive_contents, check_docs_listed, cli_exe_name, exe_name, remove_if_present,
            require_sources, root, run, third_party, workspace_version, Result, BUNDLED_DOCS,
            ROOT_FILES,
        },
    };

    fn version() -> Version {
        Version::parse("0.6.0").unwrap()
    }

    /// `<key>K</key>` の次の値の行（`<string>…</string>` か `<true/>`）。
    fn value_of(plist: &str, key: &str) -> Option<String> {
        let mut lines = plist.lines().map(str::trim);
        while let Some(line) = lines.next() {
            if line == format!("<key>{key}</key>") {
                return lines.next().map(str::to_owned);
            }
        }
        None
    }

    #[test]
    fn info_plist_names_the_app_the_version_and_the_bundle() {
        let plist = info_plist(&version());
        let string = |key: &str| {
            let value = value_of(&plist, key).unwrap_or_else(|| panic!("{key} が無い"));
            value
                .strip_prefix("<string>")
                .and_then(|v| v.strip_suffix("</string>"))
                .unwrap_or_else(|| panic!("{key} が文字列ではない: {value}"))
                .to_owned()
        };
        assert_eq!(string("CFBundleIdentifier"), "net.puetsua.pigmentra");
        assert_eq!(string("CFBundleExecutable"), "pigmentra");
        assert_eq!(string("CFBundleName"), "Pigmentra");
        assert_eq!(string("CFBundlePackageType"), "APPL");
        assert_eq!(string("CFBundleShortVersionString"), "0.6.0");
        assert_eq!(string("CFBundleVersion"), "0.6.0");
        assert_eq!(string("CFBundleIconFile"), "Pigmentra");
        assert_eq!(string("LSMinimumSystemVersion"), MIN_MACOS);
        assert_eq!(
            string("NSHumanReadableCopyright"),
            "Copyright (c) 2026 Puetsua"
        );
        assert_eq!(
            value_of(&plist, "NSHighResolutionCapable").unwrap(),
            "<true/>"
        );
        // 同じ鍵を 2 度書かない
        let keys: Vec<&str> = plist
            .lines()
            .filter_map(|l| l.trim().strip_prefix("<key>")?.strip_suffix("</key>"))
            .collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "{keys:?}");
        // アプリが受けていない関連付けは載せない
        assert!(
            !plist.contains("CFBundleDocumentTypes")
                && !plist.contains("UTExportedTypeDeclarations")
        );
    }

    #[test]
    fn the_shown_version_is_three_integers_and_the_build_number_tells_betas_apart() {
        // 表示の版は x.y.z の整数だけ（試験版の識別子を入れない）。ビルド番号は、正式版は x.y.z、試験版は識別子の番号を足した x.y.z.N
        for (text, shown, number) in [
            ("0.6.0", "0.6.0", "0.6.0"),
            ("0.6.1-rc.2", "0.6.1", "0.6.1.2"),
            ("1.2.3-beta.10", "1.2.3", "1.2.3.10"),
            ("1.2.3-alpha.1", "1.2.3", "1.2.3.1"),
            // 番号の無い識別子（配布の事前確認が断る形）でも、整数の並びを崩さない
            ("1.2.3-preview", "1.2.3", "1.2.3.0"),
        ] {
            let version = Version::parse(text).unwrap();
            let plist = info_plist(&version);
            assert_eq!(
                value_of(&plist, "CFBundleShortVersionString").unwrap(),
                format!("<string>{shown}</string>"),
                "{text}"
            );
            assert_eq!(
                value_of(&plist, "CFBundleVersion").unwrap(),
                format!("<string>{number}</string>"),
                "{text}"
            );
            // どちらも、整数だけを点でつないだ形
            for value in [shown, number] {
                assert!(
                    value.split('.').all(|part| part.parse::<u64>().is_ok()),
                    "{value}"
                );
            }
        }
        // 同じ x.y.z の試験版どうしと正式版は、ビルド番号が違う
        let number = |text: &str| build_number(&Version::parse(text).unwrap());
        assert_ne!(number("0.6.1-rc.1"), number("0.6.1-rc.2"));
        assert_ne!(number("0.6.1-rc.2"), number("0.6.1"));
    }

    #[test]
    fn info_plist_is_well_formed_and_builds_for_the_workspace_version() {
        // 実際のワークスペースの版でも作れる（xtask 自身の版 = ワークスペースの版）
        let actual = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        assert!(
            info_plist(&actual).contains(&format!("<string>{}</string>", short_version(&actual)))
        );
        // 整った XML（タグの開閉が合い、宣言と plist の根がある）
        let plist = info_plist(&version());
        assert!(plist.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist"));
        assert!(
            plist.contains("<plist version=\"1.0\">\n<dict>\n")
                && plist.ends_with("</dict>\n</plist>\n")
        );
        assert_eq!(
            plist.matches("<key>").count(),
            plist.matches("</key>").count()
        );
        assert_eq!(
            plist.matches("<string>").count(),
            plist.matches("</string>").count()
        );
    }

    #[test]
    fn the_build_clears_every_earlier_output_first_so_a_failed_build_leaves_nothing_stale() {
        let dir = root()
            .join("target/xtask-tests")
            .join(format!("macos-outputs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let outputs = build_outputs(&dir);
        // 2 つのターゲットと universal の、アプリとコマンドライン
        assert_eq!(outputs.len(), 6);
        for triple in [
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "universal-apple-darwin",
        ] {
            for name in ["pigmentra", "pigmentra-cli"] {
                assert!(
                    outputs.contains(&dir.join("target").join(triple).join("release").join(name)),
                    "{triple} {name}"
                );
            }
        }
        for path in &outputs {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "前回の実行ファイル").unwrap();
        }
        // ほかのファイルは消さない
        let keep = dir.join("target/universal-apple-darwin/release/other");
        fs::write(&keep, "x").unwrap();
        clear_outputs(&dir).unwrap();
        assert!(outputs.iter().all(|path| !path.exists()));
        assert!(keep.exists());
        // 無いときも通る（初めてのビルド）
        clear_outputs(&dir).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn xml_escapes_the_characters_that_would_break_the_plist() {
        assert_eq!(xml("a&b<c>d"), "a&amp;b&lt;c&gt;d");
        assert_eq!(xml("0.6.0-rc.1"), "0.6.0-rc.1");
    }

    #[test]
    fn the_archive_holds_the_app_beside_the_same_documents_as_the_other_platforms() {
        let names = archive_names(&version());
        let folder = "pigmentra-0.6.0-macos-universal-experimental";
        assert_eq!(folder_name(&version()), folder);
        assert!(names.iter().all(|n| n.starts_with(&format!("{folder}/"))));
        // 名前が重ならず、Windows の区切りも無い
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
        assert!(names.iter().all(|n| !n.contains('\\')));
        for expected in [
            "Pigmentra.app/Contents/Info.plist",
            "Pigmentra.app/Contents/MacOS/pigmentra",
            "Pigmentra.app/Contents/MacOS/pigmentra-cli",
            "Pigmentra.app/Contents/Resources/Pigmentra.icns",
            "Pigmentra.app/Contents/_CodeSignature/CodeResources",
            "LICENSE",
            "README.md",
            "README.ja.md",
            "README.zh-TW.md",
            "THIRD_PARTY.md",
            "DEPENDENCIES.md",
            "THIRD_PARTY_LICENSES.txt",
            "docs/GUIDE.md",
            "docs/INSTALL.md",
            "docs/en/INSTALL.md",
            "docs/BUILDING.md",
        ] {
            assert!(
                names.contains(&format!("{folder}/{expected}")),
                "{expected}"
            );
        }
        // 開発の手順は、ほかの配布物と同じく入れない
        for left_out in ["docs/DEVELOPMENT.md", "docs/RELEASING.md"] {
            assert!(!names.iter().any(|n| n.ends_with(left_out)), "{left_out}");
        }
        // 文書と許諾の表記は、Windows・Linux の配布物と同じ一覧（実行ファイルと、Linux だけのメニューの登録の台本とアイコンを除く）
        let others: Vec<String> = xtask::payload_names(pigmentra_update::WINDOWS_ARCHIVE)
            .into_iter()
            .skip(2)
            .collect();
        let ours: Vec<String> = payload_names()
            .into_iter()
            .skip(app_files().len())
            .collect();
        assert_eq!(ours, others);
    }

    #[test]
    fn documents_come_from_the_repository_and_the_license_bundle_of_the_universal_target() {
        let root = root();
        let license_dir = root
            .join("target/third-party")
            .join(MACOS_ARCHIVE)
            .join("pigmentra-app");
        let found = documents(&root, &license_dir);
        // `.app` の中の物は含まない（bundle が作る）。文書と許諾の表記は、Windows・Linux の配布物と同じ名前
        assert_eq!(found.len(), ROOT_FILES.len() + BUNDLED_DOCS.len());
        for (name, source) in &found {
            match name.as_str() {
                "DEPENDENCIES.md" => assert_eq!(source, &license_dir.join("THIRD_PARTY.md")),
                "THIRD_PARTY_LICENSES.txt" => {
                    assert_eq!(source, &license_dir.join("THIRD_PARTY_LICENSES.txt"))
                }
                _ => {
                    assert_eq!(source, &root.join(name));
                    assert!(source.is_file(), "{name} が無い");
                }
            }
        }
    }

    #[test]
    fn lipo_joins_the_two_slices_into_one_output() {
        let inputs = vec![PathBuf::from("a/pigmentra"), PathBuf::from("b/pigmentra")];
        let args = lipo_args(Path::new("out/pigmentra"), &inputs);
        assert_eq!(
            args,
            [
                "-create",
                "-output",
                "out/pigmentra",
                "a/pigmentra",
                "b/pigmentra"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn only_a_file_with_both_architectures_counts_as_universal() {
        check_archs("pigmentra", "x86_64 arm64\n").unwrap();
        check_archs("pigmentra", "arm64 x86_64").unwrap();
        for bad in ["arm64", "x86_64\n", "", "arm64 x86_64 arm64e", "arm64 i386"] {
            let error = check_archs("pigmentra", bad).unwrap_err().to_string();
            assert!(
                error.contains("universal ではありません"),
                "{bad:?}: {error}"
            );
        }
    }

    #[test]
    fn the_iconset_is_the_standard_set_made_from_the_existing_logo() {
        // 標準の 10 枚（16・32・128・256・512 の 1 倍と 2 倍）。2 倍は 1 倍の 2 倍の画素数
        let names: Vec<&str> = ICONSET.iter().map(|(name, _)| *name).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 10);
        for base in [16u32, 32, 128, 256, 512] {
            let size = |file: String| ICONSET.iter().find(|(n, _)| *n == file).map(|(_, s)| *s);
            assert_eq!(size(format!("icon_{base}x{base}.png")), Some(base));
            assert_eq!(size(format!("icon_{base}x{base}@2x.png")), Some(base * 2));
        }
        assert_eq!(
            ICONSET.iter().map(|(_, s)| *s).max(),
            Some(ICON_SOURCE_SIZE)
        );
        // 元は、今あるアプリのロゴ（新しく描かない）で、縮めずに最大の枚を作れる大きさ
        let source = root().join(ICON_SOURCE);
        assert_eq!(
            ICON_SOURCE,
            "crates/pigmentra-app/assets/logo/pigmentra-1024.png"
        );
        check_icon_source(&source).unwrap();
        let args = sips_args(&source, 64, Path::new("out/icon_32x32@2x.png"));
        assert_eq!(args[..3], ["-z", "64", "64"].map(OsString::from));
        assert_eq!(args[4], OsString::from("--out"));
    }

    #[test]
    fn a_logo_that_is_missing_small_or_not_a_png_is_refused() {
        let dir = root()
            .join("target/xtask-tests")
            .join(format!("macos-logo-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let check = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            fs::write(&path, bytes).unwrap();
            check_icon_source(&path).map_err(|e| e.to_string())
        };
        // 256 x 256 の PNG（今あるロゴの小さい方）は、縮めた物を引き延ばすことになるので断る
        let small =
            fs::read(root().join("crates/pigmentra-app/assets/logo/pigmentra-256.png")).unwrap();
        assert!(check("small.png", &small)
            .unwrap_err()
            .contains("256 x 256"));
        assert!(check("text.png", b"not a png at all, just text")
            .unwrap_err()
            .contains("PNG ではありません"));
        assert!(check_icon_source(&dir.join("absent.png")).is_err());
        assert_eq!(png_size(&small), Some((256, 256)));
        assert_eq!(png_size(b"\x89PNG\r\n\x1a\n"), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_zip_keeps_the_bundle_whole_and_signs_it_ad_hoc() {
        // 束ごと zip にして、リソースフォーク・拡張属性・検疫の印は入れない
        let args = ditto_args(Path::new("work/folder"), Path::new("out.tmp"));
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            text,
            [
                "-c",
                "-k",
                "--keepParent",
                "--norsrc",
                "--noextattr",
                "--noqtn",
                "work/folder",
                "out.tmp"
            ]
        );
        // ad-hoc は証明書の名前に `-`。署名は束の中の実行ファイルにも及ぶ。識別子は付けない
        // （束は Info.plist の識別子、束の中のコマンドラインはファイル名から付き、同じ識別子にならない）
        let sign: Vec<String> = codesign_args(Path::new("work/Pigmentra.app"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            sign,
            ["--force", "--deep", "--sign", "-", "work/Pigmentra.app"]
        );
        assert!(!sign.iter().any(|a| a.contains("identifier")));
        assert_eq!(MACOS_TRIPLES.len(), 2);
    }

    #[test]
    fn the_universal_build_is_refused_outside_macos_with_the_tools_it_needs() {
        if cfg!(target_os = "macos") {
            return;
        }
        let error = bundle().unwrap_err().to_string();
        assert!(
            error.contains("macOS の上でだけ") && error.contains("codesign"),
            "{error}"
        );
        let error = build(|_| Command::new("true")).unwrap_err().to_string();
        assert!(error.contains("macOS の上でだけ"), "{error}");
    }
}

mod netguard {
    use serde_json::json;
    use xtask::netguard::*;
    #[allow(unused_imports)]
    use {
        std::{
            collections::{BTreeMap, BTreeSet, HashMap},
            fs,
            path::{Path, PathBuf},
        },
        xtask::netguard::allowed::*,
        xtask::netguard::deps::*,
        xtask::netguard::lex::*,
        xtask::netguard::markers::*,
        xtask::{root, Result},
    };

    const DEMO: &str = "crates/demo/src/lib.rs";

    fn scan_one(text: &str) -> Scan {
        scan_sources(&[(DEMO.to_owned(), text.to_owned())])
    }

    fn marks(text: &str) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = scan_one(text).hits.iter().map(|h| h.mark).collect();
        found.sort();
        found.dedup();
        found
    }

    /// 印ごとの、その印だけ（か、その印を含む）の作り物のソース。`MARKERS` の全部にあること（足した印に試験を付け忘れない）。
    const SNIPPETS: &[(&str, &str)] = &[
        ("TcpStream", "fn f() { let _ = TcpStream::connect(a); }"),
        ("TcpListener", "fn f() { let _ = TcpListener::bind(a); }"),
        ("TcpSocket", "fn f() { let s = TcpSocket::new_v4(); }"),
        ("UdpSocket", "fn f() { let s = UdpSocket::bind(a); }"),
        ("ToSocketAddrs", "fn f(a: impl ToSocketAddrs) {}"),
        (
            "to_socket_addrs",
            "fn f() { let a = host.to_socket_addrs(); }",
        ),
        ("std::net", "use std::net::Ipv4Addr;"),
        (
            "tokio::net",
            "fn f() { let l = tokio::net::Foo::from_std(s); }",
        ),
        (
            "socket2",
            "fn f() { let s = socket2::Socket::new(d, t, None); }",
        ),
        ("mio", "fn f() { let p = mio::Poll::new(); }"),
        (
            "libc::socket",
            "fn f() { unsafe { libc::socket(2, 1, 0) }; }",
        ),
        (
            "libc::connect",
            "fn f() { unsafe { libc::connect(s, a, n) }; }",
        ),
        ("libc::bind", "fn f() { unsafe { libc::bind(s, a, n) }; }"),
        (
            "libc::sendto",
            "fn f() { unsafe { libc::sendto(s, b, n, 0, a, l) }; }",
        ),
        (
            "libc::getaddrinfo",
            "fn f() { unsafe { libc::getaddrinfo(h, s, a, r) }; }",
        ),
        (
            "getaddrinfo",
            "extern \"C\" { fn getaddrinfo(h: *const u8); }",
        ),
        (
            "gethostbyname",
            "extern \"C\" { fn gethostbyname(h: *const u8); }",
        ),
        ("AF_INET", "const D: i32 = AF_INET6;"),
        ("SOCK_STREAM", "const T: i32 = SOCK_STREAM;"),
        ("SOCK_DGRAM", "const T: i32 = SOCK_DGRAM;"),
        ("WSA", "fn f() { WSAStartup(0x202, &mut data); }"),
        (
            "WinSock",
            "use windows::Win32::Networking::WinSock::SOCKET;",
        ),
        ("hyper", "use hyper::Request;"),
        ("hyper_util", "use hyper_util::rt::TokioIo;"),
        ("WinHttp", "fn f() { WinHttpOpen(a, b, c, d, 0); }"),
        ("reqwest", "fn f() { let c = reqwest::Client::new(); }"),
        ("ureq", "fn f() { ureq::get(u); }"),
        ("isahc", "fn f() { isahc::get(u); }"),
        ("surf", "fn f() { surf::get(u); }"),
        ("attohttpc", "fn f() { attohttpc::get(u); }"),
        ("minreq", "fn f() { minreq::get(u); }"),
        ("curl", "fn f() { let e = curl::easy::Easy::new(); }"),
        ("tungstenite", "fn f() { tungstenite::connect(u); }"),
        ("quinn", "fn f() { quinn::Endpoint::client(a); }"),
        ("h2", "fn f() { h2::client::handshake(io); }"),
        ("rustls", "fn f() { rustls::ClientConfig::builder(); }"),
        ("native_tls", "fn f() { native_tls::TlsConnector::new(); }"),
        (
            "openssl",
            "fn f() { openssl::ssl::SslConnector::builder(m); }",
        ),
        ("\"curl\"", "const C: &str = \"curl\";"),
        ("\"http://\"", "const U: &str = \"http://example.com/x\";"),
        (
            "\"https://\"",
            "const U: &str = \"see https://example.com/x\";",
        ),
        (
            "Command::new",
            "fn f() { let c = std::process::Command::new(\"sh\"); }",
        ),
        ("libc::system", "fn f() { unsafe { libc::system(c) }; }"),
        (
            "ShellExecute",
            "fn f() { ShellExecuteW(h, v, u, p, d, 1); }",
        ),
        ("xdg-open", "const O: &str = \"xdg-open\";"),
        ("open::that", "fn f() { open::that(url); }"),
        ("open::with", "fn f() { open::with(url, app); }"),
        ("opener", "fn f() { opener::open(u); }"),
        ("webbrowser", "fn f() { webbrowser::open(u); }"),
        ("open_url", "fn f() { ctx.open_url(u); }"),
        ("OpenUrl", "fn f() { let o = OpenUrl::new_tab(u); }"),
        ("hyperlink", "fn f() { ui.hyperlink(u); }"),
        ("hyperlink_to", "fn f() { ui.hyperlink_to(t, u); }"),
        (
            "tokio::process",
            "fn f() { let c = tokio::process::Command::from(s); }",
        ),
        (
            "async_process",
            "fn f() { let c = async_process::Command::from(s); }",
        ),
        (
            "rustix::net",
            "fn f() { let s = rustix::net::socket(d, t, p); }",
        ),
        (
            "nix::sys::socket",
            "use nix::sys::socket::{socket, AddressFamily};",
        ),
        ("send_to", "fn f() { sock.send_to(b, a); }"),
        (
            "WinInet",
            "use windows::Win32::Networking::WinInet::HINTERNET;",
        ),
        ("InternetOpen", "fn f() { InternetOpenW(a, 0, p, p, 0); }"),
        (
            "InternetConnect",
            "fn f() { InternetConnectW(h, s, 80, u, p, 3, 0, 0); }",
        ),
        (
            "Urlmon",
            "use windows::Win32::System::Com::Urlmon::URLOpenStreamW;",
        ),
        (
            "URLDownloadToFile",
            "fn f() { URLDownloadToFileW(c, u, f, 0, cb); }",
        ),
        ("HttpClient", "fn f() { let c = HttpClient::new(); }"),
        ("Networking", "use windows::Win32::Networking::Foo;"),
        (
            "NetworkManagement",
            "use windows::Win32::NetworkManagement::IpHelper::X;",
        ),
    ];

    #[test]
    fn every_marker_is_found_in_made_up_source() {
        let named: BTreeSet<&str> = SNIPPETS.iter().map(|(name, _)| *name).collect();
        let known: BTreeSet<&str> = MARKERS.iter().map(|(name, _)| *name).collect();
        assert_eq!(named, known, "MARKERS と SNIPPETS の印が食い違っています");
        assert_eq!(
            SNIPPETS.len(),
            MARKERS.len(),
            "SNIPPETS に同じ印が 2 回あります"
        );
        for (name, text) in SNIPPETS {
            assert!(
                marks(text).contains(name),
                "{name} を含む作り物のソースが見つかりません: {text}"
            );
        }
    }

    #[test]
    fn comments_and_idents_in_strings_are_not_code() {
        let source = r##"
                // TcpStream は使わない
                /// http://127.0.0.1:1/mcp
                //! Command::new
                /* UdpSocket /* nested Command::new */ still comment */
                fn f<'a>(x: &'a str) -> &'a str {
                    let _ = ('{', '}', '"', '\'', '\\', b'x', "TcpStream", r#"UdpSocket"#);
                    x
                }
            "##;
        assert_eq!(marks(source), Vec::<&str>::new());
    }

    #[test]
    fn strings_of_every_kind_are_read() {
        let source = r####"
                const A: &str = "https://a.example";
                const B: &str = r#"https://b.example"#;
                const C: &[u8] = b"http://c.example";
                const D: &str = r###"quote " and "# inside, then https://d.example"###;
                const E: &str = "multi
    line https://e.example";
                fn after() { let _ = std::process::Command::new("x"); }
            "####;
        let scan = scan_one(source);
        let https: Vec<usize> = scan
            .hits
            .iter()
            .filter(|h| h.mark == "\"https://\"")
            .map(|h| h.line)
            .collect();
        assert_eq!(https, vec![2, 3, 5, 6], "行番号は元のファイルの行");
        assert!(scan
            .hits
            .iter()
            .any(|h| h.mark == "\"http://\"" && h.line == 4));
        let command = scan.hits.iter().find(|h| h.mark == "Command::new").unwrap();
        assert_eq!(command.line, 8, "複数行の文字列のあとの行番号");
    }

    #[test]
    fn raw_identifiers_and_lifetimes_do_not_hide_code() {
        let source =
            "fn f<'a>(r#type: &'a str) { let l: &'static str = x; let _ = TcpStream::connect(a); }";
        assert_eq!(marks(source), vec!["TcpStream"]);
    }

    #[test]
    fn test_only_items_are_not_shipped_but_the_code_after_them_is() {
        let source = r#"
                #[cfg(test)]
                mod tests {
                    use std::net::TcpStream;
                    const BRACE: &str = "}";
                    fn t() { let _ = TcpStream::connect(a); }
                }
                #[cfg(test)]
                fn helper() -> [u8; 4] { let _ = Command::new("x"); [0; 4] }
                #[cfg(test)]
                use std::net::UdpSocket;
                #[cfg(test)]
                const TABLE: [u8; 2] = [1, 2];
                #[cfg(test)]
                thread_local! { static N: u8 = const { 0 }; }
                #[cfg(all(test, windows))]
                fn windows_helper() { WinHttpOpen(); }
                struct S {
                    #[cfg(test)]
                    builds: Foo<TcpListener, u8>,
                    kept: u8,
                }
                fn mixed() {
                    #[cfg(test)]
                    if x { Command::new("a"); } else { Command::new("b"); }
                    #[cfg(test)]
                    Command::new("c");
                    let last = ShellExecuteW(a);
                }
            "#;
        // 試験の項目の中身は印にならず、後ろの本番のコード（ShellExecute だけ）が残る
        assert_eq!(marks(source), vec!["ShellExecute"]);
    }

    #[test]
    fn cfg_that_can_ship_is_still_scanned() {
        assert_eq!(
            marks("#[cfg(any(test, windows))] fn f() { WinHttpOpen(); }"),
            vec!["WinHttp"]
        );
        assert_eq!(
            marks("#[cfg(not(test))] fn f() { Command::new(\"x\"); }"),
            vec!["Command::new"]
        );
        assert_eq!(
            marks("#![cfg(test)]\nfn f() { Command::new(\"x\"); }"),
            Vec::<&str>::new(),
            "ファイル全体がテスト"
        );
    }

    #[test]
    fn files_of_test_modules_are_not_scanned() {
        let hit = "fn f() { let _ = Command::new(\"x\"); }";
        let files = [
            (
                "crates/demo/src/lib.rs",
                "#[cfg(test)]\nmod tests;\nmod shipped;\n#[cfg(test)]\nmod helpers;\n",
            ),
            ("crates/demo/src/tests.rs", hit),
            (
                "crates/demo/src/shipped.rs",
                "#[cfg(test)]\nmod t;\nfn g() {}\n",
            ),
            ("crates/demo/src/shipped/t.rs", hit),
            ("crates/demo/src/helpers/mod.rs", hit),
            ("crates/demo/src/helpers/deeper.rs", hit),
            ("crates/demo/src/other.rs", hit),
        ]
        .map(|(file, text)| (file.to_owned(), text.to_owned()));
        let scan = scan_sources(&files);
        let hit_files: Vec<&str> = scan.hits.iter().map(|h| h.file.as_str()).collect();
        assert_eq!(hit_files, vec!["crates/demo/src/other.rs"]);
    }

    fn allow(file: &'static str, mark: &'static str, count: Count) -> Allow {
        Allow {
            file,
            mark,
            count,
            why: "テストの理由",
        }
    }

    #[test]
    fn an_unlisted_mark_names_the_file_the_line_and_how_to_allow_it() {
        let scan = scan_one(
            "fn f() {}\n\nfn g() { let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, p)); }\n",
        );
        let report = evaluate(&scan, &[]);
        assert_eq!(report.violations.len(), 1);
        let text = &report.violations[0];
        assert!(text.contains("crates/demo/src/lib.rs:3"), "{text}");
        assert!(text.contains("TcpStream"), "{text}");
        assert!(text.contains("ALLOWED"), "{text}");
        assert!(text.contains("理由") || text.contains("README"), "{text}");
    }

    #[test]
    fn a_listed_mark_passes_and_the_count_is_pinned() {
        let one = "fn f() { let _ = Command::new(\"a\"); }";
        let two = "fn f() { let _ = Command::new(\"a\"); let _ = Command::new(\"b\"); }";
        let pinned = [allow(DEMO, "Command::new", Exactly(1))];
        let free = [allow(DEMO, "Command::new", AtLeastOne)];
        let ok = evaluate(&scan_one(one), &pinned);
        assert!(ok.violations.is_empty(), "{:?}", ok.violations);
        assert_eq!(ok.table.len(), 1);
        let more = evaluate(&scan_one(two), &pinned);
        assert_eq!(more.violations.len(), 1, "2 つ目の出口は落ちる");
        assert!(
            more.violations[0].contains("2 件"),
            "{}",
            more.violations[0]
        );
        assert!(evaluate(&scan_one(two), &free).violations.is_empty());
        // 一覧は印ごと: 別の印は通らない
        let other = evaluate(&scan_one("fn f() { ShellExecuteW(a); }"), &pinned);
        assert!(other.violations.iter().any(|v| v.contains("ShellExecute")));
    }

    #[test]
    fn a_row_that_matches_nothing_is_reported() {
        let report = evaluate(
            &scan_one("fn f() {}"),
            &[allow(DEMO, "TcpStream", AtLeastOne)],
        );
        assert_eq!(report.violations.len(), 1);
        assert!(
            report.violations[0].contains("見つかりません"),
            "{}",
            report.violations[0]
        );
    }

    fn endpoints(text: &str) -> Vec<String> {
        scan_one(text)
            .endpoints
            .into_iter()
            .map(|(_, _, call)| call)
            .collect()
    }

    #[test]
    fn bind_and_connect_must_name_the_loopback() {
        for ok in [
            "fn f() { TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))); }",
            "fn f() { TcpStream::connect((Ipv4Addr::LOCALHOST, port)); }",
            "fn f() { TcpStream::connect((\"127.0.0.1\", port)); }",
            "fn f() { StdListener::bind(\"[::1]:0\"); }",
            "fn f() { TcpStream::connect(format!(\"127.0.0.1:{port}\")); }",
            "fn f() { UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)); }",
            "fn f() { TcpListener::bind(\n    SocketAddr::new(\n        IpAddr::V4(Ipv4Addr::LOOPBACK),\n        port,\n    ),\n); }",
            "fn f() { TcpListener::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))); }",
            "fn f() { TcpStream::connect(std::net::SocketAddr::new(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), port)); }",
            "fn f() { Foo::bind(port); Bar::connect(host); }",
        ] {
            assert_eq!(endpoints(ok), Vec::<String>::new(), "{ok}");
        }
        for bad in [
            "fn f() { TcpListener::bind(\"0.0.0.0:80\"); }",
            "fn f() { TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)); }",
            "fn f() { TcpStream::connect((host, 80)); }",
            "fn f() { UdpSocket::bind((\"0.0.0.0\", 0)); }",
            "fn f() { TcpStream::connect_timeout(&addr, timeout); }",
            "fn f() {\n    let addr = Ipv4Addr::LOCALHOST;\n    TcpListener::bind(addr);\n}",
            "fn f() { TcpListener::bind(addr) /* LOCALHOST */; }",
            // LOCALHOST の文字があっても、宛先が決まらない形
            "fn f() { TcpStream::connect((host.unwrap_or(Ipv4Addr::LOCALHOST), port)); }",
            "fn f() { TcpListener::bind((if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST }, port)); }",
            "fn f() { TcpListener::bind(if lan { UNSPECIFIED } else { LOCALHOST }); }",
            "fn f() { TcpListener::bind(match mode { Lan => ADDR, _ => LOCALHOST }); }",
            "fn f() { let a = Ipv4Addr::LOCALHOST; let _ = TcpStream::connect((a, port)); }",
            "fn f() { TcpListener::bind((Ipv4Addr::LOCALHOST, port).max(any)); }",
            "fn f() { TcpStream::connect((Ipv4Addr::new(10, 0, 0, 1), port)); }",
            "fn f() { TcpListener::bind(SocketAddr::from((addr_from_settings(), port))); }",
            "fn f() { TcpListener::bind(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port)); }",
            "fn f() { TcpListener::bind(\"0.0.0.0:80\") /* \"127.0.0.1\" */; }",
            "fn f() { TcpStream::connect(format!(\"{host}:127\")); }",
        ] {
            assert_eq!(endpoints(bad).len(), 1, "{bad}");
        }
        let report = evaluate(&scan_one("fn f() { TcpListener::bind(a); }"), &[]);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("lib.rs:1") && v.contains("127.0.0.1")),
            "{:?}",
            report.violations
        );
    }

    #[test]
    fn an_aliased_socket_type_is_still_a_socket() {
        for bad in [
            "use std::net::TcpListener as L;\nfn f() { L::bind((\"0.0.0.0\", 80)); }",
            "use std::net::{TcpStream as S, Ipv4Addr};\nfn f() { S::connect((host, 80)); }",
            "use tokio::net::UdpSocket as Sock;\nfn f() { Sock::bind(addr); }",
            "type Conn = std::net::TcpStream;\nfn f() { Conn::connect(addr); }",
        ] {
            assert_eq!(endpoints(bad).len(), 1, "{bad}");
        }
        assert_eq!(
            endpoints(
                "use std::net::TcpListener as L;\nfn f() { L::bind((Ipv4Addr::LOCALHOST, 80)); }"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn process_commands_are_found_under_any_name() {
        for source in [
            "use std::process::Command as Cmd;\nfn f() { Cmd::new(\"x\"); }",
            "use std::process::{Stdio, Command as C2};\nfn f() { C2::new(\"x\"); }",
            "use std::process::Command;\nfn f() { Command::new(\"x\"); }",
            "use std::process::*;\nfn f() { Command::new(\"x\"); }",
            "use std::process as p;\nfn f() { p::Command::new(\"x\"); }",
            "use std::process;\nfn f() { process::Command::new(\"x\"); }",
            "use tokio::process::Command;\nfn f() { Command::new(\"x\"); }",
            "use tokio::process::Command as Tc;\nfn f() { Tc::new(\"x\"); }",
            "type Spawner = std::process::Command;\nfn f() { Spawner::new(\"x\"); }",
            "fn f() { std::process::Command::new(\"x\"); }",
            "fn f() { let c = Command::new(\"x\"); }",
        ] {
            assert!(marks(source).contains(&"Command::new"), "{source}");
        }
        assert!(marks("fn f() { tokio::process::Command::from(c); }").contains(&"tokio::process"));
    }

    #[test]
    fn a_command_type_of_the_program_itself_is_not_a_spawn() {
        for source in [
            "struct Command { name: String }\nimpl Command { fn new(n: &str) -> Command { Command { name: n.into() } } }\nfn f() { Command::new(\"x\"); }",
            "use xtask::commands::Command;\nfn f() { Command::new(\"x\"); }",
            "enum Command { A }\nfn f() { Command::new(); }",
            "fn f() { xtask::commands::Command::new(\"x\"); }",
            "use egui::Context as Command;\nfn f() { Command::new(); }",
        ] {
            assert!(!marks(source).contains(&"Command::new"), "{source}");
        }
    }

    fn scan_files(files: &[(&str, &str)]) -> Vec<(String, &'static str)> {
        let owned: Vec<(String, String)> = files
            .iter()
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect();
        let mut found: Vec<(String, &'static str)> = scan_sources(&owned)
            .hits
            .into_iter()
            .map(|h| (h.file, h.mark))
            .collect();
        found.sort();
        found.dedup();
        found
    }

    #[test]
    fn test_module_files_named_by_a_path_attribute_are_not_scanned() {
        let hit = "fn f() { std::process::Command::new(\"x\"); }";
        let found = scan_files(&[
            (
                "crates/demo/src/lib.rs",
                "#[cfg(test)]\n#[path = \"helpers/check.rs\"]\nmod check;\n#[path = \"real.rs\"]\nmod other_name;\n#[cfg(test)]\n#[path = \"../tests_support/up.rs\"]\nmod up;\n",
            ),
            ("crates/demo/src/helpers/check.rs", hit),
            ("crates/demo/src/real.rs", hit),
            ("crates/demo/src/check.rs", hit),
            ("crates/demo/tests_support/up.rs", hit),
        ]);
        // path で指された試験のファイルは除く。名前が同じだけの別のファイル（src/check.rs）と、道の指していないファイルは読む
        assert_eq!(
            found,
            vec![
                ("crates/demo/src/check.rs".to_owned(), "Command::new"),
                ("crates/demo/src/real.rs".to_owned(), "Command::new"),
            ]
        );
    }

    #[test]
    fn an_inner_cfg_test_removes_only_its_own_module() {
        let source = "
            mod a {
                #![cfg(test)]
                fn t() { std::process::Command::new(\"a\"); }
            }
            #[allow(dead_code)]
            pub mod b {
                #![cfg(test)]
                fn t() { ShellExecuteW(); }
            }
            mod c {
                fn real() { WinHttpOpen(); }
            }
            fn prod() { UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)); }
        ";
        assert_eq!(marks(source), vec!["UdpSocket", "WinHttp"]);
        // ファイルの先頭の `#![cfg(test)]` は丸ごと
        assert_eq!(
            marks("#![allow(unused)]\n#![cfg(test)]\nfn t() { UdpSocket::bind(a); }"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn code_after_a_test_only_arm_or_labelled_loop_is_still_read() {
        let arms = "
            fn f(x: u8) {
                match x {
                    #[cfg(test)]
                    0 => { std::process::Command::new(\"t\"); }
                    1 => { ShellExecuteW(); }
                    #[cfg(test)]
                    2 => std::process::Command::new(\"u\"),
                    _ => { WinHttpOpen(); }
                }
            }
        ";
        assert_eq!(marks(arms), vec!["ShellExecute", "WinHttp"]);
        let labelled = "
            fn g() {
                #[cfg(test)]
                'outer: loop { std::process::Command::new(\"x\"); break 'outer; }
                ShellExecuteW();
            }
        ";
        assert_eq!(marks(labelled), vec!["ShellExecute"]);
    }

    #[test]
    fn windows_network_features_are_found_by_name() {
        for feature in [
            "Win32_Networking",
            "Win32_Networking_WinSock",
            "Win32_NetworkManagement_IpHelper",
            "Networking",
            "Networking_Sockets",
            "Web",
            "Web_Http",
            "Win32_Web_InternetExplorer",
            "Win32_System_Com_Urlmon",
            "Win32_Data_Xml_MsXml",
        ] {
            assert!(is_windows_net_feature(feature), "{feature}");
        }
        for feature in [
            "Win32_UI_Shell",
            "Win32_System_Com",
            "Win32_Foundation",
            "Win32_Graphics_Dxgi",
            "Webbing",
            "Win32_Data_Xml",
        ] {
            assert!(!is_windows_net_feature(feature), "{feature}");
        }
    }

    #[test]
    fn resolved_windows_features_are_checked_not_only_the_declared_ones() {
        let with = |extra: &[&str]| {
            let mut m = meta(
                &good_direct(),
                &[
                    ("pigmentra-app", "windows", None),
                    ("pigmentra-mcp", "windows-sys", None),
                ],
            );
            let nodes = m["resolve"]["nodes"].as_array_mut().unwrap();
            for node in nodes.iter_mut() {
                match node["id"].as_str().unwrap() {
                    "windows" => {
                        node["features"] = json!(["Win32_Networking", "Win32_Networking_WinHttp"])
                    }
                    "windows-sys" => {
                        let mut f = vec![
                            "Win32_Networking",
                            "Win32_Networking_WinSock",
                            "Win32_NetworkManagement",
                            "Win32_NetworkManagement_IpHelper",
                        ];
                        f.extend(extra);
                        node["features"] = json!(f);
                    }
                    _ => {}
                }
            }
            check_metadata(&m)
        };
        assert_eq!(with(&[]), Vec::<String>::new());
        let found = with(&["Web_Http", "Win32_System_Com_Urlmon"]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|v| v.contains("windows-sys")));
    }

    #[test]
    fn the_allowed_list_is_well_formed() {
        let known: BTreeSet<&str> = MARKERS.iter().map(|(name, _)| *name).collect();
        let mut seen = BTreeSet::new();
        for row in ALLOWED {
            assert!(
                known.contains(row.mark),
                "{} の印 {} は MARKERS に無い",
                row.file,
                row.mark
            );
            assert!(
                row.why.trim().chars().count() >= 8,
                "{} の {} に理由が要る",
                row.file,
                row.mark
            );
            assert!(
                seen.insert((row.file, row.mark)),
                "{} の {} が二重",
                row.file,
                row.mark
            );
            assert!(
                row.file.starts_with("crates/") && !row.file.starts_with("crates/xtask/"),
                "{}",
                row.file
            );
            if let Exactly(n) = row.count {
                assert!(n > 0, "{} の {}", row.file, row.mark);
            }
        }
    }

    #[test]
    fn the_repository_keeps_to_the_allowed_network_surface() {
        let (report, files) = check_repository(&root()).unwrap();
        assert!(files > 300, "ソースを読めていません（{files} ファイル）");
        assert!(
            !report.table.is_empty(),
            "一覧の行が 1 つも使われていません"
        );
        assert!(
            report.violations.is_empty(),
            "通信の見張りに引っかかりました:\n- {}",
            report.violations.join("\n- ")
        );
    }

    #[test]
    fn the_scan_skips_xtask_and_reads_build_scripts() {
        let files = source_files(&root()).unwrap();
        assert!(files
            .iter()
            .all(|(file, _)| !file.starts_with("crates/xtask/")));
        assert!(files
            .iter()
            .any(|(file, _)| file == "crates/pigmentra-app/build.rs"));
        assert!(files
            .iter()
            .any(|(file, _)| file == "crates/pigmentra-mcp/src/http.rs"));
    }

    // ───────── 依存 ─────────

    #[test]
    fn the_lock_file_refuses_http_clients_and_the_like() {
        let lock = |names: &[&str]| {
            names
                .iter()
                .map(|n| format!("[[package]]\nname = \"{n}\"\nversion = \"1.0.0\"\n"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(check_lock(&lock(&["hyper", "tokio", "mio", "socket2", "open"])).is_empty());
        for (name, kind) in [
            ("reqwest", "HTTP"),
            ("ureq", "HTTP"),
            ("curl-sys", "HTTP"),
            ("tungstenite", "WebSocket"),
            ("quinn", "QUIC"),
            ("h2", "HTTP/2"),
            ("rustls", "TLS"),
            ("hickory-resolver", "名前の引き"),
            ("sentry", "テレメトリ"),
            ("axum", "待ち受け"),
        ] {
            let found = check_lock(&lock(&["hyper", name]));
            assert_eq!(found.len(), 1, "{name}");
            assert!(
                found[0].contains(name) && found[0].contains(kind),
                "{}",
                found[0]
            );
        }
        assert_eq!(check_lock("name = \"x\"\n"), Vec::<String>::new());
    }

    /// 作り物の `cargo metadata`。`direct` は（作業場所のクレート・依存の名前・機能）、`edges` は（元・先・種類。null は本番）。
    fn meta(
        direct: &[(&str, &str, &[&str])],
        edges: &[(&str, &str, Option<&str>)],
    ) -> serde_json::Value {
        let mut names: BTreeSet<&str> = ["pigmentra-app", "pigmentra-cli", "pigmentra-mcp"]
            .into_iter()
            .collect();
        for (from, to, _) in edges {
            names.extend([*from, *to]);
        }
        for (member, dep, _) in direct {
            names.extend([*member, *dep]);
        }
        let packages: Vec<_> = names
            .iter()
            .map(|name| {
                let dependencies: Vec<_> = direct
                    .iter()
                    .filter(|(member, _, _)| member == name)
                    .map(|(_, dep, features)| json!({ "name": dep, "features": features }))
                    .collect();
                json!({ "id": name, "name": name, "dependencies": dependencies })
            })
            .collect();
        let nodes: Vec<_> = names
            .iter()
            .map(|name| {
                let deps: Vec<_> = edges
                    .iter()
                    .filter(|(from, _, _)| from == name)
                    .map(|(_, to, kind)| json!({ "pkg": to, "dep_kinds": [{ "kind": kind }] }))
                    .collect();
                json!({ "id": name, "deps": deps })
            })
            .collect();
        json!({
            "workspace_members": ["pigmentra-app", "pigmentra-cli", "pigmentra-mcp"],
            "packages": packages,
            "resolve": { "nodes": nodes },
        })
    }

    /// 今のリポジトリと同じ形（受け口の部品は pigmentra-mcp の下だけ）。
    fn good_direct() -> Vec<(&'static str, &'static str, &'static [&'static str])> {
        vec![
            ("pigmentra-mcp", "hyper", &["server", "client", "http1"]),
            ("pigmentra-mcp", "hyper-util", &["tokio"]),
            ("pigmentra-mcp", "tokio", &["rt", "net", "time"]),
            ("pigmentra-app", "tokio", &["sync"]),
            ("pigmentra-cli", "tokio", &["rt", "io-std", "sync"]),
            (
                "pigmentra-app",
                "windows",
                &["Win32_Networking_WinHttp", "Win32_UI_Shell"],
            ),
        ]
    }

    fn good_edges() -> Vec<(&'static str, &'static str, Option<&'static str>)> {
        vec![
            ("pigmentra-app", "pigmentra-mcp", None),
            ("pigmentra-cli", "pigmentra-mcp", None),
            ("pigmentra-app", "tokio", None),
            ("pigmentra-mcp", "hyper", None),
            ("pigmentra-mcp", "hyper-util", None),
            ("hyper-util", "hyper", None),
            ("pigmentra-mcp", "tokio", None),
            ("tokio", "mio", None),
            ("tokio", "socket2", None),
            ("hyper", "tokio", None),
            ("pigmentra-app", "open", Some("dev")),
        ]
    }

    fn check(
        direct: &[(&str, &str, &[&str])],
        edges: &[(&str, &str, Option<&str>)],
    ) -> Vec<String> {
        check_metadata(&meta(direct, edges))
    }

    #[test]
    fn the_present_dependency_shape_passes() {
        assert_eq!(check(&good_direct(), &good_edges()), Vec::<String>::new());
    }

    #[test]
    fn only_the_mcp_crate_may_hold_the_listening_parts() {
        for dep in ["hyper", "hyper-util", "socket2", "mio"] {
            for member in ["pigmentra-app", "pigmentra-cli"] {
                let mut direct = good_direct();
                direct.push((member, dep, &[]));
                let found = check(&direct, &good_edges());
                assert_eq!(found.len(), 1, "{member} → {dep}: {found:?}");
                assert!(
                    found[0].contains(member) && found[0].contains(dep),
                    "{}",
                    found[0]
                );
            }
        }
    }

    #[test]
    fn tokio_net_process_and_full_are_for_the_mcp_crate_only() {
        for feature in ["net", "process", "full"] {
            let features = ["rt", feature];
            let mut direct = good_direct();
            direct.push(("pigmentra-cli", "tokio", &features));
            let found = check(&direct, &good_edges());
            assert_eq!(found.len(), 1, "{feature}: {found:?}");
            assert!(found[0].contains(feature), "{}", found[0]);
        }
        let mut direct = good_direct();
        direct.push((
            "pigmentra-app",
            "tokio",
            &["sync", "time", "rt", "macros", "io-util"],
        ));
        assert!(
            check(&direct, &good_edges()).is_empty(),
            "net 以外の機能は通る"
        );
    }

    #[test]
    fn windows_networking_is_winhttp_in_the_app_only() {
        for feature in [
            "Win32_Networking_WinSock",
            "Win32_NetworkManagement_IpHelper",
        ] {
            let features = [feature];
            let mut direct = good_direct();
            direct.push(("pigmentra-app", "windows", &features));
            let found = check(&direct, &good_edges());
            assert_eq!(found.len(), 1, "{feature}: {found:?}");
        }
        let mut direct = good_direct();
        direct.push((
            "pigmentra-cli",
            "windows-sys",
            &["Win32_Networking_WinHttp"],
        ));
        assert_eq!(
            check(&direct, &good_edges()).len(),
            1,
            "WinHTTP も pigmentra-app だけ"
        );
    }

    #[test]
    fn the_shipped_app_may_not_depend_on_an_opener_crate() {
        for opener in ["open", "opener", "webbrowser"] {
            let mut edges = good_edges();
            edges.push(("pigmentra-app", opener, None));
            let found = check(&good_direct(), &edges);
            assert!(
                found.iter().any(|v| v.contains(opener)),
                "{opener}: {found:?}"
            );
            // 試験・ビルドだけの依存（今の egui_kittest 経由の open と同じ）は配る物に入らない
            let mut edges = good_edges();
            edges.push(("pigmentra-app", opener, Some("dev")));
            edges.push(("pigmentra-app", opener, Some("build")));
            assert!(check(&good_direct(), &edges).is_empty(), "{opener}");
        }
        // 間接の依存でも見つける
        let mut edges = good_edges();
        edges.push(("pigmentra-cli", "helper", None));
        edges.push(("helper", "webbrowser", None));
        assert!(!check(&good_direct(), &edges).is_empty());
    }

    #[test]
    fn a_new_user_of_the_low_level_parts_is_reported() {
        for part in ["socket2", "mio", "hyper", "hyper-util"] {
            let mut edges = good_edges();
            edges.push(("pigmentra-app", "newcomer", None));
            edges.push(("newcomer", part, None));
            let found = check(&good_direct(), &edges);
            assert_eq!(found.len(), 1, "{part}: {found:?}");
            assert!(
                found[0].contains("newcomer") && found[0].contains(part),
                "{}",
                found[0]
            );
        }
        // 試験だけの依存なら配る物に入らない
        let mut edges = good_edges();
        edges.push(("pigmentra-app", "newcomer", Some("dev")));
        edges.push(("newcomer", "socket2", None));
        assert!(check(&good_direct(), &edges).is_empty());
    }

    #[test]
    fn an_empty_metadata_does_not_pass_silently() {
        let found = check_metadata(
            &json!({ "workspace_members": [], "packages": [], "resolve": { "nodes": [] } }),
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|v| v.contains("見つかりません")));
    }

    #[test]
    fn the_command_takes_no_arguments() {
        assert!(run(["--list".to_owned()].into_iter()).is_err());
    }

    /// 依存のソースの確かめ用の作り物の `cargo metadata`。`deps` は（名前・pigmentra-app からの辺の種類。null は本番）。
    fn dep_meta(deps: &[(&str, Option<&str>)]) -> serde_json::Value {
        let mut packages = vec![
            json!({ "id": "pigmentra-app", "name": "pigmentra-app", "version": "0.0.0", "manifest_path": "/ws/crates/pigmentra-app/Cargo.toml", "dependencies": [] }),
            json!({ "id": "pigmentra-cli", "name": "pigmentra-cli", "version": "0.0.0", "manifest_path": "/ws/crates/pigmentra-cli/Cargo.toml", "dependencies": [] }),
        ];
        let mut edges = Vec::new();
        for (name, kind) in deps {
            packages.push(json!({ "id": name, "name": name, "version": "1.2.3", "manifest_path": format!("/registry/{name}/Cargo.toml"), "dependencies": [] }));
            edges.push(json!({ "pkg": name, "dep_kinds": [{ "kind": kind }] }));
        }
        let mut nodes = vec![
            json!({ "id": "pigmentra-app", "deps": edges }),
            json!({ "id": "pigmentra-cli", "deps": [] }),
        ];
        nodes.extend(
            deps.iter()
                .map(|(name, _)| json!({ "id": name, "deps": [] })),
        );
        json!({
            "workspace_members": ["pigmentra-app", "pigmentra-cli"],
            "packages": packages,
            "resolve": { "nodes": nodes },
        })
    }

    fn fake_sources(
        sources: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&Path) -> Result<Vec<(String, String)>> + Sync {
        move |dir: &Path| {
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            sources
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, text)| vec![("src/lib.rs".to_owned(), (*text).to_owned())])
                .ok_or_else(|| format!("{name} のソースが無い").into())
        }
    }

    #[test]
    fn a_dependency_that_starts_using_sockets_must_be_listed() {
        let meta = dep_meta(&[("tokio", None), ("newcomer", None), ("quiet", None)]);
        let scan = scan_dependency_sources(
            &meta,
            fake_sources(&[
                ("tokio", "use std::net::TcpStream;"),
                ("newcomer", "fn f() { let s = UdpSocket::bind(a); }"),
                ("quiet", "fn f() {}"),
            ]),
        );
        assert_eq!(scan.crates, 3);
        assert_eq!(scan.violations.len(), 1, "{:?}", scan.violations);
        assert!(
            scan.violations[0].contains("newcomer") && scan.violations[0].contains("SOCKET_CRATES")
        );
        let names: Vec<&str> = scan.table.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(names, vec!["newcomer", "tokio"]);
    }

    #[test]
    fn dependency_sources_ignore_tests_strings_and_process_calls() {
        let meta = dep_meta(&[("noisy", None)]);
        let scan = scan_dependency_sources(
            &meta,
            fake_sources(&[(
                "noisy",
                "/// see https://example.com\nconst U: &str = \"https://example.com\";\n\
                 fn run() { std::process::Command::new(\"git\"); ShellExecuteW(); }\n\
                 #[cfg(test)]\nmod tests { use std::net::TcpStream; }",
            )]),
        );
        assert!(scan.violations.is_empty(), "{:?}", scan.violations);
        assert!(scan.table.is_empty());
    }

    #[test]
    fn only_the_shipped_dependencies_are_read() {
        // 試験だけの依存（dev）は読まない。ビルドスクリプトの依存（build）は読む。windows の宣言の束は機能の側で見る
        let meta = dep_meta(&[
            ("only-for-tests", Some("dev")),
            ("build-helper", Some("build")),
            ("windows-sys", None),
        ]);
        let scan = scan_dependency_sources(
            &meta,
            fake_sources(&[
                ("only-for-tests", "use std::net::TcpStream;"),
                ("build-helper", "use std::net::TcpStream;"),
                ("windows-sys", "use std::net::TcpStream;"),
            ]),
        );
        assert_eq!(scan.crates, 1);
        assert_eq!(scan.violations.len(), 1, "{:?}", scan.violations);
        assert!(scan.violations[0].contains("build-helper"));
    }

    #[test]
    fn an_unreadable_dependency_is_reported_not_skipped() {
        let meta = dep_meta(&[("missing", None)]);
        let scan = scan_dependency_sources(&meta, fake_sources(&[]));
        assert_eq!(scan.crates, 0);
        assert_eq!(scan.violations.len(), 1);
        assert!(
            scan.violations[0].contains("missing") && scan.violations[0].contains("読めません")
        );
    }

    #[test]
    fn the_socket_crate_list_is_well_formed() {
        let mut seen = BTreeSet::new();
        for (name, why) in SOCKET_CRATES {
            assert!(seen.insert(*name), "{name} が二重");
            assert!(why.chars().count() >= 8, "{name} に理由が要る");
        }
    }
}

mod preflight {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use xtask::preflight::*;
    #[allow(unused_imports)]
    use {
        pigmentra_update::{
            is_archive_target, is_beta_version, LINUX_ARM_ARCHIVE, MACOS_ARCHIVE, MACOS_TRIPLES,
            WINDOWS_ARCHIVE,
        },
        semver::Version,
        std::{
            fs,
            io::Write,
            path::Path,
            process::{Command, Stdio},
        },
        xtask::{
            check_docs_listed, check_mcpb_manifest, macos, mcpb_manifest, python, root,
            third_party, third_party_cli, workspace_version, Result, MCPB_LOGO,
        },
        Outcome::{Failed, Passed, Skipped},
    };

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let path = root().join("target/xtask-tests").join(format!(
                "preflight-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }
    fn git(dir: &Path, list: &[&str]) {
        let status = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(list)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{list:?}");
    }
    /// 作業コピーのある一時の git リポジトリ。
    fn repository(scratch: &Scratch, attributes: &str, files: &[&str]) -> Vec<String> {
        git(&scratch.0, &["init", "-q"]);
        fs::write(scratch.0.join(".gitattributes"), attributes).unwrap();
        for file in files {
            let path = scratch.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "表記\n").unwrap();
        }
        files.iter().map(|f| f.to_string()).collect()
    }

    #[test]
    fn options_are_parsed_and_unknown_ones_refused() {
        let options = parse_options(args(&[
            "--target",
            "x86_64-pc-windows-msvc",
            "--kind",
            "stable",
            "--only",
            "version,nsis",
            "--installer",
            "--offline",
        ]))
        .unwrap();
        assert_eq!(options.targets, ["x86_64-pc-windows-msvc"]);
        assert_eq!(options.kind, Some(Kind::Stable));
        assert_eq!(options.only, ["version", "nsis"]);
        assert!(options.installer && options.offline);
        // macOS の universal の配布物と、それを作る 2 つの Rust のターゲット（許諾の照合のために）も指せる
        let mac = parse_options(args(&[
            "--target",
            "universal-apple-darwin",
            "--target",
            "aarch64-apple-darwin",
            "--target",
            "x86_64-apple-darwin",
        ]))
        .unwrap();
        assert_eq!(
            mac.targets,
            [
                "universal-apple-darwin",
                "aarch64-apple-darwin",
                "x86_64-apple-darwin"
            ]
        );
        for bad in [
            vec!["--kind", "beta"],
            vec!["--only", "nothing"],
            vec!["--target", "aarch64-pc-windows-msvc"],
            vec!["--target"],
            vec!["--unknown"],
        ] {
            assert!(parse_options(args(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn default_checks_leave_out_the_wine_installer_test_unless_asked() {
        let default = selected(&Options::default());
        assert_eq!(
            default,
            [
                "licenses",
                "attributes",
                "nsis",
                "mcpb",
                "macos",
                "version",
                "targets",
                "workflows"
            ]
        );
        let asked = selected(&Options {
            installer: true,
            ..Options::default()
        });
        assert_eq!(asked.last(), Some(&"installer"));
        let only = selected(&Options {
            only: vec!["version".into()],
            ..Options::default()
        });
        assert_eq!(only, ["version"]);
        let only_with_installer = selected(&Options {
            only: vec!["version".into()],
            installer: true,
            ..Options::default()
        });
        assert_eq!(only_with_installer, ["version", "installer"]);
    }

    #[test]
    fn nsis_target_must_be_a_stub_the_official_windows_nsis_has() {
        // 0.3.0 の配布で落ちた形（公式の Windows 版に amd64 の stub は無い）。
        assert!(matches!(
            nsis_outcome("Target amd64-unicode\nName \"x\"\n"),
            Failed(ref p) if p[0].contains("amd64-unicode")
        ));
        assert_eq!(
            nsis_outcome("\u{feff}; 説明\nTarget x86-unicode\n"),
            Passed("Target x86-unicode".into())
        );
        assert!(matches!(nsis_outcome("  target  x86-ansi\n"), Passed(_)));
        // 指定が無い・コメントの中だけ・片方が不正なときは断る。
        assert!(matches!(nsis_outcome("Name \"x\"\n"), Failed(_)));
        assert!(matches!(nsis_outcome("; Target x86-unicode\n"), Failed(_)));
        assert!(matches!(
            nsis_outcome("Target x86-unicode\nTarget amd64-ansi\n"),
            Failed(_)
        ));
        // 実際の台本は通る。
        assert!(
            matches!(check_nsis(&root()), Passed(_)),
            "{:?}",
            check_nsis(&root())
        );
    }

    #[test]
    fn attribute_output_is_parsed_into_problems() {
        let output = b"a.md\0text\0set\0a.md\0eol\0lf\0\
                       b.md\0text\0unset\0b.md\0eol\0unspecified\0\
                       c.md\0text\0unspecified\0c.md\0eol\0unspecified\0\
                       d.md\0text\0set\0d.md\0eol\0unspecified\0\
                       e.md\0text\0auto\0e.md\0eol\0lf\0";
        assert_eq!(
            attribute_problems(output),
            [
                "c.md: text=unspecified eol=unspecified",
                "d.md: text=set eol=unspecified"
            ]
        );
        assert!(attribute_problems(b"").is_empty());
    }

    #[test]
    fn reviewed_texts_without_lf_or_no_text_are_named_by_the_real_git() {
        let s = Scratch::new();
        let files = repository(
            &s,
            "pinned/lf.md text eol=lf\npinned/binary.md -text\npinned/bin.png binary\nloose/only-text.md text\n",
            &[
                "pinned/lf.md",
                "pinned/binary.md",
                "pinned/bin.png",
                "loose/none.md",
                "loose/only-text.md",
            ],
        );
        match check_attributes_in(&s.0, &files) {
            Failed(problems) => {
                let text = problems.join("\n");
                assert!(text.contains("loose/none.md: text=unspecified eol=unspecified"));
                assert!(text.contains("loose/only-text.md: text=set eol=unspecified"));
                assert!(!text.contains("pinned/"), "{text}");
            }
            other => panic!("{other:?}"),
        }
        // 全部が固定されていれば通る。
        fs::write(
            s.0.join(".gitattributes"),
            "pinned/** text eol=lf\nloose/none.md -text\nloose/only-text.md eol=lf\n",
        )
        .unwrap();
        assert!(matches!(check_attributes_in(&s.0, &files), Passed(_)));
        // 改行コードの変換を受ける指定（text=auto）だけで eol が無い物は断る。
        fs::write(s.0.join(".gitattributes"), "* text=auto\n").unwrap();
        assert!(matches!(check_attributes_in(&s.0, &files), Failed(_)));
    }

    #[test]
    fn many_failures_are_listed_up_to_a_limit() {
        let many: Vec<String> = (0..LISTED + 5).map(|n| format!("f{n}")).collect();
        let shown = limited(many);
        assert_eq!(shown.len(), LISTED + 1);
        assert_eq!(shown.last().unwrap(), "ほか 5 件");
    }

    /// 0.3.0 の配布で落ちた失敗の再発防止: この repo の、SHA-256 で照合する表記ファイルが LF 固定か変換なしであること。
    #[test]
    fn this_repositorys_reviewed_notices_are_pinned_against_crlf() {
        let root = root();
        if !root.join(".git").exists() {
            eprintln!("git の作業コピーではないので、属性の確かめを飛ばす");
            return;
        }
        let files = reviewed_files(&root).unwrap();
        assert!(
            files.iter().any(|f| f.ends_with("THIRD-PARTY-NOTICES.md")),
            "{files:?}"
        );
        // 上流の記載から組み立てた許諾の文（クレートの原文としてリポジトリに置いた物）も、LF 固定を見張る対象
        assert!(
            files
                .iter()
                .any(|f| f.starts_with("tools/license-texts/") && f.ends_with(".txt")),
            "{files:?}"
        );
        assert_eq!(
            check_attributes_in(&root, &files),
            Passed(format!("{} ファイルが LF 固定か変換なし", files.len()))
        );
    }

    #[test]
    fn version_tag_and_kind_are_judged() {
        let release = Version::parse("1.2.3").unwrap();
        let pre = Version::parse("1.2.3-rc.1").unwrap();
        assert!(matches!(
            version_outcome(&release, Some(Kind::Stable), Ok(false)),
            Passed(_)
        ));
        assert!(matches!(
            version_outcome(&release, None, Ok(false)),
            Passed(_)
        ));
        assert!(matches!(
            version_outcome(&pre, Some(Kind::Prerelease), Ok(false)),
            Passed(_)
        ));
        // 試験版は alpha.N・beta.N・rc.N の版だけ（正式版の形・知らない名前・数の無い識別子・つなげた書き方は断る）。
        for bad in [
            "1.2.3",
            "1.2.3-preview.1",
            "1.2.3-rc",
            "1.2.3-rc1",
            "1.2.3-rc.1.2",
        ] {
            match version_outcome(
                &Version::parse(bad).unwrap(),
                Some(Kind::Prerelease),
                Ok(false),
            ) {
                Failed(p) => assert!(p[0].contains("rc.N") && p[0].contains(bad), "{p:?}"),
                other => panic!("{bad}: {other:?}"),
            }
        }
        for good in ["1.2.3-alpha.1", "1.2.3-beta.2", "1.2.3-rc.10"] {
            assert!(matches!(
                version_outcome(
                    &Version::parse(good).unwrap(),
                    Some(Kind::Prerelease),
                    Ok(false)
                ),
                Passed(_)
            ));
        }
        // 種類を言わない確かめは、版の形を見ない（手元の既定の確かめで、0.4.0 のような正式版の作業中も通る）。
        assert!(matches!(
            version_outcome(&Version::parse("1.2.3-preview.1").unwrap(), None, Ok(false)),
            Passed(_)
        ));
        // タグが既にある。
        match version_outcome(&release, Some(Kind::Stable), Ok(true)) {
            Failed(p) => assert!(p[0].contains("1.2.3")),
            other => panic!("{other:?}"),
        }
        // stable にプレリリースの版。
        assert!(matches!(
            version_outcome(&pre, Some(Kind::Stable), Ok(false)),
            Failed(_)
        ));
        // 両方とも並べる。
        match version_outcome(&pre, Some(Kind::Stable), Ok(true)) {
            Failed(p) => assert_eq!(p.len(), 2),
            other => panic!("{other:?}"),
        }
        // 問い合わせられないときは飛ばしたと言う（成功にも失敗にもしない）が、版そのものの失敗は並べる。
        assert!(matches!(
            version_outcome(&release, Some(Kind::Stable), Err("ネットが無い".into())),
            Skipped(ref why) if why.contains("確かめていません")
        ));
        assert!(matches!(
            version_outcome(&pre, Some(Kind::Stable), Err("ネットが無い".into())),
            Failed(_)
        ));
    }

    #[test]
    fn existing_tag_is_found_in_a_real_remote_and_unreachable_remotes_are_errors() {
        let s = Scratch::new();
        git(&s.0, &["init", "-q"]);
        git(&s.0, &["commit", "-q", "--allow-empty", "-m", "初回"]);
        git(&s.0, &["tag", "1.2.3"]);
        git(&s.0, &["tag", "-a", "-m", "注釈つき", "2.0.0"]);
        let remote = s.0.to_str().unwrap();
        let v = |text: &str| Version::parse(text).unwrap();
        assert_eq!(tag_exists(&s.0, remote, &v("1.2.3")), Ok(true));
        assert_eq!(tag_exists(&s.0, remote, &v("2.0.0")), Ok(true));
        assert_eq!(tag_exists(&s.0, remote, &v("1.2.4")), Ok(false));
        // 1.2 は 1.2.3 の前方一致ではない（refs/tags/1.2 の完全一致だけ）。
        assert_eq!(tag_exists(&s.0, remote, &v("1.2.0")), Ok(false));
        let missing = s.0.join("nothing-here");
        assert!(tag_exists(&s.0, missing.to_str().unwrap(), &v("1.2.3")).is_err());
    }

    #[test]
    fn dist_targets_are_validated_against_what_xtask_can_ship() {
        let good = parse_dist_targets(
            r#"{"targets":[
                {"target":"x86_64-pc-windows-msvc","os":"windows-latest","installer":true,"input":null},
                {"target":"x86_64-unknown-linux-gnu","os":"ubuntu-22.04","installer":false,"input":"linux","default":true},
                {"target":"universal-apple-darwin","os":"macos-14","installer":false,"input":"macos","default":true,
                 "experimental":true,"timeout_minutes":90,
                 "rust_targets":"aarch64-apple-darwin x86_64-apple-darwin"},
                {"target":"aarch64-unknown-linux-gnu","os":"ubuntu-22.04-arm","installer":false,"input":"linux_arm","default":true,
                 "experimental":true}]}"#,
        )
        .unwrap();
        assert!(
            matches!(targets_outcome(&good), Passed(ref s) if s.contains("入力 linux・既定は入")
            && s.contains("universal-apple-darwin（入力 macos・既定は入）（試作）")
            && s.contains("aarch64-unknown-linux-gnu（入力 linux_arm・既定は入）（試作）"))
        );
        assert!(good[2].experimental && !good[0].experimental && !good[1].experimental);
        assert!(good[3].experimental && good[3].default_on && good[3].rust_targets.is_empty());
        assert_eq!(good[2].timeout_minutes, Some(90));
        assert_eq!(good[0].timeout_minutes, None);
        assert_eq!(good[2].rust_targets, MACOS_TRIPLES);
        assert!(
            good[1].default_on
                && good[2].default_on
                && !good[0].default_on
                && good[0].rust_targets.is_empty()
        );
        // 配れない対象・Linux にインストーラー・Windows にインストーラー無し・常に組む対象が無い。
        let mut unknown = good.clone();
        unknown[1].target = "aarch64-apple-darwin".into();
        assert!(matches!(targets_outcome(&unknown), Failed(_)));
        let mut linux_installer = good.clone();
        linux_installer[1].installer = true;
        assert!(matches!(targets_outcome(&linux_installer), Failed(_)));
        let mut no_installer = good.clone();
        no_installer[0].installer = false;
        assert!(matches!(targets_outcome(&no_installer), Failed(_)));
        let mut all_optional = good.clone();
        all_optional[0].input = Some("windows".into());
        assert!(matches!(targets_outcome(&all_optional), Failed(_)));
        // macOS の配布物: macOS 以外の runner・Rust のターゲットの食い違い・足りない
        let mut wrong_runner = good.clone();
        wrong_runner[2].os = "ubuntu-22.04".into();
        match targets_outcome(&wrong_runner) {
            Failed(p) => assert!(p.iter().any(|l| l.contains("macOS の runner")), "{p:?}"),
            other => panic!("{other:?}"),
        }
        for rust in [
            vec![],
            vec!["aarch64-apple-darwin".to_owned()],
            vec![
                "x86_64-apple-darwin".to_owned(),
                "aarch64-apple-darwin".to_owned(),
            ],
        ] {
            let mut wrong = good.clone();
            wrong[2].rust_targets = rust;
            match targets_outcome(&wrong) {
                Failed(p) => assert!(p.iter().any(|l| l.contains("rust_targets")), "{p:?}"),
                other => panic!("{other:?}"),
            }
        }
        // Rust のターゲットは macOS の配布物だけが持つ（Windows に付けると、ワークフローが入れる物と食い違う）
        let mut stray = good.clone();
        stray[0].rust_targets = vec!["x86_64-pc-windows-msvc".into()];
        assert!(matches!(targets_outcome(&stray), Failed(_)));
        // Windows は試作にできない・macOS は試作でなければならない
        let mut windows_experimental = good.clone();
        windows_experimental[0].experimental = true;
        match targets_outcome(&windows_experimental) {
            Failed(p) => assert!(
                p.iter().any(|l| l.contains("Windows は試作にできません")),
                "{p:?}"
            ),
            other => panic!("{other:?}"),
        }
        let mut macos_required = good.clone();
        macos_required[2].experimental = false;
        match targets_outcome(&macos_required) {
            Failed(p) => assert!(
                p.iter().any(|l| l.contains("macOS の配布物は試作です")),
                "{p:?}"
            ),
            other => panic!("{other:?}"),
        }
        // Linux の ARM は試作でなければならない（x86_64 の Linux は試作にしない）
        let mut arm_required = good.clone();
        arm_required[3].experimental = false;
        match targets_outcome(&arm_required) {
            Failed(p) => assert!(
                p.iter()
                    .any(|l| l.contains("Linux の ARM の配布物は試作です")),
                "{p:?}"
            ),
            other => panic!("{other:?}"),
        }
        // default は入力のある対象だけ（入力が無い対象は常にビルドする）
        let mut default_without_input = good.clone();
        default_without_input[0].default_on = true;
        assert!(
            matches!(targets_outcome(&default_without_input), Failed(ref p) if p[0].contains("default"))
        );
        assert!(parse_dist_targets("{}").is_err());
        assert!(
            parse_dist_targets(r#"{"targets":[{"target":"x","installer":1,"input":null}]}"#)
                .is_err()
        );
        for bad in [
            r#""default":"yes""#,
            r#""rust_targets":["a"]"#,
            r#""experimental":"yes""#,
            r#""timeout_minutes":0"#,
            r#""timeout_minutes":"90""#,
        ] {
            let text = format!(
                r#"{{"targets":[{{"target":"x","os":"o","installer":false,"input":"i",{bad}}}]}}"#
            );
            assert!(parse_dist_targets(&text).is_err(), "{bad}");
        }
        // 実際の一覧は通る。
        assert!(
            matches!(check_targets(&root()), Passed(_)),
            "{:?}",
            check_targets(&root())
        );
    }

    #[test]
    fn the_macos_check_wants_the_plist_the_logo_the_listed_docs_and_on_a_mac_the_tools() {
        let root = root();
        let version = Version::parse("0.6.0").unwrap();
        let all = |_: &str| true;
        let none = |_: &str| false;
        // macOS 以外ではツール・Rust のターゲットを見ない（そこではビルドしない）
        assert!(macos_problems(&root, &version, false, none, none).is_empty());
        assert!(macos_problems(&root, &version, true, all, all).is_empty());
        // macOS の上でツールが無い・片方のターゲットが無いと、名前つきで並べる
        let problems = macos_problems(
            &root,
            &version,
            true,
            |tool| tool != "iconutil",
            |t| t != "x86_64-apple-darwin",
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("iconutil") && problems[1].contains("x86_64-apple-darwin"));
        assert!(problems[1].contains("rustup target add aarch64-apple-darwin x86_64-apple-darwin"));
        // ロゴが無い・文書が一覧に載っていない repo は断る
        let s = Scratch::new();
        fs::create_dir_all(s.0.join("docs")).unwrap();
        fs::write(s.0.join("docs/NEW.md"), "x").unwrap();
        let problems = macos_problems(&s.0, &version, false, all, all);
        assert!(problems.iter().any(|p| p.contains("ロゴ")), "{problems:?}");
        assert!(
            problems.iter().any(|p| p.contains("docs/NEW.md")),
            "{problems:?}"
        );
        // この repo の実際の確かめは、macOS 以外では（ツールを見ないので）通る
        if !cfg!(target_os = "macos") {
            assert!(
                matches!(check_macos(&root), Passed(_)),
                "{:?}",
                check_macos(&root)
            );
        }
    }

    #[test]
    fn workflows_check_runs_the_real_script_or_says_it_was_skipped() {
        // PyYAML が無い環境では飛ばした（失敗にしない）。ある環境では、この repo のワークフローが通る。
        match check_workflows(&root()) {
            Passed(_) | Skipped(_) => {}
            Failed(problems) => panic!("{problems:?}"),
        }
        // 壊れた YAML を置いた repo は、PyYAML があれば失敗する。
        let s = Scratch::new();
        fs::create_dir_all(s.0.join(".github/workflows")).unwrap();
        fs::create_dir_all(s.0.join("tools")).unwrap();
        fs::copy(
            root().join("tools/dist-targets.json"),
            s.0.join("tools/dist-targets.json"),
        )
        .unwrap();
        fs::write(s.0.join(".github/workflows/ci.yml"), "on: [\njobs: x: y\n").unwrap();
        let output = python(&root())
            .args(["tools/check-workflows.py", "--root"])
            .arg(&s.0)
            .output()
            .unwrap();
        match output.status.code() {
            Some(1) => assert!(String::from_utf8_lossy(&output.stderr).contains("ci.yml")),
            Some(3) => eprintln!("PyYAML が無いので、壊れた YAML の確かめを飛ばす"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn license_check_reports_a_failing_script_by_its_lines() {
        // 存在しない対象は third-party.py が断る（引数の選択肢にない）。理由の行が並ぶ。
        match check_licenses(&root(), "i686-pc-windows-msvc", true) {
            Failed(problems) => assert!(!problems.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn report_prints_each_failure_on_its_own_line() {
        let mut out = Vec::new();
        let r = report(&mut out, "x", Failed(vec!["一".into(), "二".into()])).unwrap();
        report(&mut out, "y", Skipped("理由".into())).unwrap();
        report(&mut out, "z", Passed("詳細".into())).unwrap();
        assert!(matches!(r.outcome, Failed(_)));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "[失敗] x\n  - 一\n  - 二\n[飛ばした] y: 理由\n[成功] z: 詳細\n"
        );
    }
}
