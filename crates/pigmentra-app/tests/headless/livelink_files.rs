//! Live Link のファイルの受け渡し（スタンドアロンの側、画面なし）: 試しのフォルダに Unity と同じ手順で頼みを置き、開く・送り直し・断り・
//! 待つ・書き出しの返事・.pgt への保存と開き直しを確かめる。FBX は pigmentra-model の試験と同じ ASCII の腕（実のデータは使わない）。
use crate::common::drive::Drive;
use crate::common::livelink::{arm_request, Exchange};
use crate::common::wait::WATCHDOG;

use std::time::{Duration, Instant};

use pigmentra_app::livelink::{LinkStatus, LiveLink};
use pigmentra_app::state::{Action, AppState};
use pigmentra_protocol::files::{Reply, ReplyKind};

/// 画面を使わずに、AppState と LiveLink を画面のフレームと同じ順（拾う・当てる → 書き出しの返事）で回す。
struct Headless {
    state: AppState,
    link: LiveLink,
    ex: Exchange,
}

impl Drive for Headless {
    fn app(&self) -> &AppState {
        &self.state
    }
    fn app_mut(&mut self) -> &mut AppState {
        &mut self.state
    }
}

impl Headless {
    fn new(tag: &str) -> Headless {
        Headless::with_state(tag, AppState::new(64, 64))
    }

    fn with_state(tag: &str, mut state: AppState) -> Headless {
        let ex = Exchange::new(tag);
        let mut link = LiveLink::new();
        link.set_folder(ex.root.clone()).unwrap();
        state.prefs_mut().settings.livelink_on_startup = true;
        let mut h = Headless { state, link, ex };
        h.frame();
        assert_eq!(h.app().link().status, LinkStatus::Accepting);
        h
    }

    fn frame(&mut self) {
        self.link.poll(&mut self.state);
        if let Some(files) = self.export_mut().take_finished() {
            self.link.exported(&mut self.state, &files);
        }
        *self.link_mut() = self.link.view(&self.state);
    }

    fn until(&mut self, what: &str, mut cond: impl FnMut(&mut Headless) -> bool) {
        let deadline = Instant::now() + WATCHDOG;
        loop {
            self.frame();
            if cond(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{what} を待ったが来ない: {}",
                self.message()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// 次の返事を待つ。
    fn reply(&mut self) -> Reply {
        let mut got = None;
        self.until("返事", |h| {
            got = h.ex.take_replies().into_iter().next();
            got.is_some()
        });
        got.unwrap()
    }

    /// 腕の頼み（id・相手の鍵）を置く。
    fn arm(&mut self, id: &str, key: &str) -> serde_json::Value {
        let fbx = self.ex.dir.join("arm.fbx");
        if !fbx.exists() {
            self.ex.write_arm("arm.fbx");
        }
        let png = self.ex.dir.join("skin.png");
        if !png.exists() {
            self.ex.write_png("skin.png", 64, [200, 100, 50, 255]);
        }
        arm_request(id, key, &fbx, &png, &self.ex.dir.join("export"))
    }
}

const KEY: &str = "GlobalObjectId_V1-2-0123-4567-0";

/// Live Link で開いて焼いた .pgt を、Unity なしで開き直す。開いた瞬間のモデルは試しの立方体で、焼いたマップは立方体と照合して古い。Live Link の
/// 頼みを当て直してモデルができたら、ベイクのウィンドウを開かなくても、画面の毎フレームの同期だけで照合し直して、位置のマップを読むノイズは位置で評価する。
#[test]
fn headless_a_reopened_live_link_project_checks_its_baked_maps_again_without_the_bake_window() {
    use pigmentra_app::bake::{BakeAction, BakeBackend};
    use pigmentra_app::fx::FxOp;
    use pigmentra_app::m2::Edit;
    use pigmentra_core::generator::{self, Kind};
    use pigmentra_core::mesh_maps::MeshMapKind;
    use pigmentra_core::FilterTarget;
    let mut h = Headless::new("check");
    h.bake_mut().backend = BakeBackend::Cpu;
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    h.bake_mut().settings.maps = vec![MeshMapKind::Position];
    h.bake_mut().settings.padding = 4;
    // 位置のマップを読むノイズ（位置の空間が既定）をマスクに持つセットを焼く
    h.act(Action::M2(Edit::NewFill));
    let layer = h.selected_layer().unwrap();
    h.act(Action::M2(Edit::AddMask(layer)));
    h.act(Action::Fx(FxOp::AddGenerator {
        target: FilterTarget::Mask,
        kind: Kind::Noise,
    }));
    let id = h.doc().filters_of(layer, FilterTarget::Mask).unwrap()[0].id();
    h.act(Action::Bake(BakeAction::Start));
    h.app_mut().wait_bake();
    h.app_mut().sync_effects();
    assert_eq!(
        h.doc().generator_fallback(layer, id).unwrap(),
        None,
        "{}",
        h.message()
    );
    let path = h.ex.dir.join("noise.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    // Unity なしで開き直す（起動した直後のアプリ: 3D ビューは試しの立方体）
    let mut open = AppState::new(64, 64);
    open.bake_mut().backend = BakeBackend::Cpu;
    open.view3d_mut().load_demo();
    let mut link = LiveLink::new();
    link.set_folder(h.ex.dir.join("unused")).unwrap();
    open.prefs_mut().settings.livelink_on_startup = false;
    open.act(Action::OpenProject(path));
    assert!(open.project().is_some(), "{}", open.message());
    let deadline = Instant::now() + WATCHDOG;
    while open.view3d().pose.session.is_none() || link.is_working() {
        link.poll(&mut open);
        assert!(Instant::now() < deadline, "{}", open.message());
        std::thread::sleep(Duration::from_millis(5));
    }
    // 開いた瞬間に立方体と照合した入力のままなので、位置のマップは古い（ノイズは UV に落ちる）
    assert!(
        matches!(
            open.doc().generator_fallback(layer, id).unwrap(),
            Some(generator::Inactive::StaleMap(_))
        ),
        "{:?}",
        open.doc().generator_fallback(layer, id)
    );
    // 毎フレームの同期だけで、モデルの入力ができて照合し直される（ウィンドウは開かない）
    assert!(open.bake().window.is_none());
    let deadline = Instant::now() + WATCHDOG;
    loop {
        open.sync_effects();
        open.release_idle_bake_input();
        if open
            .doc()
            .generator_fallback(layer, id)
            .ok()
            .flatten()
            .is_none()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "モデルを読んだのに照合し直せない: {:?}",
            open.doc().generator_fallback(layer, id)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(open.doc().inactive_effect_list().is_empty());
}

// ───────── 元の絵の PSD をレイヤーのまま ─────────
