//! 配布の確かめを、`xtask` の命令を実際に走らせて試す: 署名した更新情報を `verify` と更新の口が受け取り、書き換えは断ること。
//! インストーラー（`installer/pigmentra.nsi`）が配布物の一覧どおりに入れて消すこと。
use ed25519_dalek::SigningKey;
use pigmentra_update::{
    asset_name, UpdateClient, TARGETS, UPDATER_FILE, WINDOWS_ARCHIVE, WINDOWS_INSTALLER,
};
use semver::Version;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const VERSION: &str = "1.2.3";
/// 試験だけの使い捨ての鍵。本番鍵は作らない。
const SEED: [u8; 32] = [42; 32];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "xtask-release-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `xtask` を走らせ、成否と、標準出力・標準エラーをまとめた文を返す。
fn xtask(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .env_remove("PIGMENTRA_UPDATE_PRIVATE_KEY")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

/// インストーラーの台本が入れるファイル（根のファイルと文書、`/` 区切り）と、消すファイル・消すフォルダ。
struct Nsis {
    installed: BTreeSet<String>,
    docs: BTreeSet<String>,
    deleted: BTreeSet<String>,
    folders: BTreeSet<String>,
    script: String,
}
fn nsis() -> Nsis {
    let script = fs::read_to_string(repo().join("installer/pigmentra.nsi")).unwrap();
    let script = script.trim_start_matches('\u{feff}').to_owned();
    let mut n = Nsis {
        installed: BTreeSet::new(),
        docs: BTreeSet::new(),
        deleted: BTreeSet::new(),
        folders: BTreeSet::new(),
        script: String::new(),
    };
    let name = |rest: &str| {
        rest.trim_end_matches('"')
            .replace("${EXE}", "pigmentra.exe")
            .replace("${CLI_EXE}", "pigmentra-cli.exe")
            .replace("${UNINSTALLER}", "uninstall.exe")
    };
    for line in script.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("File \"${STAGE}\\") {
            n.installed.insert(name(rest));
        } else if let Some(rest) = line.strip_prefix("Delete \"$INSTDIR\\") {
            n.deleted.insert(name(rest));
        } else if let Some(rest) = line.strip_prefix("RMDir \"$INSTDIR\\") {
            n.folders.insert(name(rest));
        } else if let Some(rest) = line.strip_prefix("!insertmacro ${ACTION} ") {
            let quoted: Vec<_> = rest.split('"').skip(1).step_by(2).collect();
            assert_eq!(quoted.len(), 2, "{line}");
            n.docs
                .insert(format!("{}/{}", quoted[0].replace('\\', "/"), quoted[1]));
        }
    }
    // マクロの本体（`${DIR}\${NAME}`・`$R1`）は一覧ではない。
    n.installed.retain(|f| !f.contains('$'));
    n.deleted.retain(|f| !f.contains('$'));
    n.script = script;
    n
}

