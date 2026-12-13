//! Live Link のファイルの受け渡し（スタンドアロンの側、画面なし）: 試しのフォルダに Unity と同じ手順で頼みを置き、開く・送り直し・断り・
//! 待つ・書き出しの返事・.pgt への保存と開き直しを確かめる。FBX は pigmentra-model の試験と同じ ASCII の腕（実のデータは使わない）。
use crate::common::drive::Drive;
use crate::common::livelink::{arm_request, fbx_ascii, material_key, slash, Exchange};
use crate::common::wait::WATCHDOG;

use std::sync::Arc;
use std::time::{Duration, Instant};

use pigmentra_app::lang::Lang;
use pigmentra_app::livelink::{LinkStatus, LiveLink};
use pigmentra_app::state::{Action, AppState};
use pigmentra_app::view3d::pose;
use pigmentra_core::glam::{Quat, Vec3};
use pigmentra_core::look::LookKind;
use pigmentra_protocol::files::{Reason, Reply, ReplyKind};
use serde_json::json;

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

    /// 頼みを置き、拾って裏の仕事を始めるところまでフレームを進める（結果を入れるのは次のフレームの頭。その前に試験が文書を替える）。
    fn start_job(&mut self, request: &serde_json::Value) {
        self.ex.put(request);
        self.until("裏の仕事の開始", |h| {
            !h.ex.folder().claimed_files().unwrap().is_empty()
        });
        assert!(self.link.is_working());
    }

    /// 何も起きないことを見るために、受け付けの間隔より長くフレームを進める。
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_millis(800);
        while Instant::now() < until {
            self.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn session_rig(&self) -> Arc<pigmentra_core::skin::Rig> {
        self.state
            .view3d()
            .pose
            .session
            .as_ref()
            .unwrap()
            .rig
            .clone()
    }

    fn bone(&self, name: &str) -> usize {
        self.session_rig()
            .bones()
            .iter()
            .position(|b| b.name == name)
            .unwrap()
    }

    fn pose(&self) -> pigmentra_core::skin::Pose {
        self.state
            .view3d()
            .pose
            .session
            .as_ref()
            .unwrap()
            .pose()
            .clone()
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

#[test]
fn headless_a_request_opens_the_fbx_with_its_pose_sets_by_material_and_originals() {
    let mut h = Headless::new("open");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(reply.request, "r1");
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    assert!(
        h.ex.folder().claimed_files().unwrap().is_empty(),
        "当てた頼みは消す"
    );
    // モデル: 相手の鍵とマテリアル（Unity のマテリアルの鍵ごと）。3D ビューはまとめた Rig のポーズのセッション
    let model = h.model().clone().unwrap();
    assert_eq!(model.link_key(), Some(KEY));
    assert_eq!(model.name, "Arm");
    assert_eq!(model.materials.len(), 2);
    let rig = h.session_rig();
    assert_eq!(rig.meshes().len(), 2, "腕と帽子");
    assert_eq!(
        h.view3d().full_model().unwrap().triangle_count(),
        rig.triangle_count()
    );
    // セット: マテリアルの鍵ごとに 1 つ（何も触っていない最初のセットは Skin に付く）
    assert_eq!(h.sets().len(), 2);
    let names: Vec<&str> = h.sets().iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.contains(&"Skin") && names.contains(&"Cloth"),
        "{names:?}"
    );
    for (i, set) in h.sets().iter().enumerate() {
        let m = *set.bound.first().expect("付いている") as usize;
        let expect = material_key(m as u32 + 1);
        let guid = &expect["guid:".len()..expect.len() - "/fileid:2100000".len()];
        assert!(
            matches!(&set.materials[0], pigmentra_io::MaterialRef::Material { asset: Some(a), .. } if a.guid == guid && a.file_id == 2_100_000),
            "{:?}",
            set.materials[0]
        );
        // 元の絵: 一番下のレイヤー「元の絵」（Skin は PNG の色、Cloth は絵が無いので白）
        let doc = h.app().set_doc(i);
        let bottom = &doc.layers()[0];
        assert_eq!(bottom.name(), "元の絵");
        let mut px = [0u8; 4];
        doc.composite_into(
            pigmentra_core::Channel::Color,
            pigmentra_core::Rect::new(0, 0, 1, 1),
            &mut px,
            pigmentra_core::RowOrder::BottomUp,
        )
        .unwrap();
        if set.name == "Skin" {
            assert_eq!(px, [200, 100, 50, 255]);
            assert_eq!(
                doc.width(),
                256,
                "最初のセットは元の絵の大きさで作り直す（256 に丸める）"
            );
            // lilToon の値は受けた見た目
            let r = doc.received_look().expect("受けた見た目");
            assert_eq!(r.look.kind, LookKind::LilToon);
            assert_eq!(r.look.float("_Cutoff", 0.5), 0.25);
            assert_eq!(r.look.render_queue, Some(2450));
        } else {
            assert_eq!(px, [255, 255, 255, 255]);
            assert!(
                doc.received_look().is_none(),
                "名前が似ているだけのシェーダーは lilToon にしない"
            );
        }
    }
    // ポーズ: Lower の骨の値と、BlendShape の重み
    let pose = h.pose();
    let lower = h.bone("Lower");
    assert!(
        pose.locals[lower]
            .rotation
            .dot(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4))
            .abs()
            > 0.9999
    );
    let arm = rig
        .meshes()
        .iter()
        .position(|m| m.mesh.name == "ArmMesh")
        .unwrap();
    let thick = rig.meshes()[arm]
        .blend_shapes
        .iter()
        .position(|s| s.name == "Thick")
        .unwrap();
    assert_eq!(pose.blend_weights[arm][thick], 50.0);
    assert!(
        !h.view3d().pose.session.as_ref().unwrap().can_undo(),
        "初めのポーズは取り消しの段にしない"
    );
    // 入口の様子: 相手の名前と、Unity が送れなかった物
    assert_eq!(h.app().link().target.as_deref(), Some("Arm"));
    assert!(h
        .state
        .link()
        .problems
        .iter()
        .any(|p| p.path == "Accessory"));
    assert!(!h.modified(), "開いただけでは変更なし");
}

#[test]
fn headless_a_resend_updates_the_pose_without_reading_the_fbx_again() {
    let mut h = Headless::new("resend");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let rig = h.session_rig();
    let sets = h.sets().len();
    // ポーズと BlendShape だけを変えた送り直し: 同じ Rig のまま、ポーズが変わる（手で動かした分も上書き）
    let mut again = request.clone();
    again["id"] = "r2".into();
    again["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.0, 1.0]);
    again["renderers"][0]["blend_shapes"]["Thick"] = 10.0.into();
    h.ex.put(&again);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened);
    assert!(
        Arc::ptr_eq(&rig, &h.session_rig()),
        "FBX も Rig も組み直さない"
    );
    let pose = h.pose();
    assert_eq!(pose.locals[h.bone("Lower")].rotation, Quat::IDENTITY);
    assert!(pose.blend_weights.iter().flatten().any(|w| *w == 10.0));
    assert_eq!(h.sets().len(), sets, "セットは増えない");
    assert!(h.modified(), "送り直したポーズは保存する変更");
    // FBX のファイルを壊しても、道と guid が同じなら読み直さない（表示の入切が変わって Rig は組み直す）
    std::fs::write(h.ex.dir.join("arm.fbx"), b"broken").unwrap();
    let mut hide = again.clone();
    hide["id"] = "r3".into();
    hide["renderers"][1]["enabled"] = false.into();
    h.ex.put(&hide);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    let shown = h.session_rig();
    assert!(!Arc::ptr_eq(&rig, &shown));
    assert_eq!(shown.meshes().len(), 1, "帽子を入れない");
    // guid が変われば読み直す（壊れた FBX は読めない）
    let mut other = hide.clone();
    other["id"] = "r4".into();
    other["models"][0]["guid"] = "ffffffffffffffffffffffffffffffff".into();
    h.ex.put(&other);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert_eq!(
        reply.problems[0].known_reason(),
        Some(Reason::FbxUnreadable)
    );
}

#[test]
fn headless_another_target_with_unsaved_changes_asks_before_opening() {
    let mut h = Headless::new("other");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    h.set_modified(true);
    let mut other = request.clone();
    other["id"] = "r2".into();
    other["target"]["key"] = "GlobalObjectId_V1-2-9999-1-0".into();
    other["target"]["name"] = "Other".into();
    h.ex.put(&other);
    h.until("聞く", |h| h.link.wants_discard());
    // 捨てない: 開かずに断る
    h.link.answer_discard(false);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert_eq!(reply.problems[0].known_reason(), Some(Reason::Declined));
    assert_eq!(h.model().as_ref().unwrap().link_key(), Some(KEY));
    // 捨てる: 新しいプロジェクトに開く
    let mut third = other.clone();
    third["id"] = "r3".into();
    h.ex.put(&third);
    h.until("聞く", |h| h.link.wants_discard());
    h.link.answer_discard(true);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    assert_eq!(
        h.model().as_ref().unwrap().link_key(),
        Some("GlobalObjectId_V1-2-9999-1-0")
    );
    assert!(!h.modified());
    assert_eq!(h.app().link().target.as_deref(), Some("Other"));
}

