//! 署名付き更新情報の検証。HTTP は呼び出し側が実装し、ファイルの置換は行わない。
use ed25519_dalek::{Signature, VerifyingKey};
pub use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

pub const RELEASE_BASE: &str = "https://github.com/puetsua/Pigmentra/releases/download";
/// アプリが更新情報を取る場所。GitHub の「最新の Release」（下書き・プレリリースを除く最新）の資産へ飛ぶ。
/// ファイル名に schema の番号（`UPDATER_SCHEMA`）を含める。schema を上げた更新情報は別の名前に置き、
/// 旧い schema を読むアプリが取る更新情報を旧形式のまま残すため。
pub const UPDATER_URL: &str =
    "https://github.com/puetsua/Pigmentra/releases/latest/download/updater-v1.json";
/// 更新情報の本文の schema。変えるときは `UPDATER_FILE` と `UPDATER_URL` の番号も上げ、旧い名前のファイルも残して配る。
pub const UPDATER_SCHEMA: u32 = 1;
/// Release に置く更新情報のファイル名（`UPDATER_URL` の末尾）。
pub const UPDATER_FILE: &str = "updater-v1.json";
/// 試験版の更新情報を置く固定のタグ。GitHub の prerelease の Release で、「最新の Release」（`UPDATER_URL` の行き先）にならない。
/// 公開した試験版の署名つきの `UPDATER_FILE` を、原本のまま上書きで置く（`cargo xtask beta-channel`）。
pub const BETA_CHANNEL_TAG: &str = "updater-beta";
/// 設定「試験版を使う」を入れたアプリが、stable に加えて取る場所（固定のタグの資産。認証なし・API の回数の上限なし）。
/// `UPDATER_SCHEMA` を上げたときは、`UPDATER_URL` と一緒にファイル名の番号も上げる。
pub const BETA_UPDATER_URL: &str =
    "https://github.com/puetsua/Pigmentra/releases/download/updater-beta/updater-v1.json";
pub const MAX_METADATA: usize = 1024 * 1024;
pub const MAX_ASSET: u64 = 2 * 1024 * 1024 * 1024;
/// 更新情報に載せられる配布物の数の上限。対象を足しても旧版のクライアントが読めるよう、
/// 既知の対象の数ではなく固定の値にする。
pub const MAX_ASSETS: usize = 32;
/// 配布物の種類の鍵。三つ組みの対象のアーカイブ（zip・tar.gz）のほかに、Windows のインストーラーを別の鍵で載せる。
/// 知らない鍵の配布物は旧いクライアントが読み飛ばすので、種類を足しても schema は上げない。
pub const WINDOWS_ARCHIVE: &str = "x86_64-pc-windows-msvc";
pub const LINUX_ARCHIVE: &str = "x86_64-unknown-linux-gnu";
/// Linux の ARM（aarch64）の試作の配布物（tar.gz）の鍵。実機では確かめておらず、アプリは自分では入れ替えない
/// （新しい版を知らせて、その版のリリースのページを開くだけ）。
pub const LINUX_ARM_ARCHIVE: &str = "aarch64-unknown-linux-gnu";
/// Windows のインストーラー（NSIS の setup.exe）。インストール済みの Windows のアプリが自分を更新するときの配布物。
pub const WINDOWS_INSTALLER: &str = "x86_64-pc-windows-msvc-setup";
/// macOS の試作の配布物（Intel と Apple Silicon の両方に入る universal の .app を入れた zip）の鍵。Rust のターゲットではなく、
/// 2 つのターゲット（`MACOS_TRIPLES`）でビルドして 1 つにまとめた物の名前。署名は ad-hoc だけで、アプリは自分では入れ替えない
/// （新しい版を知らせて、その版のリリースのページを開くだけ）。
pub const MACOS_ARCHIVE: &str = "universal-apple-darwin";
/// `MACOS_ARCHIVE` を作る 2 つの Rust のターゲット。
pub const MACOS_TRIPLES: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
/// `MACOS_ARCHIVE` の配布物名に入る呼び名（「試作」と分かる形）。
const MACOS_NAME: &str = "macos-universal-experimental";
/// `LINUX_ARM_ARCHIVE` の配布物名に入る呼び名（x86_64 の Linux と並べて見分けられるよう、ターゲットの名前に「試作」を足した形）。
const LINUX_ARM_NAME: &str = "aarch64-unknown-linux-gnu-experimental";
/// 並びは更新情報の配布物の並び。試験が添字で指す先頭の 4 つ（Windows の zip・Linux・Windows のインストーラー・macOS）の位置は変えない。
pub const TARGETS: [&str; 5] = [
    WINDOWS_ARCHIVE,
    LINUX_ARCHIVE,
    WINDOWS_INSTALLER,
    MACOS_ARCHIVE,
    LINUX_ARM_ARCHIVE,
];
/// アーカイブ（zip・tar.gz）の対象か。`build`・`bundle` に渡せるのはこれだけ。
pub fn is_archive_target(target: &str) -> bool {
    target == WINDOWS_ARCHIVE
        || target == LINUX_ARCHIVE
        || target == LINUX_ARM_ARCHIVE
        || target == MACOS_ARCHIVE
}

