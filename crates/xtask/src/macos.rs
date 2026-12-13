//! macOS の試作の配布物: Intel 向けと Apple Silicon 向けの両方のコードを持つ universal の `Pigmentra.app` を、ad-hoc の署名だけで zip にする。
//!
//! 流れ（`cargo xtask build --target universal-apple-darwin --release` → `cargo xtask bundle --target universal-apple-darwin`）:
//! - `build`: `aarch64-apple-darwin` と `x86_64-apple-darwin` で同じ命令（`-p pigmentra-app -p pigmentra-cli`）をビルドし、`lipo` で 1 つにする
//!   （`target/universal-apple-darwin/release/`）。最低の macOS の版は両方で同じ `MIN_MACOS` に揃える（`MACOSX_DEPLOYMENT_TARGET`）。
//! - `bundle`: `Pigmentra.app/Contents/{Info.plist,MacOS,Resources}` を作り、既存のロゴからアイコン（.icns）を作り、`codesign -s -`（ad-hoc）で署名し、
//!   使う人向けの文書と許諾の表記（Windows・Linux の配布物と同じ一覧）と一緒に `ditto` で zip にする。
//!
//! 署名は ad-hoc だけ（Apple Developer の署名・公証は無い）。ダウンロードした zip の `.app` は Gatekeeper に止められるので、
//! 開き方は README と Release の本文に書く。アプリは自分では入れ替えない（`pigmentra-app` の更新は、新しい版を知らせてリリースのページを開くだけ）。
//! `lipo`・`codesign`・`iconutil`・`sips`・`ditto`・`plutil` は macOS にしか無いので、`build`・`bundle` は macOS の上でだけ動く
//! （`Info.plist` の中身・同梱の一覧・コマンドの引数は、どの OS でも試験で確かめる）。
use super::{
    check_archive_contents, check_docs_listed, cli_exe_name, exe_name, remove_if_present,
    require_sources, root, run, third_party, workspace_version, Result, BUNDLED_DOCS, ROOT_FILES,
};
use pigmentra_update::{asset_name, MACOS_ARCHIVE, MACOS_TRIPLES};
use semver::Version;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// アプリの束（bundle）の名前。
pub(crate) const APP_DIR: &str = "Pigmentra.app";
/// アプリの束の識別子（`CFBundleIdentifier`）。ad-hoc の署名の識別子にも使う。
pub(crate) const BUNDLE_ID: &str = "net.puetsua.pigmentra";
/// アイコンのファイル名（拡張子なし。`CFBundleIconFile`）。
const ICON_NAME: &str = "Pigmentra";
/// アイコンの元になる、今あるアプリのロゴ（新しく描かない）。`.icns` にするのは `iconutil`。
#[doc(hidden)]
pub const ICON_SOURCE: &str = "crates/pigmentra-app/assets/logo/pigmentra-1024.png";
/// 実行ファイルが要求する最低の macOS の版。aarch64 の Mac が動かせる最低の版（Apple Silicon は macOS 11 から）に両方のスライスを揃える。
/// 動作を確かめた版とは別（確かめたのは文書に書いた PC だけ）。`LSMinimumSystemVersion` にも入る。
#[doc(hidden)]
pub const MIN_MACOS: &str = "11.0";
/// `.icns` の元になる `.iconset` の中身（ファイル名と、書き出す一辺の画素数）。macOS の標準の組。
pub const ICONSET: [(&str, u32); 10] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
];
/// ロゴの一辺（`ICONSET` の最大。これより小さい元からは作らない）。
#[doc(hidden)]
pub const ICON_SOURCE_SIZE: u32 = 1024;
/// 署名が束に足すファイル（`codesign` が作る）。
const SIGNATURE_FILE: &str = "Contents/_CodeSignature/CodeResources";

/// `.app` の中の、実行ファイルのパス（`APP_DIR` の中の相対）。
fn app_executable(name: &str) -> String {
    format!("Contents/MacOS/{name}")
}

/// zip の最上位のフォルダの名前（配布物の名前から拡張子を除いた物。`ditto --keepParent` が、このフォルダごと入れる）。
#[doc(hidden)]
pub fn folder_name(version: &Version) -> String {
    let name = asset_name(version, MACOS_ARCHIVE).expect("macOS の配布物の名前");
    name.strip_suffix(".zip").unwrap_or(&name).to_owned()
}

