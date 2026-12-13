#[doc(hidden)]
pub mod macos;
#[doc(hidden)]
pub mod netguard;
#[doc(hidden)]
pub mod preflight;

use ed25519_dalek::{Signer, SigningKey};
use pigmentra_update::{
    asset_name, asset_url, check_public_key, is_archive_target, is_beta_version, sha256, Asset,
    Envelope, Manifest, Transport, UpdateClient, MACOS_ARCHIVE, MAX_ASSET, MAX_METADATA,
    RELEASE_BASE, TARGETS, UPDATER_FILE, UPDATER_SCHEMA, WINDOWS_ARCHIVE, WINDOWS_INSTALLER,
};
use semver::Version;
use std::{
    env,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
#[doc(hidden)]
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
const PRIVATE_KEY_ENV: &str = "PIGMENTRA_UPDATE_PRIVATE_KEY";
const PUBLIC_KEY_ENV: &str = "PIGMENTRA_UPDATE_PUBLIC_KEY";
/// exe とインストーラーのアイコン（ロゴ。build.rs も同じファイルを読む）。
#[doc(hidden)]
pub const LOGO_ICON: &str = "crates/pigmentra-app/assets/logo/pigmentra.ico";
const USAGE: &str = "命令: preflight [--target T]... [--kind stable|prerelease] [--only 確かめ,...] [--installer] [--offline] / netguard / build --target T --release [--require-update-key] / bundle --target T（build・bundle の T は x86_64-pc-windows-msvc・x86_64-unknown-linux-gnu・aarch64-unknown-linux-gnu（試作）・universal-apple-darwin。universal-apple-darwin は macOS の上で） / installer --target T / mcpb --target T / symbols --target T / updater-json --version V --assets DIR [--sign] [--key-file PATH] / verify --version V --assets DIR --public-key HEX / beta-channel --version V --assets DIR --public-key HEX --output DIR [--existing PATH] / keygen --output PATH / pubkey --key-file PATH";
/// リポジトリの根（`crates/xtask` の 2 つ上）。`canonicalize` は使わない: Windows では `\\?\C:\…` の形になり、
/// makensis や Python に渡す道が、その形に対応しているとは限らないため。
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask は crates/ の下にある")
        .to_path_buf()
}
#[doc(hidden)]
pub fn run(command: &mut Command) -> Result<()> {
    if !command.status()?.success() {
        return Err("子コマンドが失敗しました".into());
    }
    Ok(())
}
fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}
/// 許諾の照合ツールを呼ぶ。Windows の runner では標準出力がパイプで、Python の既定の
/// 符号化が ANSI になり日本語の出力で落ちるため、UTF-8 を明示する。
#[doc(hidden)]
pub fn python(root: &Path) -> Command {
    let mut command = Command::new(env::var_os("PYTHON").unwrap_or_else(|| "python3".into()));
    command
        .current_dir(root)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    command
}
fn value(args: &mut impl Iterator<Item = String>) -> Result<String> {
    args.next().ok_or_else(|| "引数の値がありません".into())
}
/// `cargo xtask` の入口（`src/main.rs` が呼ぶ）。
pub fn main() {
    if let Err(error) = execute(env::args().skip(1)) {
        eprintln!("配布処理を完了できません: {error}");
        std::process::exit(1);
    }
}
#[doc(hidden)]
pub fn execute(mut args: impl Iterator<Item = String>) -> Result<()> {
    let command = value(&mut args)?;
    if command == "preflight" {
        return preflight::run(args);
    }
    if command == "netguard" {
        return netguard::run(args);
    }
    let mut target = None;
    let mut version = None;
    let mut assets = None;
    let mut key_file = None;
    let mut public_key = None;
    let mut output = None;
    let mut existing = None;
    let mut release = false;
    let mut sign = false;
    let mut require_update_key = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--target"
                if matches!(
                    command.as_str(),
                    "build" | "bundle" | "installer" | "mcpb" | "symbols"
                ) =>
            {
                target = Some(value(&mut args)?)
            }
            "--version"
                if matches!(command.as_str(), "updater-json" | "verify" | "beta-channel") =>
            {
                version = Some(Version::parse(&value(&mut args)?)?)
            }
            "--assets"
                if matches!(command.as_str(), "updater-json" | "verify" | "beta-channel") =>
            {
                assets = Some(PathBuf::from(value(&mut args)?))
            }
            "--key-file" if matches!(command.as_str(), "updater-json" | "pubkey") => {
                key_file = Some(PathBuf::from(value(&mut args)?))
            }
            "--public-key" if matches!(command.as_str(), "verify" | "beta-channel") => {
                public_key = Some(value(&mut args)?)
            }
            "--output" if matches!(command.as_str(), "keygen" | "beta-channel") => {
                output = Some(PathBuf::from(value(&mut args)?))
            }
            "--existing" if command == "beta-channel" => {
                existing = Some(PathBuf::from(value(&mut args)?))
            }
            "--release" if command == "build" => release = true,
            "--require-update-key" if command == "build" => require_update_key = true,
            "--sign" if command == "updater-json" => sign = true,
            _ => return Err(format!("未対応の引数: {arg}").into()),
        }
    }
    match command.as_str() {
        "build" | "bundle" | "installer" | "mcpb" | "symbols" => {
            let target = target.ok_or("--target が必要です")?;
            if !is_archive_target(&target) {
                return Err("未対応の配布ターゲットです".into());
            }
            match command.as_str() {
                "build" => {
                    if !release {
                        return Err("配布用ビルドには --release が必要です".into());
                    }
                    build(&target, require_update_key)
                }
                "bundle" => bundle(&target),
                "mcpb" => mcpb(&target),
                "symbols" => symbols(&target),
                _ => installer(&target),
            }
        }
        "updater-json" => {
            if key_file.is_some() && !sign {
                return Err("--key-file は --sign と併用してください".into());
            }
            updater(
                version.ok_or("--version が必要です")?,
                &assets.ok_or("--assets が必要です")?,
                sign,
                || signing_key(key_file.as_deref()),
            )
        }
        "verify" => verify(
            &version.ok_or("--version が必要です")?,
            &assets.ok_or("--assets が必要です")?,
            public_key_bytes(&public_key.ok_or("--public-key が必要です")?)?,
        ),
        "beta-channel" => beta_channel(
            &version.ok_or("--version が必要です")?,
            &assets.ok_or("--assets が必要です")?,
            public_key_bytes(&public_key.ok_or("--public-key が必要です")?)?,
            existing.as_deref(),
            &output.ok_or("--output が必要です")?,
        ),
        "keygen" => {
            println!("公開鍵: {}", keygen(&output.ok_or("--output が必要です")?)?);
            Ok(())
        }
        "pubkey" => {
            let key_file = key_file.ok_or("--key-file が必要です")?;
            let key = signing_key_from(Some(key_file.as_path()), None)?;
            println!("公開鍵: {}", hex::encode(key.verifying_key().to_bytes()));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
#[doc(hidden)]
pub fn workspace_version() -> Result<Version> {
    let output = cargo()
        .current_dir(root())
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()?;
    if !output.status.success() {
        return Err("バージョンを取得できません".into());
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let package = metadata["packages"]
        .as_array()
        .ok_or("packages がありません")?
        .iter()
        .find(|p| p["name"] == "pigmentra-app")
        .ok_or("アプリがありません")?;
    Ok(Version::parse(
        package["version"]
            .as_str()
            .ok_or("バージョンがありません")?,
    )?)
}
#[doc(hidden)]
pub fn remove_if_present(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        fs::remove_file(path)?;
    }
    Ok(())
}
/// アプリに組み込む更新用の公開鍵。GitHub の変数は未設定だと空文字で渡るので、空は未設定として扱う。
/// 入っているのに鍵として使えないものは、黙って更新なしのビルドにせず断る。
/// `require` のとき（Draft を作る配布）は、未設定も断る（更新できないアプリを配らない）。
#[doc(hidden)]
pub fn update_public_key(environment: Option<String>, require: bool) -> Result<Option<String>> {
    let Some(text) = environment
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    else {
        if require {
            return Err(format!(
                "{PUBLIC_KEY_ENV} が空です。リポジトリ変数に公開鍵を設定してください"
            )
            .into());
        }
        return Ok(None);
    };
    check_public_key(public_key_bytes(&text)?)?;
    Ok(Some(text))
}
/// 1 つの Rust のターゲットのリリースビルド（アプリとコマンドラインを同じ命令で）。更新用の公開鍵は `key` があるときだけ環境に置く。
fn release_build(target: &str, key: &Option<String>) -> Command {
    let mut command = cargo();
    command.current_dir(root()).args([
        "build",
        "--locked",
        "-p",
        "pigmentra-app",
        // コマンドライン（pigmentra-cli）と MCP サーバーも同じ配布物に入るので、同じ版・同じ組みで作る
        "-p",
        "pigmentra-cli",
        "--target",
        target,
        "--release",
    ]);
    match key {
        Some(key) => command.env(PUBLIC_KEY_ENV, key),
        // 空の値を渡さない（アプリは「組み込み済み」と見て、使えない鍵を持つ）。
        None => command.env_remove(PUBLIC_KEY_ENV),
    };
    command
}
fn build(target: &str, require_update_key: bool) -> Result<()> {
    let key = update_public_key(env::var(PUBLIC_KEY_ENV).ok(), require_update_key)?;
    if target == MACOS_ARCHIVE {
        // macOS は 2 つのターゲット（Apple Silicon と Intel）でビルドして 1 つにまとめる
        return macos::build(|triple| release_build(triple, &key));
    }
    run(&mut release_build(target, &key))
}
/// 配布物に入れる使う人向けの文書（リポジトリの根からの相対。配布物の中でも同じ場所に入るので、README からの相対のリンクがそのまま効く）。
/// インストーラーの `installer/pigmentra.nsi` の `DocFiles` も同じ一覧で、試験が突き合わせる。
#[doc(hidden)]
pub const BUNDLED_DOCS: &[&str] = &[
    "docs/GUIDE.md",
    "docs/GUIDE_START.md",
    "docs/GUIDE_PAINT.md",
    "docs/GUIDE_SELECT.md",
    "docs/GUIDE_LAYERS.md",
    "docs/GUIDE_SETTINGS.md",
    "docs/GUIDE_KEYS.md",
    "docs/CLI.md",
    "docs/MCP.md",
    "docs/UNITY.md",
    "docs/INSTALL.md",
    "docs/BUILDING.md",
    "docs/PSD.md",
    "docs/BRUSH.md",
    "docs/BRUSH_IMPORT.md",
    "docs/SUBTOOLS.md",
    "docs/GRADIENT_MAP.md",
    "docs/PREVIEW.md",
    "docs/RECOVERY.md",
    "docs/SAVE_FOR_DISTRIBUTION.md",
    "docs/PGT_FORMAT.md",
    "docs/PGT_DECISIONS.md",
    "docs/en/GUIDE.md",
    "docs/en/GUIDE_START.md",
    "docs/en/GUIDE_PAINT.md",
    "docs/en/GUIDE_SELECT.md",
    "docs/en/GUIDE_LAYERS.md",
    "docs/en/GUIDE_SETTINGS.md",
    "docs/en/GUIDE_KEYS.md",
    "docs/en/CLI.md",
    "docs/en/MCP.md",
    "docs/en/UNITY.md",
    "docs/en/INSTALL.md",
    "docs/en/BUILDING.md",
    "docs/LIVELINK.md",
    "docs/en/LIVELINK.md",
    "docs/GUIDE_FILL.md",
    "docs/GUIDE_PATHS.md",
    "docs/GUIDE_3D.md",
    "docs/GUIDE_FILES.md",
    "docs/en/GUIDE_FILL.md",
    "docs/en/GUIDE_PATHS.md",
    "docs/en/GUIDE_3D.md",
    "docs/en/GUIDE_FILES.md",
];
/// docs/ にあって配布物へは入れないファイル（開発・リリースの手順）。docs/ に足したファイルは、入れるか外すかのどちらかに必ず載せる（試験が確かめる）。
#[doc(hidden)]
pub const LEFT_OUT_DOCS: &[&str] = &["docs/DEVELOPMENT.md", "docs/RELEASING.md"];
/// 配布物の根に入れる、実行ファイルのほかのファイル。許諾の全文の束（`DEPENDENCIES.md`・`THIRD_PARTY_LICENSES.txt`）は
/// 対象ごとに `tools/third-party.py` が作るので、元の場所が `payload_source` で違う。
pub const ROOT_FILES: &[&str] = &[
    "LICENSE",
    "README.md",
    "README.ja.md",
    "README.zh-TW.md",
    "THIRD_PARTY.md",
    "DEPENDENCIES.md",
    "THIRD_PARTY_LICENSES.txt",
];
/// Linux の配布物の根に足すファイル: アプリのメニューに登録する台本と、そのアイコン（展開したフォルダから登録するので、同じ所に置く）。
#[doc(hidden)]
pub const LINUX_DESKTOP_SCRIPT: &str = "install-desktop-entry.sh";
const LINUX_DESKTOP_ICON: &str = "pigmentra.png";
pub const LINUX_FILES: &[&str] = &[LINUX_DESKTOP_SCRIPT, LINUX_DESKTOP_ICON];
pub fn exe_name(target: &str) -> &'static str {
    if target.contains("windows") {
        "pigmentra.exe"
    } else {
        "pigmentra"
    }
}
/// コマンドラインと MCP サーバーの実行ファイル（アプリと同じ配布物・同じ版。Windows ではコンソールの実行ファイル）。
#[doc(hidden)]
pub fn cli_exe_name(target: &str) -> &'static str {
    if target.contains("windows") {
        "pigmentra-cli.exe"
    } else {
        "pigmentra-cli"
    }
}
/// 配布物の根に入れる実行ファイル（アプリ・コマンドライン）。
#[doc(hidden)]
pub fn executables(target: &str) -> [&'static str; 2] {
    [exe_name(target), cli_exe_name(target)]
}
/// アーカイブ（zip・tar.gz）とインストーラーの段に入れるファイルの、配布物の中の名前（`/` 区切り）。ここが唯一の一覧。
pub fn payload_names(target: &str) -> Vec<String> {
    executables(target)
        .into_iter()
        .chain(ROOT_FILES.iter().copied())
        .chain(BUNDLED_DOCS.iter().copied())
        .chain(
            LINUX_FILES
                .iter()
                .copied()
                .filter(|_| target.contains("linux")),
        )
        .map(str::to_owned)
        .collect()
}
/// docs/ の下のファイルの、リポジトリの根からの相対の名前（`/` 区切り・並べ替え済み）。.md 以外（画像など）も数える。
#[doc(hidden)]
pub fn docs_files(root: &Path) -> Result<Vec<String>> {
    fn walk(directory: &Path, prefix: &str, out: &mut Vec<String>) -> Result<()> {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "docs/ のファイル名が UTF-8 ではありません")?;
            let path = format!("{prefix}/{name}");
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &path, out)?;
            } else {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(&root.join("docs"), "docs", &mut files)?;
    files.sort();
    Ok(files)
}
/// docs/ のファイルが全部「入れる」か「外す」のどちらかに（どちらか一方にだけ）載っていて、載せたファイルが全部あることを確かめる。
/// docs/ に文書を足して、一覧に載せ忘れたまま配布物を作ることを断る。
#[doc(hidden)]
pub fn check_docs_listed(root: &Path) -> Result<()> {
    let files = docs_files(root)?;
    let listed: Vec<&str> = BUNDLED_DOCS.iter().chain(LEFT_OUT_DOCS).copied().collect();
    let unlisted: Vec<&String> = files
        .iter()
        .filter(|file| !listed.contains(&file.as_str()))
        .collect();
    let missing: Vec<&str> = listed
        .iter()
        .copied()
        .filter(|name| !files.iter().any(|file| file == name))
        .collect();
    let twice: Vec<&str> = BUNDLED_DOCS
        .iter()
        .copied()
        .filter(|name| LEFT_OUT_DOCS.contains(name))
        .collect();
    if unlisted.is_empty() && missing.is_empty() && twice.is_empty() {
        return Ok(());
    }
    let join = |names: Vec<&str>| names.join("、");
    Err(format!(
        "docs/ のファイルと配布物の一覧が合いません（どちらにも載っていない: {}／一覧にあるのに無い: {}／入れるにも外すにも載っている: {}）。\
         crates/xtask/src/lib.rs の BUNDLED_DOCS か LEFT_OUT_DOCS に載せてください",
        join(unlisted.iter().map(|n| n.as_str()).collect()),
        join(missing),
        join(twice),
    )
    .into())
}
/// 配布物の中の名前に対する元のファイル。許諾の束だけは `tools/third-party.py` の出力、実行ファイルはビルドの出力で、
/// それ以外は配布物の中と同じ相対の場所のリポジトリのファイル。
fn payload_source(root: &Path, target: &str, license_dir: &Path, name: &str) -> PathBuf {
    match name {
        "DEPENDENCIES.md" => license_dir.join("THIRD_PARTY.md"),
        "THIRD_PARTY_LICENSES.txt" => license_dir.join("THIRD_PARTY_LICENSES.txt"),
        LINUX_DESKTOP_SCRIPT => root.join("installer/linux").join(LINUX_DESKTOP_SCRIPT),
        LINUX_DESKTOP_ICON => root.join("crates/pigmentra-app/assets/logo/pigmentra-256.png"),
        _ if executables(target).contains(&name) => {
            root.join("target").join(target).join("release").join(name)
        }
        _ => root.join(name),
    }
}
#[doc(hidden)]
pub fn payload_entries(root: &Path, target: &str, license_dir: &Path) -> Vec<(String, PathBuf)> {
    payload_names(target)
        .into_iter()
        .map(|name| {
            let source = payload_source(root, target, license_dir, &name);
            (name, source)
        })
        .collect()
}
/// 元のファイルが無い・通常のファイルでないまま梱包して、名前の無い失敗にしない（入れ忘れ・ビルドの忘れをここで名前つきで断る）。
#[doc(hidden)]
pub fn require_sources(entries: &[(String, PathBuf)]) -> Result<()> {
    for (name, source) in entries {
        if !fs::metadata(source).is_ok_and(|m| m.is_file()) {
            return Err(format!("配布物に入れるファイルがありません: {name}").into());
        }
    }
    Ok(())
}
/// 対象ごとの許諾の照合と全文の束の作成（`bundle`・`installer` と、事前確認 `preflight` が同じ命令を使う）。組まずに回る。
#[doc(hidden)]
pub fn third_party(root: &Path, target: &str) -> Command {
    let mut command = python(root);
    command.args([
        "tools/third-party.py",
        "--package",
        "pigmentra-app",
        "--include-update",
        // 同じ配布物に入るコマンドライン（pigmentra-cli）の依存も、同じ照合・同じ全文束に入れる
        "--include-cli",
        "--target",
        target,
        "--bundle",
    ]);
    command
}
/// アーカイブ・インストーラーに入れるファイル（名前 → 元）。許諾の全文の束もここで作る。
fn payload(root: &Path, target: &str) -> Result<Vec<(String, PathBuf)>> {
    check_docs_listed(root)?;
    run(&mut third_party(root, target))?;
    let license_dir = root
        .join("target/third-party")
        .join(target)
        .join("pigmentra-app");
    let entries = payload_entries(root, target, &license_dir);
    require_sources(&entries)?;
    Ok(entries)
}
fn bundle(target: &str) -> Result<()> {
    if target == MACOS_ARCHIVE {
        return macos::bundle();
    }
    let root = root();
    let version = workspace_version()?;
    let name = asset_name(&version, target)?;
    let out = root.join("target/dist");
    fs::create_dir_all(&out)?;
    // 前回成功した配布物を今回の失敗と取り違えない。
    let destination = out.join(name);
    remove_if_present(&destination)?;
    let entries = payload(&root, target)?;
    write_archive(&destination, &entries, target.contains("windows"))?;
    println!("配布物: {}", destination.display());
    Ok(())
}
/// Windows の配布物の PDB を入れる付属物の名前（Release にだけ載せる）。クラッシュの記録の各フレームの番地から `Image base` を引いた
/// 相対の番地を、同じ版の関数名・行へ引くための物で、配布物（zip・インストーラー）には入れない（利用者に配る必要が無く、大きい）。
/// 更新の対象ではない: 署名つきの更新情報には載せず（アプリは取りに行かない）、`updater-json` はこの名前だけを知って読み飛ばし、
/// `verify` は中身の形だけを見る。
#[doc(hidden)]
pub fn symbols_name(version: &Version) -> String {
    format!("pigmentra-{version}-{WINDOWS_ARCHIVE}-pdb.zip")
}
/// PDB の、付属物の zip の中での名前。実行ファイルが指す名前と同じ（デバッガーが探す名前）。
#[doc(hidden)]
pub const PDB_FILE: &str = "pigmentra.pdb";
/// 配布物のビルド（`build`）が作った PDB を、`target/dist` の付属物にする。
fn symbols(target: &str) -> Result<()> {
    if target != WINDOWS_ARCHIVE {
        return Err("PDB は Windows（x86_64-pc-windows-msvc）だけです".into());
    }
    let root = root();
    let version = workspace_version()?;
    let pdb = root
        .join("target")
        .join(target)
        .join("release")
        .join(PDB_FILE);
    let out = root.join("target/dist");
    fs::create_dir_all(&out)?;
    let destination = out.join(symbols_name(&version));
    symbols_archive(&pdb, &destination)?;
    println!("付属物: {}", destination.display());
    Ok(())
}
/// `pdb` を、PDB 1 つだけの zip にして `destination` へ置く（ファイルが無い・空・大きすぎるときは、何も置かずに断る）。
/// 前回の付属物は、PDB を調べる前に消す（`bundle` と同じ。組み直しに失敗したあとで、前のビルドの PDB が今回の付属物として
/// `updater-json`・`verify` を通らないように）。
#[doc(hidden)]
pub fn symbols_archive(pdb: &Path, destination: &Path) -> Result<()> {
    remove_if_present(destination)?;
    let size = fs::metadata(pdb)
        .map_err(|_| {
            format!(
                "PDB がありません: {}（配布用に `cargo xtask build` で組んだあとに作る。PDB を作る設定は release.yml の「PDB の設定」）",
                pdb.display()
            )
        })?
        .len();
    if size == 0 || size > MAX_ASSET {
        return Err("PDB の大きさが不正です".into());
    }
    write_archive(destination, &[(PDB_FILE.to_owned(), pdb.to_owned())], true)
}
/// Claude Desktop に入れる拡張（.mcpb）の名前。Windows の配布物と同じ版・対象で、Release の付属物にする。PDB の付属物と同じく、
/// 更新の対象ではない（署名つきの更新情報に載せず、アプリは取りに行かない。`updater-json` はこの名前だけを知って読み飛ばし、`verify` は中身の形だけを見る）。
#[doc(hidden)]
pub fn mcpb_name(version: &Version) -> String {
    format!("pigmentra-{version}-{WINDOWS_ARCHIVE}.mcpb")
}
/// .mcpb の中の実行ファイル（`server.entry_point`）。
#[doc(hidden)]
pub const MCPB_SERVER: &str = "server/pigmentra-cli.exe";
/// .mcpb の中のアイコン。アプリのロゴ（PNG）をそのまま入れる。差し替えるときは `MCPB_LOGO` を替える。
const MCPB_ICON: &str = "icon.png";
pub const MCPB_LOGO: &str = "crates/pigmentra-app/assets/logo/pigmentra-1024.png";
/// .mcpb の中のファイルの名前（`/` 区切り）。許諾の全文は、コマンドライン（アプリと同じ組みでの `pigmentra-cli` の部分木）のもの。
#[doc(hidden)]
pub const MCPB_FILES: &[&str] = &[
    "manifest.json",
    MCPB_ICON,
    "LICENSE",
    "DEPENDENCIES.md",
    "THIRD_PARTY_LICENSES.txt",
    MCPB_SERVER,
];
/// 配布物の GitHub の置き場（マニフェストの作者・文書のリンク）。インストーラーの `HOMEPAGE` と同じ。
#[doc(hidden)]
pub const HOMEPAGE: &str = "https://github.com/puetsua/Pigmentra";
/// .mcpb の中継に渡す引数（アプリの番号は、拡張の設定 `port` から。既定はアプリの既定と同じ）。
const MCPB_ARGS: [&str; 3] = ["mcp", "--port", "${user_config.port}"];
/// アプリの既定の番号（`pigmentra_mcp::DEFAULT_PORT` と同じ。xtask はアプリの crate に依らないので、試験が食い違いを見つける）。
const MCPB_DEFAULT_PORT: u16 = 17347;
/// .mcpb の `manifest.json`（mcpb の manifest_version 0.3。`server.type` は binary）。中身は、標準入出力を起動中のアプリの MCP の受け口
/// （`http://127.0.0.1:<番号>/mcp`）へつなぐ中継（`pigmentra-cli mcp`）だけで、ツールの一覧は書かない（`tools_generated`。アプリが返す物が正本になり、
/// アプリの更新だけで新しくなる）。
#[doc(hidden)]
pub fn mcpb_manifest(version: &Version) -> serde_json::Value {
    serde_json::json!({
        "manifest_version": "0.3",
        "name": "pigmentra",
        "display_name": "Pigmentra",
        "version": version.to_string(),
        "description": "Work on the project open in Pigmentra: layers, masks, effects, previews and exports. Connects to the app running on this PC.",
        "long_description": "Lets an AI assistant work on the project open in the Pigmentra app on this PC. Turn on \"Accept external commands\" in the app's settings first. This extension only relays to the app, so the tools come from the app and follow its updates. Reading, previewing and editing layers, masks and effects are available; deleting, saving over a file and replacing exported files need an explicit confirmation. Nothing is sent over the network.",
        "author": {"name": "Puetsua", "url": HOMEPAGE},
        "repository": {"type": "git", "url": HOMEPAGE},
        "homepage": HOMEPAGE,
        "documentation": format!("{HOMEPAGE}/blob/main/docs/en/MCP.md"),
        "icon": MCPB_ICON,
        "server": {
            "type": "binary",
            "entry_point": MCPB_SERVER,
            "mcp_config": {
                "command": format!("${{__dirname}}/{MCPB_SERVER}"),
                "args": MCPB_ARGS,
                "env": {},
            },
        },
        "user_config": {
            "port": {
                "type": "number",
                "title": "Port",
                "description": "The port set in Pigmentra's settings next to \"Accept external commands\"",
                "default": MCPB_DEFAULT_PORT,
                "min": 1024,
                "max": 65535,
                "required": false,
            },
        },
        "tools_generated": true,
        "keywords": ["texture", "painting", "3D", "Unity"],
        "license": "MIT",
        "compatibility": {"platforms": ["win32"]},
    })
}
/// .mcpb の `manifest.json` が、この xtask の組む形（版が今の版・実行ファイルが入る名前・Windows だけ・引数は `mcp` と設定の番号）であること。
#[doc(hidden)]
pub fn check_mcpb_manifest(manifest: &serde_json::Value, version: &Version) -> Result<()> {
    let text = |pointer: &str| manifest.pointer(pointer).and_then(|v| v.as_str());
    let mut problems = Vec::new();
    if text("/manifest_version") != Some("0.3") {
        problems.push("manifest_version が 0.3 ではありません".to_owned());
    }
    if text("/name") != Some("pigmentra") {
        problems.push("name が pigmentra ではありません".to_owned());
    }
    if text("/version") != Some(version.to_string().as_str()) {
        problems.push(format!("version が {version} ではありません"));
    }
    for required in ["/description", "/author/name"] {
        if text(required).is_none_or(str::is_empty) {
            problems.push(format!("{required} がありません"));
        }
    }
    if text("/server/type") != Some("binary") {
        problems.push("server.type が binary ではありません".to_owned());
    }
    if text("/server/entry_point") != Some(MCPB_SERVER) {
        problems.push(format!(
            "server.entry_point が {MCPB_SERVER} ではありません"
        ));
    }
    let command = text("/server/mcp_config/command").unwrap_or_default();
    if command != format!("${{__dirname}}/{MCPB_SERVER}") {
        problems.push(format!(
            "server.mcp_config.command が実行ファイルを指していません: {command}"
        ));
    }
    if manifest.pointer("/server/mcp_config/args") != Some(&serde_json::json!(MCPB_ARGS)) {
        problems.push(format!(
            "server.mcp_config.args が {MCPB_ARGS:?} ではありません"
        ));
    }
    if manifest.pointer("/user_config/port/type") != Some(&serde_json::json!("number")) {
        problems.push("user_config.port（番号）がありません".to_owned());
    }
    if manifest.pointer("/compatibility/platforms") != Some(&serde_json::json!(["win32"])) {
        problems.push(
            "compatibility.platforms が [\"win32\"] ではありません（実行ファイルは Windows 用）"
                .to_owned(),
        );
    }
    if text("/icon") != Some(MCPB_ICON) {
        problems.push(format!("icon が {MCPB_ICON} ではありません"));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("manifest.json が不正です（{}）", problems.join("／")).into())
    }
}
/// .mcpb の中身: 入っているファイルが `MCPB_FILES` と同じで、`manifest.json` が `check_mcpb_manifest` を通ること。
#[doc(hidden)]
pub fn check_mcpb_archive(bytes: &[u8], version: &Version) -> Result<()> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut found = Vec::new();
    for index in 0..zip.len() {
        let file = zip.by_index(index)?;
        if file.is_file() {
            found.push(file.name()?.into_owned());
        }
    }
    found.sort();
    let mut expected: Vec<String> = MCPB_FILES.iter().map(|n| (*n).to_owned()).collect();
    expected.sort();
    if found != expected {
        return Err(format!(
            ".mcpb の中身が一覧と違います（入っている: {}／一覧: {}）",
            found.join("、"),
            expected.join("、")
        )
        .into());
    }
    let mut text = String::new();
    zip.by_name("manifest.json")?
        .take(1 << 20)
        .read_to_string(&mut text)?;
    let manifest: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("manifest.json を読めません: {e}"))?;
    check_mcpb_manifest(&manifest, version)
}
/// コマンドラインの許諾の照合と全文束（`target/third-party/<target>/pigmentra-cli/`）。.mcpb に入れる。事前確認 `preflight` も同じ命令を使う。
/// `build` は `-p pigmentra-app -p pigmentra-cli` の 1 回の組みで、2 つのクレートの機能が合わさる（単独の木に無い依存が入る）ので、
/// 数えるのは、その組みでの pigmentra-cli の部分木（`--built-with pigmentra-app`）。単独の木で数えると、詰めた exe に入る依存を載せ落とす。
#[doc(hidden)]
pub fn third_party_cli(root: &Path, target: &str) -> Command {
    let mut command = python(root);
    command.args([
        "tools/third-party.py",
        "--package",
        "pigmentra-cli",
        "--built-with",
        "pigmentra-app",
        "--target",
        target,
        "--bundle",
    ]);
    command
}
/// Claude Desktop に入れる拡張（.mcpb）。zip に `manifest.json`・アイコン・許諾・実行ファイル 1 つ。
fn mcpb(target: &str) -> Result<()> {
    if target != WINDOWS_ARCHIVE {
        return Err(".mcpb は Windows（x86_64-pc-windows-msvc）だけです".into());
    }
    let root = root();
    let version = workspace_version()?;
    let out = root.join("target/dist");
    fs::create_dir_all(&out)?;
    let destination = out.join(mcpb_name(&version));
    // 前回の成功を今回の失敗と取り違えない。
    remove_if_present(&destination)?;
    run(&mut third_party_cli(&root, target))?;
    let license_dir = root
        .join("target/third-party")
        .join(target)
        .join("pigmentra-cli");
    let manifest = mcpb_manifest(&version);
    check_mcpb_manifest(&manifest, &version)?;
    let stage = root.join("target/mcpb").join(target);
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage)?;
    let manifest_file = stage.join("manifest.json");
    fs::write(&manifest_file, serde_json::to_vec_pretty(&manifest)?)?;
    let sources = |name: &str| -> PathBuf {
        match name {
            "manifest.json" => manifest_file.clone(),
            MCPB_ICON => root.join(MCPB_LOGO),
            "LICENSE" => root.join("LICENSE"),
            "DEPENDENCIES.md" => license_dir.join("THIRD_PARTY.md"),
            "THIRD_PARTY_LICENSES.txt" => license_dir.join("THIRD_PARTY_LICENSES.txt"),
            _ => root
                .join("target")
                .join(target)
                .join("release")
                .join(cli_exe_name(target)),
        }
    };
    let entries: Vec<(String, PathBuf)> = MCPB_FILES
        .iter()
        .map(|name| ((*name).to_owned(), sources(name)))
        .collect();
    require_sources(&entries)?;
    write_archive(&destination, &entries, true)?;
    println!("配布物: {}", destination.display());
    Ok(())
}
/// NSIS が数字 4 つの版（各 0〜65535）しか受けないので、プレリリース識別子は落とす（文字列の版は別に渡す）。
#[doc(hidden)]
pub fn numeric_version(version: &Version) -> Result<String> {
    let part = |n: u64| {
        u16::try_from(n)
            .map_err(|_| "バージョンの数字が 65535 を超えるのでインストーラーに入れられません")
    };
    Ok(format!(
        "{}.{}.{}.0",
        part(version.major)?,
        part(version.minor)?,
        part(version.patch)?
    ))
}
/// makensis に渡す引数（スクリプトの前の -D まで。スクリプトのパスは呼ぶ側が最後に足す）。
#[doc(hidden)]
pub fn nsis_args(
    version: &Version,
    stage: &Path,
    outfile: &Path,
    icon: &Path,
) -> Result<Vec<std::ffi::OsString>> {
    let define = |name: &str, value: &std::ffi::OsStr| {
        let mut argument = std::ffi::OsString::from(format!("-D{name}="));
        argument.push(value);
        argument
    };
    Ok(vec![
        // 日本語の文字列を含むスクリプトを BOM の有無によらず UTF-8 として読む。警告もエラーにする。
        "-INPUTCHARSET".into(),
        "UTF8".into(),
        "-WX".into(),
        "-V2".into(),
        define("VERSION", version.to_string().as_ref()),
        define("VERSION_NUMERIC", numeric_version(version)?.as_ref()),
        define("STAGE", stage.as_os_str()),
        define("OUTFILE", outfile.as_os_str()),
        define("ICON", icon.as_os_str()),
    ])
}
#[doc(hidden)]
pub fn makensis() -> Command {
    Command::new(env::var_os("MAKENSIS").unwrap_or_else(|| "makensis".into()))
}
/// インストーラーに渡す段取り用のフォルダを、前回のものを消して作り直す。名前の `/` はフォルダ（`docs/en/GUIDE.md`）なので、親を作ってから写す。
pub fn stage_payload(entries: &[(String, PathBuf)], stage: &Path) -> Result<()> {
    let _ = fs::remove_dir_all(stage);
    fs::create_dir_all(stage)?;
    for (name, source) in entries {
        let destination = stage.join(name);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, destination)?;
    }
    Ok(())
}
/// Windows のインストーラー（NSIS）。zip と同じファイルを段取り用のフォルダ（target/ の中）に集めて渡す。
/// 一時ファイルに作ってから最後に 1 回の rename で置くので、失敗した作りかけを配布物として見せない。
fn installer(target: &str) -> Result<()> {
    if target != WINDOWS_ARCHIVE {
        return Err("インストーラーは Windows（x86_64-pc-windows-msvc）だけです".into());
    }
    let root = root();
    let version = workspace_version()?;
    let name = asset_name(&version, WINDOWS_INSTALLER)?;
    let out = root.join("target/dist");
    fs::create_dir_all(&out)?;
    let destination = out.join(&name);
    remove_if_present(&destination)?;
    let entries = payload(&root, target)?;
    let stage = root.join("target/installer").join(target);
    stage_payload(&entries, &stage)?;
    let temporary = out.join(format!("{name}.tmp"));
    let _ = fs::remove_file(&temporary);
    let built = nsis_args(&version, &stage, &temporary, &root.join(LOGO_ICON))
        .and_then(|args| {
            run(makensis()
                .current_dir(&root)
                .args(args)
                .arg(root.join("installer/pigmentra.nsi")))
        })
        .and_then(|_| Ok(fs::rename(&temporary, &destination)?));
    if let Err(error) = built {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    println!("配布物: {}", destination.display());
    Ok(())
}
/// 旧い配布物を消し、一時ファイルに書いてから最後に 1 回の rename で置く。
/// 失敗したときは旧い配布物も一時ファイルも残さず、途中の書きかけを配布物として見せない。
#[doc(hidden)]
pub fn write_archive(
    destination: &Path,
    entries: &[(String, PathBuf)],
    windows: bool,
) -> Result<()> {
    remove_if_present(destination)?;
    let temporary = destination.with_extension("tmp");
    if let Err(error) = archive(&temporary, entries, windows) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temporary, destination) {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}
#[doc(hidden)]
pub fn archive(path: &Path, entries: &[(String, PathBuf)], windows: bool) -> Result<()> {
    let file = File::create(path)?;
    if windows {
        let mut zip = zip::ZipWriter::new(file);
        for (name, source) in entries {
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )?;
            std::io::copy(&mut File::open(source)?, &mut zip)?;
        }
        zip.finish()?;
    } else {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            file,
            flate2::Compression::default(),
        ));
        for (name, source) in entries {
            let mut file = File::open(source)?;
            let mut header = tar::Header::new_gnu();
            header.set_size(file.metadata()?.len());
            header.set_mode(
                if name == "pigmentra" || name == "pigmentra-cli" || name == LINUX_DESKTOP_SCRIPT {
                    0o755
                } else {
                    0o644
                },
            );
            header.set_cksum();
            tar.append_data(&mut header, name, &mut file)?;
        }
        tar.into_inner()?.finish()?;
    }
    Ok(())
}
fn signing_key(file: Option<&Path>) -> Result<SigningKey> {
    signing_key_from(file, env::var(PRIVATE_KEY_ENV).ok())
}
/// 鍵ファイルを指定したときはそれだけを読み、環境変数の値は見ない。
#[doc(hidden)]
pub fn signing_key_from(file: Option<&Path>, environment: Option<String>) -> Result<SigningKey> {
    let text = match file {
        Some(path) => fs::read_to_string(path)?,
        None => environment.ok_or("署名用秘密鍵がありません")?,
    };
    let bytes: [u8; 32] = hex::decode(text.trim())
        .map_err(|_| "秘密鍵は hex 形式が必要です")?
        .try_into()
        .map_err(|_| "秘密鍵は 32 バイト必要です")?;
    Ok(SigningKey::from_bytes(&bytes))
}
#[doc(hidden)]
pub fn public_key_bytes(text: &str) -> Result<[u8; 32]> {
    if text.trim().is_empty() {
        return Err(
            "公開鍵が空です。リポジトリ変数 PIGMENTRA_UPDATE_PUBLIC_KEY を設定してください".into(),
        );
    }
    let bytes = hex::decode(text.trim()).map_err(|_| "公開鍵は hex 形式が必要です")?;
    bytes
        .try_into()
        .map_err(|_| "公開鍵は 32 バイト必要です".into())
}
/// `load_key` は署名するときだけ呼ぶ。鍵が読めない失敗でも古い更新情報（`UPDATER_FILE`）は残さない。
#[doc(hidden)]
pub fn updater(
    version: Version,
    directory: &Path,
    sign: bool,
    load_key: impl FnOnce() -> Result<SigningKey>,
) -> Result<()> {
    let output = directory.join(UPDATER_FILE);
    remove_if_present(&output)?;
    let mut assets = Vec::new();
    for target in TARGETS {
        let name = asset_name(&version, target)?;
        let path = directory.join(&name);
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        let size = fs::symlink_metadata(&path)?;
        if !size.is_file() || size.len() == 0 || size.len() > MAX_ASSET {
            return Err("配布物の種類または大きさが不正です".into());
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_ASSET + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size.len() {
            return Err("配布物が読み込み中に変更されました".into());
        }
        assets.push(Asset {
            target: target.into(),
            url: asset_url(&version, &name),
            name,
            sha256: sha256(&bytes),
            size: size.len(),
        });
    }
    // 無関係なファイルを黙って除外しない。入力は配布物専用フォルダにする。
    // 例外は付属物だけ（PDB の `symbols_name` と .mcpb の `mcpb_name`）。
    let symbols = symbols_name(&version);
    let extension = mcpb_name(&version);
    for entry in fs::read_dir(directory)? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| "配布物名が UTF-8 ではありません")?;
        // 例外は付属物の 2 つ（PDB と Claude Desktop の拡張 .mcpb）。どちらも更新の対象ではないので、更新情報には載せない
        if name == symbols || name == extension {
            let meta = fs::symlink_metadata(directory.join(&name))?;
            if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ASSET {
                return Err(format!("付属物 {name} の種類または大きさが不正です").into());
            }
            continue;
        }
        if name != format!("{UPDATER_FILE}.tmp") && !assets.iter().any(|a| a.name == name) {
            return Err(format!(
                "予期しない配布物: {name}（このバージョンの配布物だけを置いたフォルダが必要です）"
            )
            .into());
        }
    }
    if assets.is_empty() {
        return Err("配布物がありません".into());
    }
    // インストールした Windows のアプリは、更新にインストーラーを使う。zip だけの版を出すと、
    // その版の更新の確認が「対象の配布物がありません」で止まるので、必ず並べて出す。
    let has = |target: &str| assets.iter().any(|a| a.target == target);
    if has(WINDOWS_ARCHIVE) && !has(WINDOWS_INSTALLER) {
        return Err("Windows のインストーラーがありません（zip と並べて出します）".into());
    }
    let payload = serde_json::to_string(&Manifest {
        schema: UPDATER_SCHEMA,
        version: version.to_string(),
        assets,
    })?;
    let signature = if sign {
        Some(hex::encode(load_key()?.sign(payload.as_bytes()).to_bytes()))
    } else {
        None
    };
    let temporary = directory.join(format!("{UPDATER_FILE}.tmp"));
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(&Envelope { payload, signature })?,
    )?;
    fs::rename(temporary, output)?;
    Ok(())
}
/// 更新情報の URL の代わり。実際の取得はしない。
const VERIFY_URL: &str = "https://verify.invalid/updater-verify.json";
/// フォルダの中のファイルを、更新クレートの取得口として返す。
struct DirectoryTransport {
    directory: PathBuf,
    version: Version,
}
impl Transport for DirectoryTransport {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> std::result::Result<Vec<u8>, pigmentra_update::Error> {
        let fail = |message: &str| pigmentra_update::Error(message.into());
        let prefix = format!("{RELEASE_BASE}/{}/", self.version);
        let name = if url == VERIFY_URL {
            UPDATER_FILE
        } else {
            url.strip_prefix(&prefix)
                .ok_or_else(|| fail("想定外の URL です"))?
        };
        if name.is_empty() || name.contains(['/', '\\']) {
            return Err(fail("想定外のファイル名です"));
        }
        let path = self.directory.join(name);
        let metadata = fs::symlink_metadata(&path).map_err(|_| fail("ファイルがありません"))?;
        if !metadata.is_file() {
            return Err(fail("通常のファイルではありません"));
        }
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(max_bytes as u64 + 1).read_to_end(&mut bytes))
            .map_err(|_| fail("ファイルを読めません"))?;
        Ok(bytes)
    }
}
/// アーカイブ（zip・tar.gz）の中のファイルの名前（フォルダの項目は数えない）。zip なのは Windows と macOS、Linux は tar.gz。
#[doc(hidden)]
pub fn archive_names(target: &str, bytes: &[u8]) -> Result<Vec<String>> {
    let mut names = Vec::new();
    if target == WINDOWS_ARCHIVE || target == MACOS_ARCHIVE {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        for index in 0..zip.len() {
            let file = zip.by_index(index)?;
            if file.is_file() {
                names.push(file.name()?.into_owned());
            }
        }
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        for entry in tar.entries()? {
            let entry = entry?;
            if entry.header().entry_type().is_file() {
                names.push(entry.path()?.to_string_lossy().into_owned());
            }
        }
    }
    Ok(names)
}
/// アーカイブの中身が `payload_names`（macOS は最上位のフォルダつきの `macos::archive_names`）と同じか照らす。
/// 欠けも、一覧に無いファイルも、同じ名前の重複も断る（名前を並べて知らせる）。
#[doc(hidden)]
pub fn check_archive_contents(target: &str, version: &Version, bytes: &[u8]) -> Result<()> {
    let mut found = archive_names(target, bytes)?;
    found.sort();
    let expected = if target == MACOS_ARCHIVE {
        macos::archive_names(version)
    } else {
        payload_names(target)
    };
    let missing: Vec<_> = expected.iter().filter(|n| !found.contains(n)).collect();
    let mut extra: Vec<_> = found.iter().filter(|n| !expected.contains(n)).collect();
    extra.extend(
        found
            .windows(2)
            .filter(|pair| pair[0] == pair[1])
            .map(|pair| &pair[0]),
    );
    if missing.is_empty() && extra.is_empty() {
        return Ok(());
    }
    let list = |names: Vec<&String>| {
        names
            .iter()
            .map(|n| n.as_str())
            .collect::<Vec<_>>()
            .join("、")
    };
    Err(format!(
        "配布物の中身が一覧と違います（足りない: {}／余計または重複: {}）",
        list(missing),
        list(extra)
    )
    .into())
}
/// PDB の付属物の zip が、通常のファイルで、PDB だけを 1 つ持つこと。
#[doc(hidden)]
pub fn check_symbols_archive(path: &Path) -> Result<()> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(format!("{name}: 通常のファイルではありません").into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_ASSET + 1)
        .read_to_end(&mut bytes)?;
    let names = archive_names(WINDOWS_ARCHIVE, &bytes).map_err(|e| format!("{name}: {e}"))?;
    if names != [PDB_FILE] {
        return Err(format!("{name}: 中身が {PDB_FILE} だけではありません").into());
    }
    Ok(())
}
/// .mcpb のファイルが、通常のファイルで、大きさの上限内で、中身が `check_mcpb_archive` を通ること。
fn check_mcpb_file(path: &Path, version: &Version) -> Result<()> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(format!("{name}: 通常のファイルではありません").into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_ASSET + 1)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_ASSET {
        return Err(format!("{name}: 大きさが不正です").into());
    }
    check_mcpb_archive(&bytes, version).map_err(|e| format!("{name}: {e}").into())
}
/// 公開鍵だけで、アプリと同じ検証（署名・版・大きさ・SHA-256）を通すか確かめる。
/// 秘密の鍵を取り違えた署名や、配布物と更新情報の食い違いをここで落とす。
fn verify(version: &Version, directory: &Path, public_key: [u8; 32]) -> Result<()> {
    let client = UpdateClient::with_public_key(
        DirectoryTransport {
            directory: directory.into(),
            version: version.clone(),
        },
        public_key,
    )?;
    // どの版より古い扱いにして、更新情報の版そのものを取り出す。
    let oldest = Version::parse("0.0.0-0")?;
    let mut present = Vec::new();
    let mut absent = Vec::new();
    for target in TARGETS {
        let name = asset_name(version, target)?;
        if fs::symlink_metadata(directory.join(&name)).is_ok() {
            present.push(target);
        } else {
            absent.push((target, name));
        }
    }
    if present.is_empty() {
        return Err("確認できる配布物がありません".into());
    }
    let mut archives = 0;
    for target in &present {
        let update = client
            .check(VERIFY_URL, &oldest, target, true)?
            .filter(|update| update.version() == version)
            .ok_or("更新情報のバージョンが --version と一致しません")?;
        let name = update.asset().name.clone();
        let download = client.download(update.approve_download())?;
        // インストーラーの中は見られない（その段は同じ一覧から作り、試験が NSIS の一覧と突き合わせる）。
        if is_archive_target(target) {
            check_archive_contents(target, version, download.bytes())
                .map_err(|error| format!("{name}: {error}"))?;
            archives += 1;
        }
    }
    // PDB の付属物があれば、PDB 1 つだけの zip であること（更新情報には載らないので、署名では守られない。形だけ確かめる）。
    let symbols = directory.join(symbols_name(version));
    if fs::symlink_metadata(&symbols).is_ok() {
        check_symbols_archive(&symbols)?;
    }
    // .mcpb があれば、manifest が今の版・実行ファイルが入る形であること（PDB と同じく更新情報には載らないので、形だけ確かめる）。
    let extension = directory.join(mcpb_name(version));
    if fs::symlink_metadata(&extension).is_ok() {
        check_mcpb_file(&extension, version)?;
    }
    // 上で署名と本文が通っているので、ここで確かめるのは「ファイルが無いのに載っている」ことだけ。
    for (target, name) in &absent {
        if let Ok(Some(_)) = client.check(VERIFY_URL, &oldest, target, true) {
            return Err(format!("更新情報にある配布物がありません: {name}").into());
        }
    }
    println!(
        "署名と {} 件の配布物を確認しました（アーカイブ {archives} 件は中身も一覧と一致）",
        present.len()
    );
    Ok(())
}
/// 置き場にすでにある更新情報の版（署名は見ない。読めなければ None）。置き換えてよいかの目安にだけ使う。
fn held_version(existing: &Path) -> Option<Version> {
    let mut bytes = Vec::new();
    File::open(existing)
        .ok()?
        .take(MAX_METADATA as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let envelope: Envelope = serde_json::from_slice(&bytes).ok()?;
    let payload: serde_json::Value = serde_json::from_str(&envelope.payload).ok()?;
    Version::parse(payload.get("version")?.as_str()?).ok()
}
/// 公開した試験版の署名つきの更新情報（`directory` の `UPDATER_FILE`）を、試験版の置き場（固定のタグの Release）へ上書きで置く物として
/// `output` へ写す。写すのは原本のバイト列そのままで、再署名しない（秘密鍵に触れない）。
///
/// - 版は試験版の形（`is_beta_version`）。正式版や形の違う版は置き場に載せない。
/// - 置く前に、公開鍵だけで署名・版・配布物の大きさと SHA-256・梱包の中身を `verify` と同じに確かめる
///   （Draft のあとに Release の資産が差し替えられても、公開した今の物で確かめ直す）。
/// - `existing`（今の置き場の更新情報）の版が今の版以上なら、置き換えず何も書かない（古い試験版を後から公開しても、置き場を戻さない）。
///   `existing` が読めなければ、壊れた置き場を直すつもりで置く。この比べは戻し防止の目安で、署名の確かめではない
///   （アプリが署名を確かめる）。
fn beta_channel(
    version: &Version,
    directory: &Path,
    public_key: [u8; 32],
    existing: Option<&Path>,
    output: &Path,
) -> Result<()> {
    let destination = output.join(UPDATER_FILE);
    remove_if_present(&destination)?;
    if !is_beta_version(version) {
        return Err(format!(
            "ベータ版の置き場に載せられないバージョンです: {version}（プレリリース識別子は alpha.N・beta.N・rc.N の 1 つ）"
        )
        .into());
    }
    verify(version, directory, public_key)?;
    let source = directory.join(UPDATER_FILE);
    let mut bytes = Vec::new();
    File::open(&source)?
        .take(MAX_METADATA as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_METADATA {
        return Err("更新情報が大きすぎます".into());
    }
    if let Some(held) = existing.and_then(held_version) {
        if held.cmp_precedence(version).is_ge() {
            println!(
                "置き場のバージョン {held} は今のバージョン {version} 以上なので、置き換えません"
            );
            return Ok(());
        }
    }
    fs::create_dir_all(output)?;
    let temporary = output.join(format!("{UPDATER_FILE}.tmp"));
    fs::write(&temporary, &bytes)?;
    fs::rename(temporary, destination)?;
    println!("ベータ版の置き場に {version} を置きます");
    Ok(())
}
#[doc(hidden)]
pub fn keygen(output: &Path) -> Result<String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|_| "乱数を取得できません")?;
    let key = SigningKey::from_bytes(&seed);
    let mut file = options.open(output)?;
    writeln!(file, "{}", hex::encode(seed))?;
    file.sync_all()?;
    Ok(hex::encode(key.verifying_key().to_bytes()))
}