/// `names` を入れた Windows の zip と、並べて置くインストーラーを `dir` に作り、`xtask updater-json --sign` で署名する。
fn signed_release(dir: &Path, names: &BTreeSet<String>) {
    let version = Version::parse(VERSION).unwrap();
    let zip_path = dir.join(asset_name(&version, WINDOWS_ARCHIVE).unwrap());
    let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
    for name in names {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    fs::write(
        dir.join(asset_name(&version, WINDOWS_INSTALLER).unwrap()),
        b"setup",
    )
    .unwrap();
    let keys = Scratch::new();
    let key = keys.0.join("disposable.hex");
    fs::write(&key, hex::encode(SEED)).unwrap();
    let (ok, text) = xtask(&[
        "updater-json",
        "--version",
        VERSION,
        "--assets",
        dir.to_str().unwrap(),
        "--sign",
        "--key-file",
        key.to_str().unwrap(),
    ]);
    assert!(ok, "updater-json: {text}");
}

fn verify(dir: &Path) -> (bool, String) {
    let public = hex::encode(SigningKey::from_bytes(&SEED).verifying_key().to_bytes());
    xtask(&[
        "verify",
        "--version",
        VERSION,
        "--assets",
        dir.to_str().unwrap(),
        "--public-key",
        &public,
    ])
}

/// インストーラーは、`verify` が照らす配布物の一覧とちょうど同じファイルを入れ、アンインストールで同じものと
/// 自分自身だけを消す（文書のフォルダは空のときだけ消し、入れ先を丸ごとは消さない）。
#[test]
fn the_installer_installs_and_removes_exactly_the_payload() {
    let n = nsis();
    // 台本の一覧どおりの zip が `verify` を通る = 台本の一覧が配布物の一覧と同じ。
    let d = Scratch::new();
    let payload: BTreeSet<String> = n.installed.union(&n.docs).cloned().collect();
    signed_release(&d.0, &payload);
    let (ok, text) = verify(&d.0);
    assert!(ok, "インストーラーの一覧が配布物の一覧と違う: {text}");

    let mut expected_deleted = n.installed.clone();
    expected_deleted.insert("uninstall.exe".into());
    assert_eq!(
        n.deleted, expected_deleted,
        "アンインストールで消すファイルが入れるファイルと違う"
    );
    let expected_folders: BTreeSet<String> = n
        .docs
        .iter()
        .flat_map(|f| {
            let parts: Vec<_> = f.split('/').collect();
            (1..parts.len()).map(move |i| parts[..i].join("\\"))
        })
        .collect();
    assert_eq!(n.folders, expected_folders);
    assert!(
        !n.script.contains("RMDir /r \"$INSTDIR"),
        "入れ先を丸ごとは消さない"
    );
    for doc in &n.docs {
        assert!(repo().join(doc).is_file(), "{doc} がリポジトリに無い");
    }
}

/// 署名した配布物は `verify` と更新の口の両方が受け取り、落とした中身も同じ。配布物を 1 バイト書き換えると、
/// 文書が 1 つ欠けると、どちらも断る。
#[test]
fn a_signed_release_is_accepted_and_a_changed_one_is_refused() {
    let n = nsis();
    let payload: BTreeSet<String> = n.installed.union(&n.docs).cloned().collect();
    let d = Scratch::new();
    signed_release(&d.0, &payload);
    assert!(verify(&d.0).0);

    struct Folder(PathBuf);
    impl pigmentra_update::Transport for Folder {
        fn get(&self, url: &str, _: usize) -> Result<Vec<u8>, pigmentra_update::Error> {
            let file = url.rsplit('/').next().unwrap();
            fs::read(self.0.join(file)).map_err(|e| pigmentra_update::Error(e.to_string()))
        }
    }
    let version = Version::parse(VERSION).unwrap();
    let zip_path = d.0.join(asset_name(&version, WINDOWS_ARCHIVE).unwrap());
    let client = UpdateClient::with_public_key(
        Folder(d.0.clone()),
        SigningKey::from_bytes(&SEED).verifying_key().to_bytes(),
    )
    .unwrap();
    let update = client
        .check(
            &format!("https://example.invalid/{UPDATER_FILE}"),
            &Version::new(1, 0, 0),
            TARGETS[0],
            false,
        )
        .unwrap()
        .expect("新しい版が出ていない");
    assert_eq!(
        client.download(update.approve_download()).unwrap().bytes(),
        fs::read(&zip_path).unwrap()
    );

    // 署名の後で配布物を書き換える。
    let mut bytes = fs::read(&zip_path).unwrap();
    bytes.push(0);
    fs::write(&zip_path, &bytes).unwrap();
    let (ok, text) = verify(&d.0);
    assert!(!ok, "書き換えた配布物を通した: {text}");
    let update = client
        .check(
            &format!("https://example.invalid/{UPDATER_FILE}"),
            &Version::new(1, 0, 0),
            TARGETS[0],
            false,
        )
        .unwrap()
        .unwrap();
    assert!(client.download(update.approve_download()).is_err());

    // 文書が 1 つ欠けた配布物は、署名が正しくても断る（名前つきで）。
    let d = Scratch::new();
    let mut short = payload.clone();
    assert!(short.remove("docs/PSD.md"));
    signed_release(&d.0, &short);
    let (ok, text) = verify(&d.0);
    assert!(!ok && text.contains("docs/PSD.md"), "{text}");
}