/// `.app` の中のファイル（`APP_DIR` の中の相対）。署名が足す `_CodeSignature` を含む。
#[doc(hidden)]
pub fn app_files() -> Vec<String> {
    [
        "Contents/Info.plist".to_owned(),
        app_executable(exe_name(MACOS_ARCHIVE)),
        app_executable(cli_exe_name(MACOS_ARCHIVE)),
        format!("Contents/Resources/{ICON_NAME}.icns"),
        SIGNATURE_FILE.to_owned(),
    ]
    .into_iter()
    .map(|name| format!("{APP_DIR}/{name}"))
    .collect()
}

/// フォルダの中のファイルの名前（`/` 区切り）。ここが唯一の一覧: `.app` と、Windows・Linux の配布物と同じ文書と許諾の表記。
#[doc(hidden)]
pub fn payload_names() -> Vec<String> {
    app_files()
        .into_iter()
        .chain(
            ROOT_FILES
                .iter()
                .chain(BUNDLED_DOCS)
                .map(|n| (*n).to_owned()),
        )
        .collect()
}

/// zip の中のファイルの名前（最上位のフォルダつき）。`check_archive_contents` がこれと照らす。
#[doc(hidden)]
pub fn archive_names(version: &Version) -> Vec<String> {
    let folder = folder_name(version);
    payload_names()
        .into_iter()
        .map(|name| format!("{folder}/{name}"))
        .collect()
}

/// 表示の版（`CFBundleShortVersionString`）: `x.y.z` の整数だけ。試験版の識別子は入れない（macOS が整数の並びを期待する欄で、
/// 試験版かどうかは配布物の名前と更新情報の版が持つ）。
#[doc(hidden)]
pub fn short_version(version: &Version) -> String {
    format!("{}.{}.{}", version.major, version.minor, version.patch)
}

/// ビルド番号（`CFBundleVersion`）: 正式版は `x.y.z`、試験版は `x.y.z` の後ろに識別子の番号を足した `x.y.z.N`
/// （`0.6.1-rc.2` → `0.6.1.2`。番号の無い識別子は `.0`）。試験版どうし・試験版と正式版を区別するための形で、
/// 新旧の並びは表さない（`alpha.2` と `rc.2` は同じ形になる。版の前後は更新情報の SemVer が決める）。
#[doc(hidden)]
pub fn build_number(version: &Version) -> String {
    let base = short_version(version);
    if version.pre.is_empty() {
        return base;
    }
    let number = version
        .pre
        .as_str()
        .rsplit('.')
        .next()
        .and_then(|last| last.parse::<u64>().ok())
        .unwrap_or(0);
    format!("{base}.{number}")
}

/// `Info.plist` に入れる文字列の XML の読み替え（版・固定の文だけが入るので、`&`・`<`・`>` だけを替える）。
#[doc(hidden)]
pub fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `Info.plist` の中身。版はワークスペースの版（表示の版とビルド番号の形は `short_version`・`build_number`）。
///
/// 書かない物: ファイルの関連付け（`CFBundleDocumentTypes`）。macOS が `.pgt` を開く要求を渡すのは Apple Event で、アプリはまだ受けていないので、
/// 載せると「このアプリで開く」に出て、開いても何も開かない。
#[doc(hidden)]
pub fn info_plist(version: &Version) -> String {
    let string = |text: &str| format!("<string>{}</string>", xml(text));
    let entries: Vec<(&str, String)> = vec![
        ("CFBundleDevelopmentRegion", string("en")),
        ("CFBundleExecutable", string(exe_name(MACOS_ARCHIVE))),
        ("CFBundleIconFile", string(ICON_NAME)),
        ("CFBundleIdentifier", string(BUNDLE_ID)),
        ("CFBundleInfoDictionaryVersion", string("6.0")),
        ("CFBundleName", string("Pigmentra")),
        ("CFBundleDisplayName", string("Pigmentra")),
        ("CFBundlePackageType", string("APPL")),
        (
            "CFBundleShortVersionString",
            string(&short_version(version)),
        ),
        ("CFBundleVersion", string(&build_number(version))),
        (
            "LSApplicationCategoryType",
            string("public.app-category.graphics-design"),
        ),
        ("LSMinimumSystemVersion", string(MIN_MACOS)),
        ("NSHighResolutionCapable", "<true/>".to_owned()),
        (
            "NSHumanReadableCopyright",
            string("Copyright (c) 2026 Puetsua"),
        ),
        // 2 つの GPU を持つ Mac で、軽い GPU を使えるようにする（描画は wgpu の Metal）
        ("NSSupportsAutomaticGraphicsSwitching", "<true/>".to_owned()),
    ];
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    for (key, value) in entries {
        text.push_str(&format!("\t<key>{key}</key>\n\t{value}\n"));
    }
    text.push_str("</dict>\n</plist>\n");
    text
}