/// 更新情報に、この環境の対象の配布物が無いときの `Error` の文（署名・形式は通っている。`Error::is_missing_target` が見分ける）。
const MISSING_TARGET: &str = "対象の配布物がありません";

/// 試験版の版が持つプレリリース識別子の名前（並びは SemVer の辞書順と同じ: alpha < beta < rc）。
pub const BETA_NAMES: [&str; 3] = ["alpha", "beta", "rc"];
/// 試験版の版か。プレリリース識別子が `alpha.N`・`beta.N`・`rc.N`（N は整数）の 1 つだけのもの。
/// この形にすると、版の前後が SemVer のとおりに並ぶ（`rc.2` < `rc.10` < 正式版）。`rc10` のような書き方は
/// 辞書順で `rc10` < `rc2` になり、新しい試験版が古く見えるので、試験版として認めない。
pub fn is_beta_version(version: &Version) -> bool {
    let mut parts = version.pre.as_str().split('.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(name), Some(number), None) => {
            BETA_NAMES.contains(&name)
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);
impl Error {
    /// 検証は通ったが、更新情報にこの環境の対象の配布物が無い（壊れた・改ざんされた更新情報ではない）。
    pub fn is_missing_target(&self) -> bool {
        self.0 == MISSING_TARGET
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for Error {}
fn fail(message: &str) -> Error {
    Error(message.into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub target: String,
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    pub assets: Vec<Asset>,
}
/// 署名検証後の本文の読み取り用。配布物は対象を見てから厳密に読む。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    schema: u32,
    version: String,
    assets: Vec<serde_json::Value>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// 署名対象の UTF-8。検証前に解析・正規化しない。
    pub payload: String,
    pub signature: Option<String>,
}

pub fn asset_name(version: &Version, target: &str) -> Result<String, Error> {
    let (stem, extension) = match target {
        WINDOWS_ARCHIVE => (target, "zip"),
        LINUX_ARCHIVE => (target, "tar.gz"),
        LINUX_ARM_ARCHIVE => (LINUX_ARM_NAME, "tar.gz"),
        WINDOWS_INSTALLER => (target, "exe"),
        MACOS_ARCHIVE => (MACOS_NAME, "zip"),
        _ => return Err(fail("未対応の配布ターゲットです")),
    };
    Ok(format!("pigmentra-{version}-{stem}.{extension}"))
}
pub fn asset_url(version: &Version, name: &str) -> String {
    format!("{RELEASE_BASE}/{version}/{name}")
}
/// その版の Release のページ（アプリを自動で入れ替えない環境で、利用者に開いてもらう）。
pub fn release_page(version: &Version) -> String {
    let releases = RELEASE_BASE
        .strip_suffix("/download")
        .unwrap_or(RELEASE_BASE);
    format!("{releases}/tag/{version}")
}
pub fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 実装は HTTPS の証明書を検証し、タイムアウトを設け、読み込み中にも上限を守ること。
/// 認証情報を別ホストへ転送しない。試験にはメモリ上の実装を利用できる。
pub trait Transport {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, Error>;
}

fn parse_hex_key(key: Option<&str>) -> Result<[u8; 32], Error> {
    let key = key.ok_or_else(|| fail("更新用公開鍵が組み込まれていません"))?;
    hex::decode(key)
        .map_err(|_| fail("公開鍵の形式が不正です"))?
        .try_into()
        .map_err(|_| fail("公開鍵の長さが不正です"))
}

/// ビルド時に組み込んだ公開鍵（`PIGMENTRA_UPDATE_PUBLIC_KEY`）。未設定・空・形式が不正なら Err。
/// アプリは、これが Ok のビルドだけに更新の項目を出す。弱い鍵は `UpdateClient::with_public_key` が断る。
pub fn embedded_public_key() -> Result<[u8; 32], Error> {
    parse_hex_key(option_env!("PIGMENTRA_UPDATE_PUBLIC_KEY"))
}

fn verifying_key(key: [u8; 32]) -> Result<VerifyingKey, Error> {
    let key = VerifyingKey::from_bytes(&key).map_err(|_| fail("公開鍵が不正です"))?;
    if key.is_weak() {
        return Err(fail("弱い公開鍵は使えません"));
    }
    Ok(key)
}

/// 公開鍵として使えるか（曲線の上の点で、弱い鍵でない）。配布のビルドが、組み込む前に確かめる。
pub fn check_public_key(key: [u8; 32]) -> Result<(), Error> {
    verifying_key(key).map(|_| ())
}

pub struct UpdateClient<T> {
    transport: T,
    key: VerifyingKey,
}
impl<T: Transport> UpdateClient<T> {
    /// 公開鍵は配布時に PIGMENTRA_UPDATE_PUBLIC_KEY（32 バイトの hex）で組み込む。
    pub fn embedded(transport: T) -> Result<Self, Error> {
        Self::from_hex_key(transport, option_env!("PIGMENTRA_UPDATE_PUBLIC_KEY"))
    }
    /// 16 進の公開鍵から作る（未設定・形式・長さ・弱い鍵は Err）。
    pub fn from_hex_key(transport: T, key: Option<&str>) -> Result<Self, Error> {
        Self::with_public_key(transport, parse_hex_key(key)?)
    }
    /// 通信の口（試験で呼ばれた URL を見るため）。
    pub fn transport(&self) -> &T {
        &self.transport
    }
    /// 呼び出し側が信頼した公開鍵だけを渡す。更新情報から公開鍵を取得しない。
    pub fn with_public_key(transport: T, key: [u8; 32]) -> Result<Self, Error> {
        Ok(Self {
            transport,
            key: verifying_key(key)?,
        })
    }
    pub fn check(
        &self,
        url: &str,
        current: &Version,
        target: &str,
        allow_prerelease: bool,
    ) -> Result<Option<AvailableUpdate>, Error> {
        if !url.starts_with("https://") {
            return Err(fail("HTTPS が必要です"));
        }
        let bytes = self.transport.get(url, MAX_METADATA)?;
        if bytes.len() > MAX_METADATA {
            return Err(fail("更新情報が大きすぎます"));
        }
        let envelope: Envelope =
            serde_json::from_slice(&bytes).map_err(|_| fail("更新情報の形式が不正です"))?;
        let signature = hex::decode(envelope.signature.ok_or_else(|| fail("署名がありません"))?)
            .map_err(|_| fail("署名の形式が不正です"))?;
        let signature =
            Signature::from_slice(&signature).map_err(|_| fail("署名の長さが不正です"))?;
        self.key
            .verify_strict(envelope.payload.as_bytes(), &signature)
            .map_err(|_| fail("署名が一致しません"))?;
        let manifest: RawManifest =
            serde_json::from_str(&envelope.payload).map_err(|_| fail("本文の形式が不正です"))?;
        let version =
            Version::parse(&manifest.version).map_err(|_| fail("バージョンの形式が不正です"))?;
        if manifest.schema != UPDATER_SCHEMA
            || manifest.assets.is_empty()
            || manifest.assets.len() > MAX_ASSETS
        {
            return Err(fail("更新情報のバージョンまたは配布物の数が不正です"));
        }
        // 署名済みでも、このクライアントが知らない対象の配布物は読み飛ばす。
        // 対象を足した版の更新情報を、すでに配った版が拒否しないため。
        // 知っている対象の配布物は、形・名前・URL・大きさ・SHA-256 まで厳密に確かめる。
        let mut seen = std::collections::HashSet::new();
        let mut assets = Vec::new();
        for raw in manifest.assets {
            let target = raw
                .get("target")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| fail("配布物の指定が不正です"))?;
            if !TARGETS.contains(&target) {
                continue;
            }
            let asset: Asset =
                serde_json::from_value(raw).map_err(|_| fail("配布物の指定が不正です"))?;
            let name = asset_name(&version, &asset.target)?;
            if !seen.insert(asset.target.clone())
                || asset.name != name
                || asset.url != asset_url(&version, &name)
                || asset.size == 0
                || asset.size > MAX_ASSET
                || asset.sha256.len() != 64
                || !asset
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(fail("配布物の指定が不正です"));
            }
            assets.push(asset);
        }
        // build metadata は版の前後に影響させない。
        if version.cmp_precedence(current).is_le() || (!allow_prerelease && !version.pre.is_empty())
        {
            return Ok(None);
        }
        let asset = assets
            .into_iter()
            .find(|a| a.target == target)
            .ok_or_else(|| fail(MISSING_TARGET))?;
        Ok(Some(AvailableUpdate { version, asset }))
    }
    /// stable の更新情報（`stable_url`）と、あれば試験版の置き場（`beta_url`）の両方を見て、今の版より新しい方を返す。
    /// どちらも署名・形式・版・対象を `check` と同じ厳しさで確かめる（同じ鍵）。stable が試験版の版を載せていても受けない。
    ///
    /// - 試験版の置き場が引けない・検証を通らない・対象が無いときは、無かったことにして stable の結果だけで答える
    ///   （まだ試験版を 1 つも出していない間も含む。試験版が使えないことで stable の更新まで止めない）。
    /// - 逆に stable が引けないときは、試験版が新しい版を見つけたときだけそれを返す。「新しい版なし」とは答えない
    ///   （引けなかった stable に、もっと新しい版があるかもしれないため）。
    /// - 同じ版が両方にあれば stable を返す。版を下げる更新は返さない（`check` が今の版以下を断る）。
    pub fn check_channels(
        &self,
        stable_url: &str,
        beta_url: Option<&str>,
        current: &Version,
        target: &str,
    ) -> Result<Option<AvailableUpdate>, Error> {
        let (stable, beta) = self.check_each(stable_url, beta_url, current, target);
        merge_channels(stable, beta)
    }
    /// `check_channels` の前半: 両方の置き場を別々に確かめる。1 つ目は stable の結果、2 つ目は試験版の置き場が見つけた新しい版
    /// （`beta_url` が無い・引けない・検証を通らない・対象が無い・今の版より新しくない、はどれも `None`）。
    /// 束ねるのは `merge_channels`。結果を受け取る側が、どちらを数えるかをあとで決めたいとき（確かめの途中で設定が変わる）に使う。
    pub fn check_each(
        &self,
        stable_url: &str,
        beta_url: Option<&str>,
        current: &Version,
        target: &str,
    ) -> (
        Result<Option<AvailableUpdate>, Error>,
        Option<AvailableUpdate>,
    ) {
        let stable = self.check(stable_url, current, target, false);
        let beta = beta_url.and_then(|url| self.check(url, current, target, true).ok().flatten());
        (stable, beta)
    }
    pub fn download(&self, approved: ApprovedDownload) -> Result<VerifiedDownload, Error> {
        let update = approved.0;
        let bytes = self
            .transport
            .get(&update.asset.url, update.asset.size as usize)?;
        if bytes.len() as u64 != update.asset.size || sha256(&bytes) != update.asset.sha256 {
            return Err(fail("配布物の大きさまたは SHA-256 が一致しません"));
        }
        Ok(VerifiedDownload { update, bytes })
    }
}

/// stable の結果と、試験版の置き場が見つけた新しい版から、勧める版を決める（`check_channels` の規則。`E` は呼び出し側の失敗の型）。
/// stable が引けないときは、試験版が見つかったときだけそれを返し、見つからなければ stable の失敗のまま（「新しい版なし」とは答えない）。
pub fn merge_channels<E>(
    stable: Result<Option<AvailableUpdate>, E>,
    beta: Option<AvailableUpdate>,
) -> Result<Option<AvailableUpdate>, E> {
    match (stable, beta) {
        (Ok(stable), beta) => Ok(newer(stable, beta)),
        (Err(_), Some(beta)) => Ok(Some(beta)),
        (Err(error), None) => Err(error),
    }
}

/// 2 つの結果のうち版が新しい方（同じ版なら先の方）。
fn newer(
    first: Option<AvailableUpdate>,
    second: Option<AvailableUpdate>,
) -> Option<AvailableUpdate> {
    match (first, second) {
        (Some(a), Some(b)) => Some(if b.version.cmp_precedence(&a.version).is_gt() {
            b
        } else {
            a
        }),
        (a, b) => a.or(b),
    }
}

#[derive(Debug, Clone)]
pub struct AvailableUpdate {
    version: Version,
    asset: Asset,
}
impl AvailableUpdate {
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn asset(&self) -> &Asset {
        &self.asset
    }
    /// UI でこの版のダウンロードを利用者が承認した後だけ呼ぶ。
    pub fn approve_download(self) -> ApprovedDownload {
        ApprovedDownload(self)
    }
}
pub struct ApprovedDownload(AvailableUpdate);
pub struct VerifiedDownload {
    update: AvailableUpdate,
    bytes: Vec<u8>,
}
impl VerifiedDownload {
    pub fn version(&self) -> &Version {
        self.update.version()
    }
    pub fn asset(&self) -> &Asset {
        self.update.asset()
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
