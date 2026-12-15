//! 手で更新を確かめて新しい版が見つかると、今の版と並べたウィンドウが開き、更新（リリースのページを開く）か「あとで」を選べる。
//! 「Pigmentra について」で今の版を見たときも、見つけていた版のウィンドウがまた開く。起動時の確かめでは開かない。
//! 通信は、使い捨ての鍵で署名した更新情報を返す偽の口（本物の鍵・GitHub には触らない）。

use crate::common;
use ed25519_dalek::{Signer, SigningKey};
use egui_kittest::kittest::Queryable;
use pigmentra_app::state::Action;
use pigmentra_app::update::{CheckWindow, Mode, UpdateAction};
use pigmentra_update::{
    asset_name, asset_url, release_page, sha256, Asset, Envelope, Manifest, Transport, Version,
    WINDOWS_ARCHIVE,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NEW: &str = "9.9.9";

/// 新しい版 `NEW` の、使い捨ての鍵で署名した更新情報（どの URL にも同じ物を返す）。
struct Signed(Vec<u8>);
impl Transport for Signed {
    fn get(&self, _url: &str, _max_bytes: usize) -> Result<Vec<u8>, pigmentra_update::Error> {
        Ok(self.0.clone())
    }
}

fn signed_metadata(key: &SigningKey) -> Vec<u8> {
    let version = Version::parse(NEW).unwrap();
    let name = asset_name(&version, WINDOWS_ARCHIVE).unwrap();
    let manifest = Manifest {
        schema: 1,
        version: NEW.into(),
        assets: vec![Asset {
            target: WINDOWS_ARCHIVE.into(),
            url: asset_url(&version, &name),
            name,
            sha256: sha256(b"archive"),
            size: 7,
        }],
    };
    let payload = serde_json::to_string(&manifest).unwrap();
    let envelope = Envelope {
        signature: Some(hex::encode(key.sign(payload.as_bytes()).to_bytes())),
        payload,
    };
    serde_json::to_vec(&envelope).unwrap()
}

#[test]
fn a_manual_check_that_finds_a_new_version_asks_whether_to_update() {
    let mut h = common::app(1280.0, 800.0, 256);
    let key = SigningKey::from_bytes(&[42; 32]);
    let metadata = signed_metadata(&key);
    let opened = Arc::new(Mutex::new(Vec::<String>::new()));
    let staging =
        std::env::temp_dir().join(format!("pigmentra-update-offer-{}", std::process::id()));
    {
        let update = &mut h.state_mut().state.services.update;
        update.configure_for_test(
            Some(key.verifying_key().to_bytes()),
            "0.2.0",
            Some(WINDOWS_ARCHIVE),
            Mode::Page,
        );
        update.set_transport_for_test(Arc::new(move |_| {
            Box::new(Signed(metadata.clone())) as Box<dyn Transport + Send>
        }));
        let record = opened.clone();
        update.set_actions_for_test(
            Arc::new(|_| Ok(())),
            Arc::new(move |url: &str| {
                record.lock().unwrap().push(url.into());
                Ok(())
            }),
            staging,
        );
    }
    let check = |h: &mut egui_kittest::Harness<'_, pigmentra_app::PigmentraApp>,
                 action: UpdateAction| {
        h.state_mut().state.apply(Action::Update(action));
        let start = Instant::now();
        while h.state().state.services.update.is_busy() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "確かめが終わらない"
            );
            std::thread::sleep(Duration::from_millis(10));
            h.step();
        }
        h.run();
    };

    // 起動時の確かめ（初回の問いに「はい」）: 見つけても、ウィンドウは開かない（ヘルプのメニューの印だけ）。
    check(&mut h, UpdateAction::Answer(true));
    assert!(h.state().state.services.update.offer().is_some());
    assert!(!h.state().state.services.update.is_offer_open());

    // 手で確かめる: 見つけた版と今の版を並べたウィンドウが開く。
    check(&mut h, UpdateAction::Check);
    assert!(h.state().state.services.update.is_offer_open());
    assert!(h.state().state.services.update.check_window().is_none());
    h.get_by_label(&format!("Pigmentra {NEW} があります。"));

    // 「あとで」で閉じる（見つけた版は、ヘルプのメニューに残る）。
    h.get_by_label("あとで").click();
    h.run();
    assert!(!h.state().state.services.update.is_offer_open());
    assert!(h.state().state.services.update.offer().is_some());

    // 「Pigmentra について」で今の版を見ると、また開く。更新を押すと、その版のリリースのページを開いて閉じる。
    h.state_mut().state.apply(Action::About);
    h.run();
    assert!(h.state().state.services.update.is_offer_open());
    h.get_by_label(&format!("Pigmentra {NEW} のリリースを開く"))
        .click();
    h.run();
    assert!(!h.state().state.services.update.is_offer_open());
    assert_eq!(
        *opened.lock().unwrap(),
        [release_page(&Version::parse(NEW).unwrap())]
    );
}