/// `lipo -create` の引数（出力 → 入力の順に、2 つのスライスを並べる）。
#[doc(hidden)]
pub fn lipo_args(output: &Path, inputs: &[PathBuf]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-create".into(), "-output".into(), output.into()];
    args.extend(inputs.iter().map(OsString::from));
    args
}

/// `lipo -archs` の出力が、Apple Silicon（arm64）と Intel（x86_64）の両方で、ほかを含まないこと。
#[doc(hidden)]
pub fn check_archs(file: &str, archs: &str) -> Result<()> {
    let mut found: Vec<&str> = archs.split_whitespace().collect();
    found.sort_unstable();
    if found == ["arm64", "x86_64"] {
        Ok(())
    } else {
        Err(format!(
            "{file} が universal ではありません（アーキテクチャ: {}。要るのは arm64 と x86_64 の両方だけ）",
            if found.is_empty() {
                "なし".to_owned()
            } else {
                found.join("・")
            }
        )
        .into())
    }
}

/// `.iconset` の 1 枚を作る `sips` の引数（一辺 `size` 画素に縮める。元と同じ大きさなら縮めずそのまま写す）。
#[doc(hidden)]
pub fn sips_args(source: &Path, size: u32, output: &Path) -> Vec<OsString> {
    vec![
        "-z".into(),
        size.to_string().into(),
        size.to_string().into(),
        source.into(),
        "--out".into(),
        output.into(),
    ]
}

/// `ditto` の引数。束ごと（`--keepParent`）zip にし、リソースフォーク・拡張属性・検疫の印は入れない（`__MACOSX/._*` の項目や
/// `com.apple.quarantine` が zip に入ると、展開した束の署名が崩れたり、検疫の印が最初から付いたりする）。
#[doc(hidden)]
pub fn ditto_args(folder: &Path, zip: &Path) -> Vec<OsString> {
    [
        "-c",
        "-k",
        "--keepParent",
        "--norsrc",
        "--noextattr",
        "--noqtn",
    ]
    .into_iter()
    .map(OsString::from)
    .chain([OsString::from(folder), OsString::from(zip)])
    .collect()
}

/// `codesign` の引数（ad-hoc の署名: 証明書を使わず `-` で署名する）。束の中の実行ファイルも署名する（`--deep`）。
/// `--identifier` は付けない: 束の識別子は `Info.plist` の `CFBundleIdentifier`（`net.puetsua.pigmentra`）から取られ、
/// 束の中のコマンドライン（Info.plist の無い実行ファイル）には、ファイル名に中身のハッシュを足した別の識別子（`pigmentra-cli-…`）が付く。
/// `--identifier` を付けると、`--deep` で両方に同じ識別子が付いてしまう。
#[doc(hidden)]
pub fn codesign_args(app: &Path) -> Vec<OsString> {
    ["--force", "--deep", "--sign", "-"]
        .into_iter()
        .map(OsString::from)
        .chain([OsString::from(app)])
        .collect()
}

/// macOS にしか無いツール（`build`・`bundle`・事前確認が使う）。
pub(crate) const HOST_TOOLS: [&str; 6] =
    ["lipo", "codesign", "iconutil", "sips", "ditto", "plutil"];

fn require_macos_host() -> Result<()> {
    if cfg!(target_os = "macos") {
        Ok(())
    } else {
        Err(format!(
            "macOS の配布物は macOS の上でだけ作れます（{} が要ります）",
            HOST_TOOLS.join("・")
        )
        .into())
    }
}

