//! 更新の通信（HTTPS の GET だけ）。`pigmentra_update::Transport` の実装で、署名・SHA-256・大きさの確かめは pigmentra-update が持つ。
//! ここは「HTTPS で取る・上限を超えたら止める・取り消せる・時間を切る」だけを守る。
//!
//! - Windows は WinHTTP（OS の証明書の保管庫・プロキシの設定・TLS を使う。新しい通信の部品を足さない）。
//! - それ以外（Linux）は `curl`（プロトコルを https に固定し、設定ファイルを読ませない）。無ければ通信できず、更新の確認が失敗として出る。
//!
//! 常に `https://` が必要。試験だけが、同じ機械の `http://127.0.0.1` を許す口（`for_loopback_test`）を使う。
//!
//! 転送（リダイレクト）: curl は 5 回までで、転送先も https だけ。WinHTTP は 5 回までに絞る設定を試み、設定できない環境では
//! OS の既定（10 回）のまま進める。https から http への転送は WinHTTP の既定が断る。どちらも、止まらない転送の連なりは失敗にする
//! （試験は同じ機械の http の相手で見る。https から http への転送を、TLS の相手で通して確かめる試験は無い）。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use pigmentra_update::{Error, Transport};

/// 通信の途中経過（別のスレッドが読む）と取消。
#[derive(Clone, Default)]
pub struct Link {
    pub cancel: Arc<AtomicBool>,
    /// 今の取得で読んだバイト数。
    pub progress: Arc<AtomicU64>,
}

impl Link {
    pub fn is_canceled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// 取り消されたときの失敗の文（呼ぶ側は `Link::is_canceled` で見分け、この文は見せない）。
const CANCELED: &str = "取り消しました";
const USER_AGENT: &str = concat!("Pigmentra/", env!("CARGO_PKG_VERSION"));
const CHUNK: usize = 64 * 1024;

pub struct HttpTransport {
    link: Link,
    loopback_http: bool,
}

impl HttpTransport {
    pub fn new(link: Link) -> HttpTransport {
        HttpTransport {
            link,
            loopback_http: false,
        }
    }

    /// 試験用: 同じ機械の `http://127.0.0.1`・`http://localhost` も許す（証明書つきの相手を用意せずに、通信の部分を動かすため）。
    #[doc(hidden)]
    pub fn for_loopback_test(link: Link) -> HttpTransport {
        HttpTransport {
            link,
            loopback_http: true,
        }
    }
}

impl Transport for HttpTransport {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, Error> {
        let url = Url::parse(url, self.loopback_http)?;
        self.link.progress.store(0, Ordering::Relaxed);
        let mut body = Body {
            bytes: Vec::new(),
            max: max_bytes,
            link: &self.link,
        };
        platform::fetch(&url, &mut body)?;
        Ok(body.bytes)
    }
}

/// 読んだ中身を貯める。上限を超えたら止め、取消を見る。
struct Body<'a> {
    bytes: Vec<u8>,
    max: usize,
    link: &'a Link,
}