#[test]
fn headless_exporting_the_target_writes_an_exported_reply() {
    let mut h = Headless::new("export");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let dir = h.app().link_export_dir().expect("Unity が知らせた置き場");
    assert_eq!(slash(&dir), slash(&h.ex.dir.join("export")));
    std::fs::create_dir_all(&dir).unwrap();
    // 書き出しのウィンドウの書き出す先の既定は、Unity が知らせた置き場
    use pigmentra_app::export::{ExportAction, ExportForm};
    h.act(Action::Export(ExportAction::OpenWindow));
    h.state
        .act(Action::Export(ExportAction::SetForm(ExportForm::LilToon)));
    assert_eq!(h.app().export_destination(), Some(dir.clone()));
    h.act(Action::Export(ExportAction::Run));
    assert!(h.export().is_exporting(), "{}", h.message());
    h.app_mut().wait_export();
    h.frame();
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Exported, "{}", h.message());
    assert_eq!(reply.request, "r1");
    // 使っているチャンネルは Color だけ: セットごとの Main の PNG が _MainTex に当たる
    assert_eq!(reply.files.len(), 2, "{:?}", reply.files);
    for f in &reply.files {
        assert_eq!(f.property, "_MainTex");
        assert!(f.srgb && !f.normal_map);
        assert!(std::path::Path::new(&f.path).is_file(), "{}", f.path);
        assert!([material_key(1), material_key(2)].contains(&f.material));
    }
    // 利用者が置き場を選び直したら、そちらが既定
    let chosen = h.ex.dir.join("elsewhere");
    h.act(Action::Export(ExportAction::OpenWindow));
    h.state
        .act(Action::Export(ExportAction::Destination(chosen.clone())));
    assert_eq!(h.app().link_export_dir(), Some(chosen.clone()));
    assert_eq!(h.app().export_destination(), Some(chosen));
}

#[test]
fn headless_a_set_with_two_materials_answers_the_same_image_for_each_of_them() {
    let mut h = Headless::new("export-multi");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    assert_eq!(h.sets().len(), 2);
    // 2 つ目のマテリアルを 1 つ目のセットへ移し、2 つ目のセットを外す
    let key = h.sets().get(1).unwrap().materials[0].clone();
    h.app_mut()
        .sets_mut()
        .get_mut(0)
        .unwrap()
        .materials
        .push(key);
    let uid = h.sets().get(1).unwrap().uid;
    h.app_mut().remove_sets(&[uid]).unwrap();
    h.app_mut().bind_model_only();
    assert_eq!(h.sets().get(0).unwrap().bound, [0, 1]);
    // 送り直しても、組のマテリアルに新しいセットを作らない
    let again = h.arm("r2", KEY);
    h.ex.put(&again);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(h.sets().len(), 1, "マテリアルを持つセットを組から探す");
    assert_eq!(h.sets().get(0).unwrap().bound, [0, 1]);
    let dir = h.app().link_export_dir().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    h.state.act(Action::Export(
        pigmentra_app::export::ExportAction::TemplateTo {
            id: "liltoon".into(),
            dir,
            sets: None,
        },
    ));
    h.app_mut().wait_export();
    h.frame();
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Exported, "{}", h.message());
    let main: Vec<_> = reply
        .files
        .iter()
        .filter(|f| f.property == "_MainTex")
        .collect();
    assert_eq!(main.len(), 2, "組のマテリアルごと: {:?}", reply.files);
    assert_eq!(main[0].path, main[1].path, "同じ画像");
    assert_eq!(main[0].material, material_key(1));
    assert_eq!(main[1].material, material_key(2));
}

#[test]
fn headless_scene_materials_and_submeshes_without_a_material_get_their_own_sets() {
    let mut h = Headless::new("keys");
    let mut request = h.arm("r1", KEY);
    // Skin はシーンの中のマテリアル（object:）、帽子はマテリアルの無いサブメッシュ（none）
    let scene = "object:GlobalObjectId_V1-2-0123-4567-0-77";
    request["materials"][0]["key"] = scene.into();
    request["materials"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "key": "none" }));
    request["renderers"][1]["materials"] = json!([2]);
    h.ex.put(&request);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(h.sets().len(), 3, "マテリアルの鍵ごと");
    let refs: Vec<&pigmentra_io::MaterialRef> = h.sets().iter().map(|s| &s.materials[0]).collect();
    assert!(refs.iter().any(
        |m| matches!(m, pigmentra_io::MaterialRef::Material { name, asset: None } if name == "Skin")
    ));
    assert!(
        refs.contains(&&pigmentra_io::MaterialRef::Unassigned),
        "none はマテリアルなしの組: {refs:?}"
    );
    // 書き出し: マテリアルの無い組の絵は返さない
    let dir = h.app().link_export_dir().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    h.state.act(Action::Export(
        pigmentra_app::export::ExportAction::TemplateTo {
            id: "liltoon".into(),
            dir,
            sets: None,
        },
    ));
    h.app_mut().wait_export();
    h.frame();
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Exported, "{}", h.message());
    let keys: Vec<&str> = reply.files.iter().map(|f| f.material.as_str()).collect();
    assert!(keys.contains(&scene), "{keys:?}");
    assert!(!keys.contains(&"none"), "{keys:?}");
}

#[test]
fn headless_broken_large_and_unknown_requests_are_refused_with_the_reason() {
    let mut h = Headless::new("refuse");
    h.ex.put_bytes("broken.json", b"{ not json");
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert_eq!(
        reply.request, "broken",
        "読めない頼みはファイルの名前で返す"
    );
    assert_eq!(
        reply.problems[0].known_reason(),
        Some(Reason::FormatUnknown)
    );
    let mut newer = h.arm("r2", KEY);
    newer["format"] = 2.into();
    h.ex.put(&newer);
    let reply = h.reply();
    assert_eq!(
        reply.problems[0].known_reason(),
        Some(Reason::FormatUnknown)
    );
    let mut large = h.arm("r3", KEY);
    let b = large["bones"][0].clone();
    large["bones"] = serde_json::Value::Array(vec![b; pigmentra_protocol::files::MAX_BONES + 1]);
    h.ex.put(&large);
    let reply = h.reply();
    assert_eq!(reply.problems[0].known_reason(), Some(Reason::TooLarge));
    // 軸を焼いた取り込みは合わせられない（使えるレンダラーが無いので断る）
    let mut baked = h.arm("r4", KEY);
    baked["models"][0]["import"]["bake_axis_conversion"] = true.into();
    h.ex.put(&baked);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert!(reply
        .problems
        .iter()
        .all(|p| p.known_reason() == Some(Reason::UnsupportedImport)));
    assert!(h.model().is_none(), "何も開かない");
    assert!(h.ex.folder().claimed_files().unwrap().is_empty());
}

#[test]
fn headless_a_request_that_comes_while_drawing_is_applied_after_the_stroke() {
    let mut h = Headless::new("stroke");
    let id = h.selected_layer().unwrap();
    let stroke = h.app_mut().begin_paint_stroke(id, false).unwrap();
    assert!(h.app().is_stroking());
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    h.settle();
    assert!(
        h.ex.take_replies().is_empty(),
        "描いている間は当てない（断らない）"
    );
    assert!(h.model().is_none());
    assert_eq!(
        h.ex.folder().claimed_files().unwrap().len(),
        1,
        "待つ間は claimed に置いたまま"
    );
    h.doc_mut().cancel_stroke(stroke);
    h.canvas_mut().stroke = None;
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    assert!(h.model().is_some());
}