/// `PATH` にあるツールの場所。無ければ None（事前確認が、macOS の runner でツールが揃っているかを見る）。
pub(crate) fn find_tool(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// `build` が作る実行ファイル（2 つのターゲットのそれぞれと、universal）。
#[doc(hidden)]
pub fn build_outputs(root: &Path) -> Vec<PathBuf> {
    let release = |directory: &str| root.join("target").join(directory).join("release");
    MACOS_TRIPLES
        .iter()
        .copied()
        .chain([MACOS_ARCHIVE])
        .flat_map(|directory| {
            [exe_name(MACOS_ARCHIVE), cli_exe_name(MACOS_ARCHIVE)]
                .map(|name| release(directory).join(name))
        })
        .collect()
}

/// 前回の出力を消す。ビルドが途中で失敗したときに、前回の実行ファイルが残って、`bundle` が古い物を新しい版として梱包しないように、
/// `build` は最初にこれを呼ぶ。
#[doc(hidden)]
pub fn clear_outputs(root: &Path) -> Result<()> {
    for path in build_outputs(root) {
        remove_if_present(&path)?;
    }
    Ok(())
}

/// 2 つのスライスをビルドして `lipo` で 1 つにし、`target/universal-apple-darwin/release/` に置く。
/// `cargo_release` は 1 つの Rust のターゲットのリリースビルドの命令（更新用の公開鍵の扱いを `build` と同じにして渡される）。
#[doc(hidden)]
pub fn build(cargo_release: impl Fn(&str) -> Command) -> Result<()> {
    require_macos_host()?;
    let root = root();
    clear_outputs(&root)?;
    for triple in MACOS_TRIPLES {
        let mut command = cargo_release(triple);
        // 両方のスライスの最低の版を揃える（cc を使う依存の C のコードも同じ版で組まれる）
        command.env("MACOSX_DEPLOYMENT_TARGET", MIN_MACOS);
        run(&mut command)?;
    }
    let out = root.join("target").join(MACOS_ARCHIVE).join("release");
    fs::create_dir_all(&out)?;
    for name in [exe_name(MACOS_ARCHIVE), cli_exe_name(MACOS_ARCHIVE)] {
        let output = out.join(name);
        let inputs: Vec<PathBuf> = MACOS_TRIPLES
            .iter()
            .map(|triple| root.join("target").join(triple).join("release").join(name))
            .collect();
        run(Command::new("lipo").args(lipo_args(&output, &inputs)))?;
        let archs = Command::new("lipo").arg("-archs").arg(&output).output()?;
        check_archs(name, &String::from_utf8_lossy(&archs.stdout))?;
        println!("universal: {}", output.display());
    }
    Ok(())
}

/// アイコン（.icns）を、今あるロゴから作る。元の PNG が足りない大きさなら、何も作らず断る。
fn make_icon(root: &Path, work: &Path, destination: &Path) -> Result<()> {
    let source = root.join(ICON_SOURCE);
    check_icon_source(&source)?;
    let iconset = work.join(format!("{ICON_NAME}.iconset"));
    let _ = fs::remove_dir_all(&iconset);
    fs::create_dir_all(&iconset)?;
    for (name, size) in ICONSET {
        // sips は 1 枚ごとに元と出力の名前を標準出力へ書くので、静かにする（失敗は終了コードで分かる）
        run(Command::new("sips")
            .args(sips_args(&source, size, &iconset.join(name)))
            .stdout(Stdio::null()))?;
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    run(Command::new("iconutil")
        .args(["-c", "icns", "-o"])
        .arg(destination)
        .arg(&iconset))
}

/// PNG の頭（署名と IHDR）から、一辺の画素数を読む。PNG でなければ None。
#[doc(hidden)]
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != MAGIC || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4 バイト"));
    Some((number(16), number(20)))
}

/// アイコンの元のロゴが PNG で、`.iconset` の最大の大きさ（1024）を縮めずに作れること。
#[doc(hidden)]
pub fn check_icon_source(source: &Path) -> Result<()> {
    let bytes = fs::read(source)
        .map_err(|_| format!("アイコンの元のロゴがありません: {}", source.display()))?;
    match png_size(&bytes) {
        Some((width, height)) if width == ICON_SOURCE_SIZE && height == ICON_SOURCE_SIZE => Ok(()),
        Some((width, height)) => Err(format!(
            "アイコンの元のロゴが {ICON_SOURCE_SIZE} x {ICON_SOURCE_SIZE} ではありません（{width} x {height}）"
        )
        .into()),
        None => Err(format!("アイコンの元のロゴが PNG ではありません: {}", source.display()).into()),
    }
}

/// フォルダの中に置くファイル（名前 → 元）。`.app` の中の物は `bundle` が作るので、文書と許諾の表記だけ。
#[doc(hidden)]
pub fn documents(root: &Path, license_dir: &Path) -> Vec<(String, PathBuf)> {
    ROOT_FILES
        .iter()
        .chain(BUNDLED_DOCS)
        .map(|name| {
            let source = match *name {
                "DEPENDENCIES.md" => license_dir.join("THIRD_PARTY.md"),
                "THIRD_PARTY_LICENSES.txt" => license_dir.join("THIRD_PARTY_LICENSES.txt"),
                _ => root.join(name),
            };
            ((*name).to_owned(), source)
        })
        .collect()
}

fn copy_into(source: &Path, destination: &Path, executable: bool) -> Result<()> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, destination)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        fs::set_permissions(destination, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    Ok(())
}

