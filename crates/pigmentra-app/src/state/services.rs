//! 裏で動く仕事の状態（`AppState::services`）。egui の型を持たない（画面の状態は `UiState`）。

use crate::livelink::{LinkRequest, LinkView};

/// 裏で動く仕事の状態（保存・復旧の書き置き・Live Link・外からの操作・更新・クラッシュの報告・使っているメモリ）。
pub struct Services {
    /// .pgt の保存（裏のスレッドの仕事と進み具合。画面のスレッドは頼みと結果の受けだけ）。
    pub save: crate::project::SaveState,
    /// 復旧用の世代の書き置き（`recovery`。動かすまでは何もしない。ウィンドウの状態は `UiState::recovery_window`）。
    pub recovery: crate::recovery::RecoveryState,
    /// Live Link の様子（毎フレーム `LiveLink` から写す。状態の帯とメニューが読む）。
    pub link: LinkView,
    /// Live Link を始める・やめる頼み（`PigmentraApp` が次に当てる）。
    pub link_request: Option<LinkRequest>,
    /// 今の文書の Live Link の相手（当てた頼み・まとめた Rig との対応。保存・送り直し・書き出しの返事が読む）。
    pub link_target: Option<crate::livelink::LinkTarget>,
    /// 開いた .pgt に残っていた Live Link の相手（`livelink.json`）。`LiveLink` が次のフレームで開き直す。
    pub link_reopen: Option<pigmentra_protocol::files::Request>,
    /// Live Link で入れた元の画像のレイヤーの印（レイヤーの欄が読む。保存しない）。
    pub link_originals: crate::livelink::OriginalMarks,
    /// 外からの操作（MCP のクライアント・コマンドライン）を受けている様子（毎フレーム `McpServer` から写す。状態の帯の印が読む）。
    pub ops: crate::mcp_server::OpsView,
    /// 自動更新（公開鍵を組み込んだビルドだけで動く。聞かずに通信しない）。
    pub update: crate::update::UpdateState,
    /// 前の実行のクラッシュの報告（`crash::window`）。
    pub crash: crate::crash::window::Report,
    /// 状態の帯の右端のバージョン・ビルドと使っているメモリ。
    pub usage: crate::usage::Usage,
}

impl Default for Services {
    /// `AppState::new` の初期値。更新は組み込んだ公開鍵と実行ファイルの入れ方から作り（`UpdateState::detect`）、ほかは各型の既定。
    fn default() -> Self {
        Services {
            save: Default::default(),
            recovery: Default::default(),
            link: LinkView::default(),
            link_request: None,
            link_target: None,
            link_reopen: None,
            link_originals: Default::default(),
            ops: Default::default(),
            update: crate::update::UpdateState::detect(),
            crash: Default::default(),
            usage: crate::usage::Usage::default(),
        }
    }
}