impl Body<'_> {
    fn push(&mut self, chunk: &[u8]) -> Result<(), Error> {
        if self.link.is_canceled() {
            return Err(Error(CANCELED.into()));
        }
        if self.bytes.len() + chunk.len() > self.max {
            return Err(Error("大きさの上限を超えました".into()));
        }
        self.bytes.extend_from_slice(chunk);
        self.link
            .progress
            .store(self.bytes.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// 上限を超える長さを名乗る相手は、読む前に断る（Windows。curl は `--max-filesize` を使わず、読みながら止める）。
    #[cfg(windows)]
    fn announce(&self, length: u64) -> Result<(), Error> {
        if length > self.max as u64 {
            return Err(Error("大きさの上限を超えます".into()));
        }
        Ok(())
    }
}

/// 取得先の URL（検査済み）。
#[derive(Debug, PartialEq, Eq)]
#[doc(hidden)]
pub struct Url {
    text: String,
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// パスと問い合わせ（`/` から）。
    pub target: String,
}

impl Url {
    #[doc(hidden)]
    pub fn parse(text: &str, loopback_http: bool) -> Result<Url, Error> {
        let fail = |message: &str| Err(Error(message.into()));
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_graphic()) {
            return fail("URL の文字が不正です");
        }
        let (secure, rest) = if let Some(rest) = text.strip_prefix("https://") {
            (true, rest)
        } else if let (true, Some(rest)) = (loopback_http, text.strip_prefix("http://")) {
            (false, rest)
        } else {
            return fail("HTTPS が必要です");
        };
        let rest = rest.split('#').next().unwrap_or_default();
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, target) = rest.split_at(end);
        let target = if target.starts_with('/') {
            target.to_owned()
        } else {
            format!("/{target}")
        };
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => match port.parse::<u16>() {
                Ok(port) if port != 0 => (host, port),
                _ => return fail("ポートが不正です"),
            },
            None => (authority, if secure { 443 } else { 80 }),
        };
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        if !host_ok {
            return fail("ホスト名が不正です");
        }
        if !secure && host != "127.0.0.1" && host != "localhost" {
            return fail("HTTPS が必要です");
        }
        Ok(Url {
            text: text.to_owned(),
            secure,
            host: host.to_owned(),
            port,
            target,
        })
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::*;

    use super::{Body, Error, Url, CHUNK, USER_AGENT};

    /// 閉じ忘れないための包み。
    struct Handle(*mut c_void);

    impl Handle {
        fn open(raw: *mut c_void, what: &str) -> Result<Handle, Error> {
            if raw.is_null() {
                Err(Error(format!("通信を始められません（{what}）")))
            } else {
                Ok(Handle(raw))
            }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: `open` が WinHTTP から受けた有効な口で、ここでしか閉じない。
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn failed(what: &str, error: windows::core::Error) -> Error {
        Error(format!("通信に失敗しました（{what}: {error}）"))
    }

    pub fn fetch(url: &Url, body: &mut Body<'_>) -> Result<(), Error> {
        let agent = wide(USER_AGENT);
        let host = wide(&url.host);
        let target = wide(&url.target);
        // SAFETY: WinHTTP の口は `Handle` が閉じる。渡す文字列は、この関数が終わるまで生きている NUL 終端の UTF-16。
        unsafe {
            // 自動のプロキシ（Windows 8.1 以降）。使えない環境では OS の既定のプロキシへ。
            let mut raw = WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if raw.is_null() {
                raw = WinHttpOpen(
                    PCWSTR(agent.as_ptr()),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                );
            }
            let session = Handle::open(raw, "セッション")?;
            // 名前の解決・接続・送信・受信（ミリ秒）。止まったままにしない。
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 15_000)
                .map_err(|e| failed("時間切れの設定", e))?;
            let connection = Handle::open(
                WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port, 0),
                "接続",
            )?;
            let flags = if url.secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            };
            let request = Handle::open(
                WinHttpOpenRequest(
                    connection.0,
                    windows::core::w!("GET"),
                    PCWSTR(target.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    std::ptr::null(),
                    flags,
                ),
                "要求",
            )?;
            // 転送の上限を 5 回に絞り（既定は 10 回）、HTTPS から HTTP へは行かないと明示する（これは既定どおり）。
            // 設定できない環境（Wine など）では既定のまま進めるので、保証は「OS の既定の回数まで」。
            let _ = WinHttpSetOption(
                Some(request.0 as *const c_void),
                WINHTTP_OPTION_REDIRECT_POLICY,
                Some(&WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_ne_bytes()),
            );
            let _ = WinHttpSetOption(
                Some(request.0 as *const c_void),
                WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS,
                Some(&5u32.to_ne_bytes()),
            );
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| failed("送信", e))?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())
                .map_err(|e| failed("受信", e))?;

            let mut status = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut c_void),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(|e| failed("状態", e))?;
            if status != 200 {
                return Err(Error(format!("サーバーが {status} を返しました")));
            }
            // 長さを名乗る相手は、読む前に上限と照らす（名乗らない転送では、読みながら止める）。
            let mut length = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut length as *mut u32 as *mut c_void),
                &mut size,
                std::ptr::null_mut(),
            )
            .is_ok()
            {
                body.announce(u64::from(length))?;
            }
            let mut chunk = vec![0u8; CHUNK];
            loop {
                if body.link.is_canceled() {
                    return Err(Error(super::CANCELED.into()));
                }
                let mut read = 0u32;
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr() as *mut c_void,
                    chunk.len() as u32,
                    &mut read,
                )
                .map_err(|e| failed("読み込み", e))?;
                if read == 0 {
                    return Ok(());
                }
                body.push(&chunk[..read as usize])?;
            }
        }
    }
}

#[cfg(not(windows))]
#[doc(hidden)]
pub mod platform {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;

    use super::{Body, Error, Url, CHUNK, USER_AGENT};

    /// curl に渡す引数。-q: 利用者の .curlrc を読まない。転送は 5 回まで。プロトコルは https だけ（転送先も）。
    pub fn curl_args(url: &Url, limit_seconds: u32) -> Vec<String> {
        let mut args: Vec<String> = [
            "-q",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
        ]
        .map(String::from)
        .to_vec();
        args.extend([
            limit_seconds.to_string(),
            "--user-agent".into(),
            USER_AGENT.into(),
        ]);
        let more: &[&str] = if url.secure {
            &["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"]
        } else {
            // 試験用の同じ機械への http（`Url::parse` が許したときだけ）
            &[
                "--proto",
                "=http,https",
                "--proto-redir",
                "=http,https",
                "--noproxy",
                "*",
            ]
        };
        args.extend(more.iter().map(|a| (*a).to_owned()));
        args.extend(["--output", "-", "--", url.text.as_str()].map(String::from));
        args
    }

    pub fn fetch(url: &Url, body: &mut Body<'_>) -> Result<(), Error> {
        // 更新情報（小さい）は短く、大きい取得は長く待つ。
        let limit = if body.max <= 1024 * 1024 { 30 } else { 900 };
        let mut command = Command::new("curl");
        command.args(curl_args(url, limit));
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command
            .spawn()
            .map_err(|e| Error(format!("curl を起動できません（{e}）")))?;
        let mut stdout = child.stdout.take().expect("piped");
        // 読むのは別のスレッド（読み込みの待ちの間も取消を見られるように）。
        let (sender, receiver) = channel::<Vec<u8>>();
        let reader = std::thread::spawn(move || {
            let mut chunk = vec![0u8; CHUNK];
            while let Ok(read) = stdout.read(&mut chunk) {
                if read == 0 || sender.send(chunk[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut outcome = Ok(());
        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(chunk) => {
                    if let Err(e) = body.push(&chunk) {
                        outcome = Err(e);
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if body.link.is_canceled() {
                        outcome = Err(Error(super::CANCELED.into()));
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if outcome.is_err() {
            let _ = child.kill();
        }
        let status = child.wait();
        drop(receiver);
        let _ = reader.join();
        outcome?;
        match status {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(Error(format!(
                "curl が失敗しました（終了コード {}）",
                status.code().map_or("なし".to_owned(), |c| c.to_string())
            ))),
            Err(e) => Err(Error(format!("curl を待てません（{e}）"))),
        }
    }
}