/// `.app` と文書を組み、署名して、zip にする（`target/dist/pigmentra-<版>-macos-universal-experimental.zip`）。
#[doc(hidden)]
pub fn bundle() -> Result<()> {
    require_macos_host()?;
    let root = root();
    let version = workspace_version()?;
    let name = asset_name(&version, MACOS_ARCHIVE)?;
    let out = root.join("target/dist");
    fs::create_dir_all(&out)?;
    let destination = out.join(&name);
    // 前回成功した配布物を今回の失敗と取り違えない
    remove_if_present(&destination)?;

    check_docs_listed(&root)?;
    run(&mut third_party(&root, MACOS_ARCHIVE))?;
    let license_dir = root
        .join("target/third-party")
        .join(MACOS_ARCHIVE)
        .join("pigmentra-app");
    let documents = documents(&root, &license_dir);
    require_sources(&documents)?;
    let built = root.join("target").join(MACOS_ARCHIVE).join("release");
    let executables: Vec<(String, PathBuf)> =
        [exe_name(MACOS_ARCHIVE), cli_exe_name(MACOS_ARCHIVE)]
            .into_iter()
            .map(|executable| (executable.to_owned(), built.join(executable)))
            .collect();
    require_sources(&executables)?;
    for (executable, path) in &executables {
        let archs = Command::new("lipo").arg("-archs").arg(path).output()?;
        check_archs(executable, &String::from_utf8_lossy(&archs.stdout))?;
    }

    // 段取り用のフォルダは前回の物を消して作り直す（target/ の中）
    let work = root.join("target/macos").join(MACOS_ARCHIVE);
    let _ = fs::remove_dir_all(&work);
    let folder = work.join(folder_name(&version));
    let app = folder.join(APP_DIR);
    for (executable, path) in &executables {
        copy_into(path, &app.join(app_executable(executable)), true)?;
    }
    let plist = app.join("Contents/Info.plist");
    fs::write(&plist, info_plist(&version))?;
    run(Command::new("plutil").arg("-lint").arg(&plist))?;
    make_icon(
        &root,
        &work,
        &app.join(format!("Contents/Resources/{ICON_NAME}.icns")),
    )?;
    for (document, source) in &documents {
        copy_into(source, &folder.join(document), false)?;
    }

    // 署名は束の中身が全部そろってから 1 回だけ（署名のあとに束の中を変えると、署名が崩れる）
    run(Command::new("codesign").args(codesign_args(&app)))?;
    run(Command::new("codesign")
        .args(["--verify", "--deep", "--strict", "--verbose=2"])
        .arg(&app))?;

    // 一時のファイルに作ってから最後に 1 回の rename で置く（失敗した作りかけを配布物として見せない）
    let temporary = destination.with_extension("tmp");
    let _ = fs::remove_file(&temporary);
    let zipped = run(Command::new("ditto").args(ditto_args(&folder, &temporary))).and_then(|_| {
        // 作った zip の中身が、一覧と同じ（`__MACOSX` などが入っていない）ことを、その場で確かめる
        check_archive_contents(MACOS_ARCHIVE, &version, &fs::read(&temporary)?)?;
        Ok(fs::rename(&temporary, &destination)?)
    });
    if let Err(error) = zipped {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    println!("配布物: {}", destination.display());
    Ok(())
}