#[test]
fn headless_saving_and_reopening_gives_the_same_model_and_pose_without_unity() {
    let mut h = Headless::new("pgt");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    // 手で骨を動かしてから保存する（今のポーズが残る）
    let mut pose = h.pose();
    let upper = h.bone("Upper");
    pose.locals[upper].translation = Vec3::new(0.0, 1.5, 0.0);
    pigmentra_app::view3d::pose::set_pose(h.view3d_mut(), pose.clone()).unwrap();
    let path = h.ex.dir.join("arm.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    let project = pigmentra_io::Project::open(&path, &pigmentra_io::Limits::unbounded()).unwrap();
    let stored = project.livelink().unwrap().expect("livelink.json");
    let text = String::from_utf8(stored).unwrap();
    assert!(
        text.contains(KEY) && !text.contains("_Cutoff"),
        "値は look.json に"
    );
    assert!(
        text.contains("_lilToonVersion"),
        "lilToon の印の値は残す（開き直したときスロットの絵を読むか決める）"
    );
    let triangles = h.view3d().full_model().unwrap().triangle_count();
    // Unity なし（受け付けていない）で開き直す
    let mut open = AppState::new(64, 64);
    let mut link = LiveLink::new();
    link.set_folder(h.ex.dir.join("unused")).unwrap();
    open.prefs_mut().settings.livelink_on_startup = false;
    open.act(Action::OpenProject(path.clone()));
    assert!(open.project().is_some(), "{}", open.message());
    let deadline = Instant::now() + WATCHDOG;
    while open.view3d().pose.session.is_none() || link.is_working() {
        link.poll(&mut open);
        assert!(Instant::now() < deadline, "{}", open.message());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(open.model().as_ref().unwrap().link_key(), Some(KEY));
    assert_eq!(
        open.view3d().full_model().unwrap().triangle_count(),
        triangles
    );
    let again = open.view3d().pose.session.as_ref().unwrap().pose().clone();
    for (a, b) in again.locals.iter().zip(&pose.locals) {
        assert!((a.translation - b.translation).length() < 1e-5);
        assert!(a.rotation.dot(b.rotation).abs() > 0.99999);
    }
    assert_eq!(again.blend_weights, pose.blend_weights);
    assert_eq!(open.sets().len(), 2, "セットは増やさない");
    assert!(open.sets().iter().all(|s| !s.bound.is_empty()));
    assert!(!open.modified());
    assert!(
        !h.ex.dir.join("unused").exists(),
        "受け付けていなければフォルダも作らない"
    );
}

/// 配布用に保存: Live Link で開いたモデルの記録（livelink.json。FBX と絵のファイルの絶対の場所・Unity のプロジェクトの場所・書き出しの置き場を持つ）は、
/// 「モデルの参照」を除く選びなら写しに入らず、残す選びなら入る。ウィンドウの一覧にも記録の名前が出る。開いている文書とファイルは変わらない。
#[test]
fn headless_the_copy_for_distribution_drops_the_live_link_record_with_the_model_reference() {
    use pigmentra_app::distribute::DistributeAction;
    use pigmentra_io::Removal;
    let mut h = Headless::new("dist");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let path = h.ex.dir.join("arm.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    let saved = std::fs::read(&path).unwrap();
    let project = pigmentra_io::Project::open(&path, &pigmentra_io::Limits::unbounded()).unwrap();
    let record = project.livelink().unwrap().expect("livelink.json");
    // 記録は、作った人の場所（FBX・書き出しの置き場）を持っている
    let dir_text = h.ex.dir.to_string_lossy().replace('\\', "/");
    assert!(
        String::from_utf8(record.clone())
            .unwrap()
            .contains(&dir_text),
        "記録に場所が入る"
    );
    let s = &mut h.state;
    s.act(Action::Distribute(DistributeAction::Start));
    s.wait_distribute();
    let window = s.distribute().window().expect("ウィンドウがある");
    let found = window
        .inventory()
        .get(Removal::ModelReference)
        .expect("モデルの参照の種類が当たる");
    assert!(
        found.names.iter().any(|n| n == "livelink.json"),
        "{:?}",
        found.names
    );
    // 既定は全部除く: 記録も、その中の場所も写しに無い
    let dest = h.ex.dir.join("arm-dist.pgt");
    *s.dialog_request_mut() = None;
    s.act(Action::Distribute(DistributeAction::Save(dest.clone())));
    s.wait_distribute();
    assert!(
        s.message().starts_with("配布用に保存しました"),
        "{}",
        s.message()
    );
    let copy = pigmentra_io::Project::open(&dest, &pigmentra_io::Limits::unbounded()).unwrap();
    assert_eq!(copy.livelink().unwrap(), None);
    assert!(copy.unknown_entries().is_empty());
    let all = std::fs::read(&dest).unwrap();
    let archive = pigmentra_io::Archive::read(&all).unwrap();
    for (name, blob) in archive.entries() {
        assert!(
            !String::from_utf8_lossy(blob).contains(&dir_text),
            "{name} に場所が残る"
        );
    }
    // 開いているファイルは変わらない
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    // 残す選び: 記録はバイト列のまま写しに入る
    s.act(Action::Distribute(DistributeAction::Start));
    s.wait_distribute();
    s.act(Action::Distribute(DistributeAction::Toggle(
        Removal::ModelReference,
    )));
    let kept = h.ex.dir.join("arm-kept.pgt");
    *s.dialog_request_mut() = None;
    s.act(Action::Distribute(DistributeAction::Save(kept.clone())));
    s.wait_distribute();
    let copy = pigmentra_io::Project::open(&kept, &pigmentra_io::Limits::unbounded()).unwrap();
    assert_eq!(copy.livelink().unwrap().as_deref(), Some(&record[..]));
}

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

#[test]
fn headless_two_fbx_files_make_one_model_and_a_collapsed_root_is_followed() {
    let mut h = Headless::new("two");
    let request = h.arm("r1", KEY);
    // 2 つ目の FBX: Armature だけが根の子（Unity は既定でこれをプレハブの根に畳む）。帽子の道は Armature を除いた道になる
    let mut single = fbx_ascii::arm_scene();
    single.nodes[3].parent = Some(0);
    let second = h.ex.write_scene("single.fbx", &single);
    let mut req = request.clone();
    req["models"].as_array_mut().unwrap().push(
        json!({ "id": 7, "fbx": slash(&second), "guid": "abababababababababababababababab",
                      "import": { "global_scale": 2.0 } }),
    );
    req["renderers"].as_array_mut().unwrap().push(json!({
        "path": "Second/Hat", "model": 7, "node": "Upper/Lower/Hat", "materials": [1]
    }));
    req["renderers"].as_array_mut().unwrap().push(json!({
        "path": "Second/ArmMesh", "model": 7, "node": "ArmMesh", "materials": [0, 1]
    }));
    req["bones"].as_array_mut().unwrap().push(json!({
        "model": 7, "node": "Upper", "local": { "t": [0.0, 3.0, 0.0], "r": [0.0, 0.0, 0.0, 1.0], "s": [1.0, 1.0, 1.0] }
    }));
    h.ex.put(&req);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    let rig = h.session_rig();
    assert_eq!(rig.meshes().len(), 4);
    let roots: Vec<&str> = rig.roots().map(|r| rig.bones()[r].name.as_str()).collect();
    assert_eq!(
        roots,
        ["0:arm", "7:single"],
        "根の名前は FBX の番号で分ける"
    );
    // 2 つ目の Upper は、FBX の倍率 2 の Unity の値（y = 3）
    let pose = h.pose();
    let uppers: Vec<usize> = rig
        .bones()
        .iter()
        .enumerate()
        .filter(|(_, b)| b.name == "Upper")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(uppers.len(), 2);
    assert_eq!(pose.locals[uppers[1]].translation, Vec3::new(0.0, 3.0, 0.0));
    assert_eq!(
        rig.bones()[uppers[1]].rest.translation,
        Vec3::new(0.0, 2.0, 0.0),
        "休みの値も倍率 2"
    );
    // 同じマテリアル（Unity のマテリアルの鍵）は同じセット
    assert_eq!(h.sets().len(), 2);
    // preserve_hierarchy なら畳まない: Armature を含む道でないと見つからない
    let mut kept = req.clone();
    kept["id"] = "r2".into();
    kept["models"][1]["import"]["preserve_hierarchy"] = true.into();
    h.ex.put(&kept);
    let reply = h.reply();
    assert!(reply
        .problems
        .iter()
        .any(|p| p.path == "Second/Hat" && p.known_reason() == Some(Reason::BoneNotFound)));
}

#[test]
fn headless_presence_is_written_while_accepting_and_removed_when_turned_off() {
    let mut h = Headless::new("presence");
    let folder = h.ex.folder();
    let p = folder.read_presence().unwrap().expect("起きている印");
    assert_eq!(p.app, "Pigmentra");
    assert_eq!(p.pid, std::process::id());
    h.act(Action::ToggleLiveLink);
    let request = h.link_request_mut().take().unwrap();
    h.link.request(request, &mut h.state);
    h.frame();
    assert_eq!(h.app().link().status, LinkStatus::Off);
    assert!(!h.prefs().settings.livelink_on_startup);
    assert_eq!(folder.read_presence().unwrap(), None);
    // 受けていない間に置いた頼みは拾わない
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    h.settle();
    assert_eq!(folder.waiting().unwrap().len(), 1);
}

/// 裏の仕事が走っている間に利用者が新規・.pgt を開くと、結果は新しい文書に入れず、`declined` で断る（前は Rig の結果が開いた文書へ
/// 入り、絵だけの送り直しの結果はセッションが無くて落ちた）。
#[test]
fn headless_a_job_that_is_running_when_the_project_is_replaced_is_declined_and_enters_nothing() {
    let mut h = Headless::new("replaced");
    let other = h.ex.dir.join("other.pgt");
    let mut theirs = AppState::new(64, 64);
    theirs.act(Action::SaveProjectAs(other.clone()));
    assert!(
        theirs.message().starts_with("保存しました"),
        "{}",
        theirs.message()
    );
    let request = h.arm("r1", KEY);
    // Rig を組み直す仕事（初めて開く）: 新規にする
    h.start_job(&request);
    h.act(Action::NewProject);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert_eq!(reply.problems[0].known_reason(), Some(Reason::Declined));
    h.settle();
    assert!(h.model().is_none(), "新しい文書に Unity のモデルを入れない");
    assert!(h.view3d().pose.session.is_none());
    assert!(h.link_target().is_none() && h.app().link().target.is_none());
    assert_eq!(h.sets().len(), 1);
    assert!(h.ex.folder().claimed_files().unwrap().is_empty());
    assert!(!h.link.is_working());
    // 同じ: .pgt を開く
    let mut again = request.clone();
    again["id"] = "r2".into();
    h.start_job(&again);
    h.act(Action::OpenProject(other.clone()));
    assert!(h.project().is_some(), "{}", h.message());
    let reply = h.reply();
    assert_eq!(reply.problems[0].known_reason(), Some(Reason::Declined));
    h.settle();
    assert!(h.model().is_none() && h.view3d().pose.session.is_none());
    assert!(h.project().is_some(), "開いた .pgt のまま");
    assert_eq!(h.sets().len(), 1);
    // 絵だけを読む仕事（送り直し。Rig はそのまま）: 開いたあとで、同じ相手の送り直しを走らせている間に新規にする
    let mut third = request.clone();
    third["id"] = "r3".into();
    h.ex.put(&third);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let mut resend = request.clone();
    resend["id"] = "r4".into();
    resend["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.0, 1.0]);
    h.start_job(&resend);
    h.act(Action::NewProject);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Refused);
    assert_eq!(reply.problems[0].known_reason(), Some(Reason::Declined));
    h.settle();
    assert!(h.model().is_none() && h.view3d().pose.session.is_none());
    assert!(h.link_target().is_none());
}

/// 受け付けを切ると、まだ当てていない頼み（待っている物・走っている仕事）は、取り消して `declined` を返す。.pgt の開き直しは Unity を使わないので影響しない。
#[test]
fn headless_turning_acceptance_off_declines_the_requests_that_are_not_applied_yet() {
    let mut h = Headless::new("off");
    let request = h.arm("r1", KEY);
    h.start_job(&request);
    // 描いている間は、走っている仕事も結果を入れずに待つ（2 つ目の頼みも、拾われて待つ）
    let id = h.selected_layer().unwrap();
    let stroke = h.app_mut().begin_paint_stroke(id, false).unwrap();
    let mut waiting = request.clone();
    waiting["id"] = "r2".into();
    h.ex.put(&waiting);
    h.until("2 つ目の頼みを拾う", |h| {
        h.ex.folder().claimed_files().unwrap().len() == 2
    });
    h.act(Action::ToggleLiveLink);
    let request = h.link_request_mut().take().unwrap();
    h.link.request(request, &mut h.state);
    h.frame();
    assert_eq!(h.app().link().status, LinkStatus::Off);
    let mut replies = h.ex.take_replies();
    replies.sort_by(|a, b| a.request.cmp(&b.request));
    let kinds: Vec<(&str, ReplyKind)> = replies
        .iter()
        .map(|r| (r.request.as_str(), r.kind))
        .collect();
    assert_eq!(
        kinds,
        [("r1", ReplyKind::Refused), ("r2", ReplyKind::Refused)]
    );
    assert!(replies
        .iter()
        .all(|r| r.problems[0].known_reason() == Some(Reason::Declined)));
    h.doc_mut().cancel_stroke(stroke);
    h.canvas_mut().stroke = None;
    h.settle();
    assert!(h.model().is_none(), "切ったあとに当てない");
    assert!(!h.link.is_working());
    assert!(h.ex.folder().claimed_files().unwrap().is_empty());
}

/// 保存の途中に来た頼みは、断らずに待ち、保存が終わってから当てる。
#[test]
fn headless_a_request_that_comes_while_saving_is_applied_after_the_save() {
    let mut h = Headless::new("saving");
    h.save_mut().background = true;
    let hold = h.save_mut().hold_next();
    h.state
        .act(Action::SaveProjectAs(h.ex.dir.join("while.pgt")));
    assert!(h.app().is_saving());
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    h.settle();
    assert!(
        h.ex.take_replies().is_empty(),
        "保存の間は当てない（断らない）"
    );
    assert!(h.model().is_none());
    assert_eq!(
        h.ex.folder().claimed_files().unwrap().len(),
        1,
        "待つ間は claimed に置いたまま"
    );
    hold.release();
    h.app_mut().wait_save();
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert!(h.model().is_some());
}

/// 裏の仕事が走っている間に描き始めたら、仕事が終わっても、ストロークが終わるまで入れない。
#[test]
fn headless_a_finished_job_waits_for_the_stroke_that_began_while_it_ran() {
    let mut h = Headless::new("stroke-job");
    let request = h.arm("r1", KEY);
    h.start_job(&request);
    let id = h.selected_layer().unwrap();
    let stroke = h.app_mut().begin_paint_stroke(id, false).unwrap();
    h.settle();
    assert!(h.ex.take_replies().is_empty(), "描いている間は入れない");
    assert!(h.model().is_none());
    assert!(h.link.is_working(), "仕事は結果を持ったまま待つ");
    h.doc_mut().cancel_stroke(stroke);
    h.canvas_mut().stroke = None;
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert!(h.model().is_some());
}

/// 送り直しのポーズは 1 つの取り消しの段で、手で動かしたポーズへ戻せる（Rig を組み直す送り直しでも）。
#[test]
fn headless_a_resend_is_one_undo_step_that_brings_back_the_hand_made_pose() {
    let mut h = Headless::new("undo");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let mut moved = h.pose();
    let upper = h.bone("Upper");
    moved.locals[upper].translation = Vec3::new(0.0, 1.5, 0.0);
    pose::set_pose(h.view3d_mut(), moved.clone()).unwrap();
    let steps = h.view3d().pose.session.as_ref().unwrap().undo_len();
    // 絵だけを読む送り直し: 手で動かした分は上書きされるが、1 つの段で戻る
    let mut again = request.clone();
    again["id"] = "r2".into();
    again["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.0, 1.0]);
    h.ex.put(&again);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    assert_ne!(h.pose(), moved);
    assert_eq!(
        h.view3d().pose.session.as_ref().unwrap().undo_len(),
        steps + 1
    );
    assert!(pose::undo(h.view3d_mut()).unwrap());
    assert_eq!(h.pose(), moved);
    // Rig を組み直す送り直し（表示の入切）: 新しいセッションでも、前のポーズへ 1 つの段で戻る
    let mut hide = again.clone();
    hide["id"] = "r3".into();
    hide["renderers"][1]["enabled"] = false.into();
    h.ex.put(&hide);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(h.session_rig().meshes().len(), 1, "帽子を入れない");
    assert!(
        h.message().contains("更新しました"),
        "初めて開いたのではなく送り直し: {}",
        h.message()
    );
    assert_eq!(h.view3d().pose.session.as_ref().unwrap().undo_len(), 1);
    assert!(pose::undo(h.view3d_mut()).unwrap());
    assert_eq!(h.pose().locals, moved.locals, "手で動かした骨の値");
}

/// 保存した文書へ、表示の入切だけが変わる送り直しが来たら「変更あり」になり、保存すると `livelink.json` に入る。
#[test]
fn headless_a_resend_that_rebuilds_the_rig_marks_the_saved_project_modified() {
    let mut h = Headless::new("rebuilt-modified");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let path = h.ex.dir.join("hide.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(!h.modified(), "{}", h.message());
    let mut hide = request.clone();
    hide["id"] = "r2".into();
    hide["renderers"][1]["enabled"] = false.into();
    h.ex.put(&hide);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert!(h.modified(), "入切は保存する変更");
    h.act(Action::SaveProject);
    let project = pigmentra_io::Project::open(&path, &pigmentra_io::Limits::unbounded()).unwrap();
    let text = String::from_utf8(project.livelink().unwrap().unwrap()).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["renderers"][1]["enabled"], false);
}

/// .pgt から開き直すとき、元の絵のファイルが動いていても、使わない絵を読んで「合わない物」にしない。
#[test]
fn headless_reopening_does_not_read_the_original_pictures() {
    let mut h = Headless::new("reopen-originals");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let path = h.ex.dir.join("moved.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    std::fs::remove_file(h.ex.dir.join("skin.png")).unwrap();
    let mut open = AppState::new(64, 64);
    let mut link = LiveLink::new();
    link.set_folder(h.ex.dir.join("unused")).unwrap();
    open.prefs_mut().settings.livelink_on_startup = false;
    open.act(Action::OpenProject(path));
    let deadline = Instant::now() + WATCHDOG;
    while open.view3d().pose.session.is_none() || link.is_working() {
        link.poll(&mut open);
        assert!(Instant::now() < deadline, "{}", open.message());
        std::thread::sleep(Duration::from_millis(5));
    }
    link.poll(&mut open);
    let view = link.view(&open);
    assert!(
        !view
            .problems
            .iter()
            .any(|p| p.known_reason() == Some(Reason::TextureUnreadable)),
        "{:?}",
        view.problems
    );
    assert!(!open.message().contains("元の絵"), "{}", open.message());
    assert_eq!(open.sets().len(), 2);
}

/// 新しい文書（何も触っていない）のウィンドウから Live Link のモデルを開くと、前のモデルのファイルの参照は残らない。
#[test]
fn headless_opening_into_a_pristine_document_drops_the_previous_model_file() {
    let mut h = Headless::new("model-file");
    h.np_mut().model_file = Some(h.ex.dir.join("previous.fbx"));
    assert!(h.app().is_pristine());
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(h.np().model_file, None, "前の FBX を指さない");
    let path = h.ex.dir.join("mf.pgt");
    h.act(Action::SaveProjectAs(path.clone()));
    let project = pigmentra_io::Project::open(&path, &pigmentra_io::Limits::unbounded()).unwrap();
    assert!(project.pose().unwrap().is_none(), "pose.json は書かない");
    assert!(project.livelink().unwrap().is_some());
}

/// 道で指せない骨（畳んだ FBX の根の骨）を動かして保存すると、livelink.json には書けないので、保存の知らせに出す。
#[test]
fn headless_saving_names_the_bones_that_cannot_be_kept() {
    let mut h = Headless::new("unsaved-bones");
    let mut request = h.arm("r1", KEY);
    // Armature だけが根の子の FBX（Unity が Armature をプレハブの根に畳む）。根の骨は Unity の根の外
    let mut single = fbx_ascii::arm_scene();
    single.nodes[3].parent = Some(0);
    let fbx = h.ex.write_scene("single.fbx", &single);
    request["models"][0]["fbx"] = slash(&fbx).into();
    request["renderers"][1]["node"] = "Upper/Lower/Hat".into();
    request["bones"][0]["node"] = "Upper/Lower".into();
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert!(
        h.state
            .link()
            .problems
            .iter()
            .all(|p| p.path != "Upper/Lower"),
        "{:?}",
        h.app().link().problems
    );
    let root = h.bone("single");
    let mut moved = h.pose();
    moved.locals[root].translation = Vec3::new(0.0, 1.0, 0.0);
    pose::set_pose(h.view3d_mut(), moved).unwrap();
    h.state
        .act(Action::SaveProjectAs(h.ex.dir.join("unsaved.pgt")));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    assert!(
        h.state
            .message()
            .contains("保存できない項目があります（single）"),
        "{}",
        h.message()
    );
}

/// スロットの絵は、送り直しで同じファイルなら読み直さない。ファイルが変われば読み直す。
#[test]
fn headless_a_resend_reuses_the_slot_pictures_of_unchanged_files() {
    let mut h = Headless::new("slot-cache");
    let mut request = h.arm("r1", KEY);
    let bump = h.ex.write_png("bump.png", 8, [128, 128, 255, 255]);
    request["materials"][0]["textures"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "property": "_BumpMap", "path": slash(&bump),
                      "srgb": false, "normal_map": true }));
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let bump_of = |h: &Headless| {
        let skin = h
            .state
            .sets()
            .iter()
            .position(|s| s.name == "Skin")
            .expect("Skin のセット");
        h.state
            .set_doc(skin)
            .received_look()
            .and_then(|r| r.images.get("_BumpMap").cloned())
            .expect("法線の絵")
    };
    let first = bump_of(&h);
    let mut again = request.clone();
    again["id"] = "r2".into();
    again["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.0, 1.0]);
    h.ex.put(&again);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    assert!(Arc::ptr_eq(&first, &bump_of(&h)), "読み直さない");
    // 中身と更新時刻が変われば読み直す
    let before = std::fs::metadata(&bump).unwrap().modified().unwrap();
    h.ex.write_png("bump.png", 8, [255, 0, 0, 255]);
    let file = std::fs::OpenOptions::new().write(true).open(&bump).unwrap();
    file.set_modified(before + Duration::from_secs(30)).unwrap();
    drop(file);
    let mut third = again.clone();
    third["id"] = "r3".into();
    third["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.38268343, 0.9238795]);
    h.ex.put(&third);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let changed = bump_of(&h);
    assert!(!Arc::ptr_eq(&first, &changed));
    assert_eq!(changed.pixels[0], 255, "新しい中身");
}

/// 書き出しのウィンドウを開くだけでは、Unity が知らせた置き場のフォルダを作らない（取り消しても Unity のプロジェクトにフォルダを残さない）。
#[test]
fn headless_the_export_dialog_start_is_the_nearest_existing_folder_and_creates_nothing() {
    let mut h = Headless::new("export-start");
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened);
    let wanted = h.app().link_export_dir().expect("Unity が知らせた置き場");
    assert!(!wanted.exists());
    assert_eq!(
        pigmentra_app::export::window::nearest_existing_folder(&wanted).as_deref(),
        Some(h.ex.dir.as_path()),
        "あるところまで遡る"
    );
    assert!(!wanted.exists(), "作らない");
    std::fs::create_dir_all(&wanted).unwrap();
    assert_eq!(
        pigmentra_app::export::window::nearest_existing_folder(&wanted),
        Some(wanted)
    );
}

// ───────── 元の絵の PSD をレイヤーのまま ─────────

/// 試しの PSD（96×64。上から: 調整レイヤー「反転」（不透明度 128）、グループ「組」（中に「上」（青、左上 8×8）・「中」（緑、左半分））、
/// 「下」（全面）。レイヤー 3・グループ 1・調整 1）。`dissolve` なら「下」の合成モードを取り込めない「ディゾルブ」にする（取り込みでは通常になり、
/// 知らせの「変わる物」に出る）。`shade` は「下」の赤の濃さ（ファイルを書き換えたことを見分ける）。
fn layered_psd(dissolve: bool, shade: u8) -> Vec<u8> {
    use pigmentra_io::psd::{self, Adjustment, Layer, LayerKind};
    let raster = |id: i32, name: &str, w: u32, h: u32, rgba: [u8; 4]| Layer {
        id,
        name: name.into(),
        width: w,
        height: h,
        pixels_rgba: rgba.repeat((w * h) as usize),
        ..Layer::default()
    };
    let doc = psd::Document {
        width: 96,
        height: 64,
        layers: vec![
            Layer {
                id: 5,
                name: "反転".into(),
                kind: LayerKind::Adjustment(Adjustment::Invert),
                opacity: 128,
                ..Layer::default()
            },
            Layer {
                id: 3,
                name: "組".into(),
                kind: LayerKind::Group {
                    children: vec![
                        raster(4, "上", 8, 8, [0, 0, 255, 255]),
                        raster(2, "中", 48, 64, [0, 255, 0, 255]),
                    ],
                    divider_id: 6,
                },
                ..Layer::default()
            },
            raster(1, "下", 96, 64, [shade, 0, 0, 255]),
        ],
        composite_rgba: None,
    };
    let mut bytes = psd::write(&doc, &psd::Limits::default()).unwrap();
    if dissolve {
        // レイヤーの記録は下から並ぶので、最初の合成モードは「下」
        let at = bytes
            .windows(8)
            .position(|w| w == b"8BIMnorm")
            .expect("「下」の合成モード");
        bytes[at + 4..at + 8].copy_from_slice(b"diss");
    }
    bytes
}

/// PSD の取り込み（「ファイル → 読み込み」と同じ写し）で作った文書。
fn imported_psd(bytes: &[u8]) -> pigmentra_core::Document {
    let outcome = pigmentra_io::psd::import_copy(
        &mut std::io::Cursor::new(bytes),
        &pigmentra_io::psd::CopyOptions {
            source_budget: 64 << 20,
            cancel: None,
        },
    )
    .unwrap();
    match outcome {
        pigmentra_io::psd::CopyOutcome::Imported(imported) => {
            let pigmentra_io::psd::CopyImport { document, .. } = *imported;
            document
        }
        pigmentra_io::psd::CopyOutcome::Refused(why) => panic!("{why:?}"),
    }
}

/// レイヤーの名前と種類（下から）。
fn layer_list(doc: &pigmentra_core::Document) -> Vec<(String, pigmentra_core::LayerKind)> {
    doc.layers()
        .iter()
        .map(|l| (l.name().to_owned(), l.kind()))
        .collect()
}

fn set_index(h: &Headless, name: &str) -> usize {
    h.state
        .sets()
        .iter()
        .position(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name} のセット"))
}

/// Color の流し込み先の絵が PSD なら、セットは PSD のレイヤーのまま（PSD の取り込みと同じレイヤー・合成・キャンバスの大きさ）になり、平らな「元の絵」は
/// 無い。取り込みで変わる物は知らせに出す。元の PSD は読むだけ（保存しても変わらず、同じファイルへの PSD の書き出しは置き換える前に確かめる）。
#[test]
fn headless_a_psd_original_comes_in_as_its_layers() {
    let mut h = Headless::new("psd-layers");
    let bytes = layered_psd(true, 200);
    let psd = h.ex.dir.join("body.psd");
    std::fs::write(&psd, &bytes).unwrap();
    let mut request = h.arm("r1", KEY);
    request["materials"][0]["textures"][0]["path"] = slash(&psd).into();
    h.ex.put(&request);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    assert!(reply.problems.is_empty(), "{:?}", reply.problems);
    let skin = set_index(&h, "Skin");
    let expect = imported_psd(&bytes);
    let expected = layer_list(&expect);
    assert!(
        expected.len() >= 5,
        "レイヤー 3・グループ 1・調整 1: {expected:?}"
    );
    {
        let doc = h.app().set_doc(skin);
        assert_eq!(
            (doc.width(), doc.height()),
            (96, 64),
            "PSD のキャンバスのまま（拡大縮小しない）"
        );
        let got = layer_list(doc);
        let (from_psd, top) = got.split_at(got.len() - 1);
        assert_eq!(
            from_psd,
            expected.as_slice(),
            "PSD の取り込みと同じレイヤー"
        );
        assert_eq!(
            top[0].0, "レイヤー 1",
            "セットの空のレイヤーは PSD のレイヤーの上に残る"
        );
        assert!(
            !got.iter().any(|(name, _)| name == "元の絵"),
            "平らな「元の絵」は無い: {got:?}"
        );
        assert_eq!(
            doc.composite(doc.bounds()).unwrap(),
            expect.composite(expect.bounds()).unwrap(),
            "合成も PSD の取り込みと同じ"
        );
        assert!(!doc.can_undo(), "入れたことは取り消しの段にしない");
        assert!(
            doc.received_look().is_some(),
            "lilToon の受けた見た目は付く"
        );
    }
    // 取り込みで変わる物（合成モード: ディゾルブ → 通常）は、知らせに名前で出す
    assert!(
        h.message().contains("合成モード: ディゾルブ") && h.message().contains("body.psd"),
        "{}",
        h.message()
    );
    // 絵の無い Cloth は、今までどおり白の「元の絵」
    let cloth = set_index(&h, "Cloth");
    assert_eq!(h.app().set_doc(cloth).layers()[0].name(), "元の絵");
    // 保存しても、元の PSD は変わらない。同じファイルへの PSD の書き出しは、置き換える前に確かめる
    h.state
        .act(Action::SaveProjectAs(h.ex.dir.join("layers.pgt")));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    h.app_mut().switch_set(skin).unwrap();
    h.state
        .act(Action::Psd(pigmentra_app::psd::PsdAction::Export(
            psd.clone(),
        )));
    assert!(
        h.psd().confirm.as_ref().is_some_and(|c| c.imported),
        "{}",
        h.message()
    );
    h.state
        .act(Action::Psd(pigmentra_app::psd::PsdAction::CancelConfirm));
    assert_eq!(
        std::fs::read(&psd).unwrap(),
        bytes,
        "元の PSD の中身は 1 バイトも変わらない"
    );
}

/// Color 以外のスロットの PSD（受けた見た目の絵）と、リニアの Color の PSD は、今までどおり平らな 1 枚として読む。
#[test]
fn headless_a_psd_in_another_slot_or_a_linear_one_is_read_flattened() {
    let mut h = Headless::new("psd-flat");
    let bytes = layered_psd(false, 200);
    let psd = h.ex.dir.join("shade.psd");
    std::fs::write(&psd, &bytes).unwrap();
    let mut request = h.arm("r1", KEY);
    // Skin（lilToon）の影の色のスロットに PSD（Color は PNG のまま）
    request["materials"][0]["textures"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "property": "_ShadowColorTex", "path": slash(&psd),
                      "srgb": true, "normal_map": false }));
    // Cloth の Color はリニアの PSD
    request["materials"][1]["textures"] = json!([{ "property": "_MainTex", "path": slash(&psd),
                                                  "srgb": false, "normal_map": false }]);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let (w, _, flat) =
        pigmentra_io::psd::read_flattened(&bytes, &pigmentra_io::psd::Limits::default(), None)
            .unwrap();
    let skin = set_index(&h, "Skin");
    let image = h
        .state
        .set_doc(skin)
        .received_look()
        .and_then(|r| r.images.get("_ShadowColorTex").cloned())
        .expect("影の色の絵");
    assert_eq!((image.width, image.height), (96, 64));
    // 受けた絵は下の行が先。平らにした PSD の一番下の行の左端と同じ
    let bottom_left = (63 * w as usize) * 4;
    assert_eq!(image.pixels[..4], flat[bottom_left..bottom_left + 4]);
    assert_eq!(h.app().set_doc(skin).layers()[0].name(), "元の絵");
    let cloth = set_index(&h, "Cloth");
    let names: Vec<&str> = h
        .state
        .set_doc(cloth)
        .layers()
        .iter()
        .map(|l| l.name())
        .collect();
    assert_eq!(
        names,
        ["元の絵", "レイヤー 1"],
        "リニアの PSD は平らにして直す"
    );
}

/// `path` を書き直し、更新時刻を前より進める（ファイルシステムの時刻の細かさによらず、身元が変わる）。
fn rewrite(path: &std::path::Path, bytes: &[u8]) {
    let before = std::fs::metadata(path).unwrap().modified().unwrap();
    std::fs::write(path, bytes).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(before + Duration::from_secs(30)).unwrap();
}

/// 送り直す（ポーズだけを変えた同じ相手の頼み）。
fn resend(h: &mut Headless, request: &serde_json::Value, id: &str) {
    let mut again = request.clone();
    again["id"] = id.into();
    again["bones"][0]["local"]["r"] = json!([0.0, 0.0, 0.0, 1.0]);
    h.ex.put(&again);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
}

/// 送り直しで元の絵のファイルが変わっていれば、元の絵を入れた直後のまま（何も触っていない）セットには入れ直す（PSD はレイヤーのまま、
/// 道が PNG に替われば平らな「元の絵」）。ファイルが同じなら入れ直さない。
#[test]
fn headless_a_resend_puts_a_changed_original_into_an_untouched_set() {
    let mut h = Headless::new("psd-refresh");
    let psd = h.ex.dir.join("body.psd");
    std::fs::write(&psd, layered_psd(false, 200)).unwrap();
    let mut request = h.arm("r1", KEY);
    request["materials"][0]["textures"][0]["path"] = slash(&psd).into();
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let first = h.app().set_doc(set_index(&h, "Skin")).id();
    // 同じファイルなら入れ直さない
    resend(&mut h, &request, "r2");
    assert_eq!(h.app().set_doc(set_index(&h, "Skin")).id(), first);
    // 描き直した PSD は、レイヤーのまま入れ直す（PSD の取り込みと同じ）
    let bytes = layered_psd(true, 90);
    rewrite(&psd, &bytes);
    resend(&mut h, &request, "r3");
    let expect = imported_psd(&bytes);
    {
        let doc = h.app().set_doc(set_index(&h, "Skin"));
        assert_ne!(doc.id(), first, "入れ直した");
        let got = layer_list(doc);
        assert_eq!(got[..got.len() - 1], layer_list(&expect)[..]);
        assert_eq!(got.last().unwrap().0, "レイヤー 1");
        assert_eq!(
            doc.composite(doc.bounds()).unwrap(),
            expect.composite(expect.bounds()).unwrap()
        );
        assert!(!doc.can_undo(), "入れ直しは取り消しの段にしない");
        assert!(doc.received_look().is_some(), "受けた見た目は付いたまま");
    }
    assert!(
        h.message().contains("合成モード: ディゾルブ") && !h.message().contains("変わりました"),
        "{}",
        h.message()
    );
    assert_eq!(std::fs::read(&psd).unwrap(), bytes, "元の PSD は読むだけ");
    assert!(h.modified(), "入れ直したセットは保存する変更");
    // 道が PNG に替われば、平らな「元の絵」（元の絵の大きさに丸めたセット）
    let png = h.ex.dir.join("skin.png");
    request["materials"][0]["textures"][0]["path"] = slash(&png).into();
    resend(&mut h, &request, "r4");
    let doc = h.app().set_doc(set_index(&h, "Skin"));
    let names: Vec<&str> = doc.layers().iter().map(|l| l.name()).collect();
    assert_eq!(names, ["元の絵", "レイヤー 1"]);
    assert_eq!((doc.width(), doc.height()), (256, 256));
    let mut px = [0u8; 4];
    doc.composite_into(
        pigmentra_core::Channel::Color,
        pigmentra_core::Rect::new(0, 0, 1, 1),
        &mut px,
        pigmentra_core::RowOrder::BottomUp,
    )
    .unwrap();
    assert_eq!(px, [200, 100, 50, 255]);
}

/// 送り直しで、元の PSD のファイルが変わっていても、描いたセットは変えず、変わったことを知らせる（同じ変化は 1 度だけ）。
#[test]
fn headless_a_resend_does_not_change_a_touched_psd_set() {
    let mut h = Headless::new("psd-resend");
    let psd = h.ex.dir.join("body.psd");
    std::fs::write(&psd, layered_psd(false, 200)).unwrap();
    let mut request = h.arm("r1", KEY);
    request["materials"][0]["textures"][0]["path"] = slash(&psd).into();
    // Unity が送れなかった物が無い頼み（知らせが注意にならない）
    request["refused"] = json!([]);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let skin = set_index(&h, "Skin");
    h.app_mut().switch_set(skin).unwrap();
    h.doc_mut().add_layer("描いた").unwrap();
    let id = h.doc().id();
    let layers = layer_list(h.doc());
    let composite = h.doc().composite(h.doc().bounds()).unwrap();
    let changed = layered_psd(false, 90);
    rewrite(&psd, &changed);
    resend(&mut h, &request, "r2");
    {
        let doc = h.app().set_doc(set_index(&h, "Skin"));
        assert_eq!(doc.id(), id, "文書を替えない");
        assert_eq!(layer_list(doc), layers);
        assert_eq!(doc.composite(doc.bounds()).unwrap(), composite);
    }
    assert!(
        h.state
            .message()
            .contains("Skin: 元の絵「body.psd」が変わりました。"),
        "{}",
        h.message()
    );
    assert_eq!(
        h.app().link().notice.as_ref().map(|n| n.0),
        Some(pigmentra_app::livelink::NoticeLevel::Info),
        "変わったことは注意にしない"
    );
    assert_eq!(std::fs::read(&psd).unwrap(), changed, "元の PSD は読むだけ");
    // 同じ変化を送り直しのたびに知らせない
    resend(&mut h, &request, "r3");
    assert!(!h.message().contains("変わりました"), "{}", h.message());
    assert_eq!(h.app().set_doc(set_index(&h, "Skin")).id(), id);
}

/// 送り直しで、変わった元の PSD を読めなければ、入れた直後のままのセットも変えず（白にしない）、読めないことを知らせる。身元は前のままなので、
/// 更新時刻と大きさが同じまま読めるようになっても、次の送り直しで入れ直す。
#[test]
fn headless_a_resend_keeps_the_set_when_the_changed_original_cannot_be_read() {
    let mut h = Headless::new("psd-unreadable");
    let psd = h.ex.dir.join("body.psd");
    std::fs::write(&psd, layered_psd(false, 200)).unwrap();
    let mut request = h.arm("r1", KEY);
    request["materials"][0]["textures"][0]["path"] = slash(&psd).into();
    request["refused"] = json!([]);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let skin = set_index(&h, "Skin");
    let id = h.app().set_doc(skin).id();
    let layers = layer_list(h.app().set_doc(skin));
    let doc = h.app().set_doc(skin);
    let composite = doc.composite(doc.bounds()).unwrap();
    // 先頭の署名を壊す（大きさは同じ）。読めない間は、前のセットのまま
    let good = layered_psd(false, 90);
    let mut broken = good.clone();
    broken[..4].fill(0);
    rewrite(&psd, &broken);
    resend(&mut h, &request, "r2");
    {
        let doc = h.app().set_doc(set_index(&h, "Skin"));
        assert_eq!(doc.id(), id, "文書を替えない（白にしない）");
        assert_eq!(layer_list(doc), layers);
        assert_eq!(doc.composite(doc.bounds()).unwrap(), composite);
    }
    assert!(
        h.state
            .message()
            .contains("Skin: 元の絵「body.psd」を読めないので、セットはそのままです"),
        "{}",
        h.message()
    );
    assert_eq!(std::fs::read(&psd).unwrap(), broken, "元の PSD は読むだけ");
    // 更新時刻と大きさを変えずに読めるようにする。身元を覚えていないので、次の送り直しで読み直して入れ直す
    let at = std::fs::metadata(&psd).unwrap().modified().unwrap();
    std::fs::write(&psd, &good).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&psd)
        .unwrap()
        .set_modified(at)
        .unwrap();
    resend(&mut h, &request, "r3");
    let expect = imported_psd(&good);
    let doc = h.app().set_doc(set_index(&h, "Skin"));
    assert_ne!(doc.id(), id, "読めるようになったので入れ直した");
    assert_eq!(
        doc.composite(doc.bounds()).unwrap(),
        expect.composite(expect.bounds()).unwrap()
    );
    assert!(!h.message().contains("読めない"), "{}", h.message());
}

/// 元の PSD で開いて .pgt に保存し、開き直したセットは、触ったセットとして扱う: 開き直しでは元の絵について何も知らせず、開き直した後に PSD が
/// 変わって送り直せば、セットは変えずに 1 度だけ知らせる。
#[test]
fn headless_a_set_reopened_from_a_pgt_counts_as_touched_and_reports_a_later_change() {
    let mut h = Headless::new("psd-reopen-touched");
    let psd = h.ex.dir.join("body.psd");
    std::fs::write(&psd, layered_psd(false, 200)).unwrap();
    let mut request = h.arm("r1", KEY);
    request["materials"][0]["textures"][0]["path"] = slash(&psd).into();
    request["refused"] = json!([]);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let pgt = h.ex.dir.join("body.pgt");
    h.act(Action::SaveProjectAs(pgt.clone()));
    assert!(h.message().starts_with("保存しました"), "{}", h.message());
    // 開き直す（livelink.json を Unity なしで当て直す。元の絵は読み直さず、セットの中の PSD のレイヤーが残る）
    h.act(Action::OpenProject(pgt));
    h.until("開き直し", |h| {
        h.message().contains("開き直しました") && !h.link.is_working()
    });
    assert!(
        !h.message().contains("元の絵"),
        "開き直しでは元の絵について知らせない: {}",
        h.message()
    );
    let skin = set_index(&h, "Skin");
    let id = h.app().set_doc(skin).id();
    let layers = layer_list(h.app().set_doc(skin));
    assert!(
        layers.iter().any(|(name, _)| name == "反転"),
        "PSD のレイヤーのまま: {layers:?}"
    );
    let doc = h.app().set_doc(skin);
    let composite = doc.composite(doc.bounds()).unwrap();
    // 開き直した後に PSD が変わって送り直す: 触ったセットとして、セットは変えず 1 度だけ知らせる
    let changed = layered_psd(false, 90);
    rewrite(&psd, &changed);
    resend(&mut h, &request, "r2");
    {
        let doc = h.app().set_doc(set_index(&h, "Skin"));
        assert_eq!(doc.id(), id, "文書を替えない");
        assert_eq!(layer_list(doc), layers);
        assert_eq!(doc.composite(doc.bounds()).unwrap(), composite);
    }
    assert_eq!(
        h.state
            .message()
            .matches("元の絵「body.psd」が変わりました")
            .count(),
        1,
        "{}",
        h.message()
    );
    assert!(
        h.state
            .message()
            .contains("Skin: 元の絵「body.psd」が変わりました。"),
        "{}",
        h.message()
    );
    assert_eq!(std::fs::read(&psd).unwrap(), changed, "元の PSD は読むだけ");
    resend(&mut h, &request, "r3");
    assert!(
        !h.message().contains("変わりました"),
        "同じ変化は 1 度だけ: {}",
        h.message()
    );
    assert_eq!(h.app().set_doc(set_index(&h, "Skin")).id(), id);
}

/// FBX を 2 つ並べた相手で、テイクを持つのが 2 つ目だけのとき: テイクの一覧はその FBX のもの、当てるのはその FBX の
/// 骨と BlendShape だけ（1 つ目の骨は今のまま）。骨の移動には FBX の倍率が掛かる。
#[test]
fn headless_a_take_moves_only_the_bones_of_the_fbx_that_has_it() {
    let mut h = Headless::new("takes");
    let request = h.arm("r1", KEY);
    let second = h.ex.write_scene("takes.fbx", &fbx_ascii::arm_takes_scene());
    let mut req = request.clone();
    req["models"].as_array_mut().unwrap().push(json!({
        "id": 7, "fbx": slash(&second), "guid": "abababababababababababababababab",
        "import": { "global_scale": 2.0, "import_blend_shapes": true }
    }));
    req["renderers"].as_array_mut().unwrap().push(json!({
        "path": "Second/ArmMesh", "model": 7, "node": "ArmMesh", "materials": [0, 1]
    }));
    h.ex.put(&req);
    let reply = h.reply();
    assert_eq!(reply.kind, ReplyKind::Opened, "{}", h.message());
    let rig = h.session_rig();
    let takes = &h.view3d().pose.session.as_ref().unwrap().takes;
    assert_eq!(takes.sources.len(), 1, "テイクを持つのは 2 つ目だけ");
    assert_eq!(
        takes.label(0, 1),
        "Raise",
        "テイクを持つ FBX が 1 つなら、ファイルの名前は添えない"
    );
    let part = takes.sources[0].bones.clone();
    assert_eq!(rig.bones()[part.start].name, "7:takes");
    let before = h.pose();
    h.state
        .act(Action::Pose(pose::PoseAction::ChooseTake(0, 1)));
    pose::takes::set_frame(h.app_mut(), 50);
    h.act(Action::Pose(pose::PoseAction::ApplyTake));
    pose::takes::wait(h.app_mut());
    let after = h.pose();
    // 1 つ目の FBX の骨は今のまま
    assert_eq!(after.locals[..part.start], before.locals[..part.start]);
    // 2 つ目の Upper の移動は、テイクの値（y = 1.2）の倍率 2
    let upper = (part.clone())
        .find(|&b| rig.bones()[b].name == "Upper")
        .unwrap();
    assert!(
        (after.locals[upper].translation - Vec3::new(0.0, 2.4, 0.0)).length() < 1e-5,
        "{}",
        after.locals[upper].translation
    );
    // Wave は 2 つ目の腕の BlendShape（Bend）だけを動かす
    h.state
        .act(Action::Pose(pose::PoseAction::ChooseTake(0, 0)));
    pose::takes::set_frame(h.app_mut(), 15);
    h.act(Action::Pose(pose::PoseAction::ApplyTake));
    pose::takes::wait(h.app_mut());
    let waved = h.pose();
    let second_arm = rig
        .meshes()
        .iter()
        .enumerate()
        .rfind(|(_, m)| m.mesh.name == "ArmMesh")
        .map(|(i, _)| i)
        .unwrap();
    let bend = rig.meshes()[second_arm]
        .blend_shapes
        .iter()
        .position(|s| s.name == "Bend")
        .unwrap();
    assert!((waved.blend_weights[second_arm][bend] - 50.0).abs() < 1e-3);
    for (m, w) in waved.blend_weights.iter().enumerate() {
        if m != second_arm {
            assert_eq!(*w, after.blend_weights[m], "メッシュ {m}");
        }
    }
}

/// セットの文書の、レイヤーの名前と種類（下から）。
fn shape(doc: &pigmentra_core::Document) -> Vec<(String, pigmentra_core::LayerKind)> {
    doc.layers()
        .iter()
        .map(|l| (l.name().to_owned(), l.kind()))
        .collect()
}

/// 初めの形（白の単色の上に空のレイヤー）の最初のセットと、新しく作ったセットに元の絵を入れると、元の絵が一番下で、白の単色は残らない
/// （白が元の絵を覆わない）。上の空のレイヤーはそのまま。
#[test]
fn headless_originals_replace_the_white_fill_of_a_starter_set() {
    let mut h = Headless::with_state("starter-originals", AppState::starter_in(Lang::Ja));
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    assert_eq!(h.sets().len(), 2);
    for i in 0..2 {
        let doc = h.app().set_doc(i);
        assert_eq!(
            shape(doc),
            [
                ("元の絵".to_owned(), pigmentra_core::LayerKind::Raster),
                ("レイヤー 1".to_owned(), pigmentra_core::LayerKind::Raster)
            ],
            "セット {i}: 元の絵が一番下で白の単色は無い"
        );
        assert!(!doc.can_undo());
    }
    let skin = h.app().set_doc(set_index(&h, "Skin"));
    let mut px = [0u8; 4];
    skin.composite_into(
        pigmentra_core::Channel::Color,
        pigmentra_core::Rect::new(0, 0, 1, 1),
        &mut px,
        pigmentra_core::RowOrder::BottomUp,
    )
    .unwrap();
    assert_eq!(
        px,
        [200, 100, 50, 255],
        "元の絵の色が見える（白に覆われない）"
    );
}

/// 新規プロジェクトのウィンドウで解像度を選んだ初めの形のセットは作り直さず、その文書の白の単色を外して元の絵を入れる。
#[test]
fn headless_originals_go_into_a_chosen_resolution_starter_without_the_white() {
    let mut state = AppState::new(64, 64);
    state.act(Action::Project(
        pigmentra_app::newproject::NpAction::OpenNew,
    ));
    state.act(Action::Project(
        pigmentra_app::newproject::NpAction::Resolution(512),
    ));
    state.act(Action::Project(pigmentra_app::newproject::NpAction::Submit));
    assert!(pigmentra_app::state::is_starter_shape(state.doc()));
    let mut h = Headless::with_state("starter-chosen", state);
    let id = h.doc().id();
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    let doc = h.app().set_doc(set_index(&h, "Skin"));
    assert_eq!(doc.id(), id, "選んだ解像度の文書は作り直さない");
    assert_eq!(doc.width(), 512);
    let names: Vec<&str> = doc.layers().iter().map(|l| l.name()).collect();
    assert_eq!(names, ["元の絵", "レイヤー 1"]);
    assert!(doc
        .layers()
        .iter()
        .all(|l| l.kind() != pigmentra_core::LayerKind::Fill));
}

/// 初めの形でも、描いたあとは「何も触っていない」と見ない（元の絵を入れてよいセットではない）。描いていない初めの形は、何も触っていない。
#[test]
fn headless_a_drawn_starter_is_not_an_untouched_set_for_the_originals() {
    let mut state = AppState::starter_in(Lang::Ja);
    assert!(state.is_pristine(), "描いていない初めの形");
    let layer = state.doc().layers().last().unwrap().id();
    state
        .doc_mut()
        .set_pixel(layer, 3, 3, pigmentra_core::Rgba8::new(9, 8, 7, 255))
        .unwrap();
    assert!(!state.is_pristine(), "描いた初めの形");
    // 描いたセットに元の絵は入らない: Live Link は描いた文書を引き継がず、新しいプロジェクトで開く
    let mut h = Headless::with_state("starter-drawn", state);
    let id = h.doc().id();
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    for i in 0..h.sets().len() {
        let doc = h.app().set_doc(i);
        assert_ne!(doc.id(), id, "描いた文書のセットは残らない");
        assert_eq!(doc.layers()[0].name(), "元の絵");
        assert!(doc
            .layers()
            .iter()
            .all(|l| l.kind() != pigmentra_core::LayerKind::Fill));
    }
}

/// 初めの形で描いて Undo した（Redo の段が残る）セットも、何も触っていないセットと見ない。元の絵は、Redo を消す形では入れず、
/// 描いた文書を引き継がない新しいプロジェクトに入る。
#[test]
fn headless_a_starter_undone_after_drawing_is_not_an_untouched_set_for_the_originals() {
    let mut state = AppState::starter_in(Lang::Ja);
    let layer = state.doc().layers().last().unwrap().id();
    let mut stroke = state.begin_paint_stroke(layer, false).unwrap();
    stroke
        .add_point(
            state.doc_mut(),
            4.0,
            4.0,
            1.0,
            pigmentra_core::glam::DVec2::ZERO,
        )
        .unwrap();
    state.doc_mut().end_stroke(stroke).unwrap();
    state.act(Action::Undo);
    assert!(state.doc().can_redo());
    assert!(!state.is_pristine(), "Redo の段がある初めの形");
    let mut h = Headless::with_state("starter-undone", state);
    let id = h.doc().id();
    let request = h.arm("r1", KEY);
    h.ex.put(&request);
    assert_eq!(h.reply().kind, ReplyKind::Opened, "{}", h.message());
    for i in 0..h.sets().len() {
        let doc = h.app().set_doc(i);
        assert_ne!(doc.id(), id, "描いて Undo した文書のセットは残らない");
        assert_eq!(doc.layers()[0].name(), "元の絵");
    }
}