/// 通らない通信（確かめの失敗）。
struct Offline;
impl Transport for Offline {
    fn get(&self, _url: &str, _max_bytes: usize) -> Result<Vec<u8>, pigmentra_update::Error> {
        Err(pigmentra_update::Error("offline".into()))
    }
}

/// ヘルプのメニューの項目は、どれも結果をウィンドウで答える: 手で確かめると、最新でも失敗でもウィンドウが開き、
/// 「Pigmentra について」は（新しい版を見つけていなければ）今の版のウィンドウを開く。
#[test]
fn a_manual_check_and_about_always_answer_in_a_window() {
    let mut h = common::app(1280.0, 800.0, 256);
    let key = SigningKey::from_bytes(&[42; 32]);
    let metadata = signed_metadata(&key);
    let online = Arc::new(std::sync::atomic::AtomicBool::new(true));
    {
        let update = &mut h.state_mut().state.services.update;
        // 今の版が更新情報の版と同じ（最新）
        update.configure_for_test(
            Some(key.verifying_key().to_bytes()),
            NEW,
            Some(WINDOWS_ARCHIVE),
            Mode::Page,
        );
        let online = online.clone();
        update.set_transport_for_test(Arc::new(move |_| {
            if online.load(std::sync::atomic::Ordering::Relaxed) {
                Box::new(Signed(metadata.clone())) as Box<dyn Transport + Send>
            } else {
                Box::new(Offline) as Box<dyn Transport + Send>
            }
        }));
    }
    let check = |h: &mut egui_kittest::Harness<'_, pigmentra_app::PigmentraApp>| {
        h.state_mut()
            .state
            .apply(Action::Update(UpdateAction::Check));
        h.run();
        let start = Instant::now();
        while h.state().state.services.update.is_busy() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "確かめが終わらない"
            );
            std::thread::sleep(Duration::from_millis(10));
            h.step();
        }
        h.run();
    };
    let window = |h: &egui_kittest::Harness<'_, pigmentra_app::PigmentraApp>| {
        h.state().state.services.update.check_window().cloned()
    };

    // 最新: 「最新です」のウィンドウ（文は描いた文字で、部品の名前ではないので、閉じるボタンで開いていることを見る）。
    check(&mut h);
    assert_eq!(window(&h), Some(CheckWindow::UpToDate));
    h.get_by_label("閉じる").click();
    h.run();
    assert_eq!(window(&h), None);

    // 通信できない: 失敗の理由をウィンドウに出す。
    online.store(false, std::sync::atomic::Ordering::Relaxed);
    check(&mut h);
    assert!(
        matches!(window(&h), Some(CheckWindow::Failed(_))),
        "{:?}",
        window(&h)
    );
    h.get_by_label("閉じる").click();
    h.run();
    assert_eq!(window(&h), None);

    // 「Pigmentra について」: 今の版のウィンドウ。
    h.state_mut().state.apply(Action::About);
    h.run();
    assert!(h.state().state.ui.about_open);
    h.get_by_label("閉じる").click();
    h.run();
    assert!(!h.state().state.ui.about_open);

    // 確かめている間に閉じた: 新しい版が見つかっても、後から新しい版のウィンドウで前を塞がない（ヘルプのメニューの印だけ）。
    online.store(true, std::sync::atomic::Ordering::Relaxed);
    h.state_mut().state.services.update.configure_for_test(
        Some(key.verifying_key().to_bytes()),
        "0.2.0",
        Some(WINDOWS_ARCHIVE),
        Mode::Page,
    );
    h.state_mut()
        .state
        .apply(Action::Update(UpdateAction::Check));
    assert_eq!(window(&h), Some(CheckWindow::Checking));
    h.state_mut()
        .state
        .apply(Action::Update(UpdateAction::CloseCheck));
    let start = Instant::now();
    while h.state().state.services.update.is_busy() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "確かめが終わらない"
        );
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    h.run();
    assert!(h.state().state.services.update.offer().is_some());
    assert!(!h.state().state.services.update.is_offer_open());
    assert_eq!(window(&h), None);
}
