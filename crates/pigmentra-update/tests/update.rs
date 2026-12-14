//! 更新の確かめ（署名・大きさ・SHA-256）を、公開の API だけで試す。
use ed25519_dalek::{Signer, SigningKey};
use pigmentra_update::*;
use std::cell::RefCell;
use std::rc::Rc;

const URL: &str = "https://example.invalid/updater.json";

/// 更新情報と配布物を返す偽の口。取った URL を `calls` に残す（呼び出し側と共有する）。
struct Fake {
    metadata: Vec<u8>,
    file: Vec<u8>,
    calls: Rc<RefCell<Vec<String>>>,
}
impl Transport for Fake {
    fn get(&self, url: &str, _max_bytes: usize) -> Result<Vec<u8>, Error> {
        self.calls.borrow_mut().push(url.into());
        Ok(if url == URL {
            self.metadata.clone()
        } else {
            self.file.clone()
        })
    }
}

fn manifest() -> Manifest {
    let version = Version::parse("1.2.0").unwrap();
    let name = asset_name(&version, TARGETS[0]).unwrap();
    Manifest {
        schema: 1,
        version: version.to_string(),
        assets: vec![Asset {
            target: TARGETS[0].into(),
            url: asset_url(&version, &name),
            name,
            sha256: sha256(b"archive"),
            size: 7,
        }],
    }
}

/// 固定鍵 42 で署名した更新情報を `alter` で変え、`verify_seed` の鍵で確かめる口を作る。試験だけの鍵で、本番鍵は作らない。
fn client(
    alter: impl FnOnce(&mut Envelope),
    verify_seed: u8,
    file: &[u8],
) -> (UpdateClient<Fake>, Rc<RefCell<Vec<String>>>) {
    let payload = serde_json::to_string(&manifest()).unwrap();
    let key = SigningKey::from_bytes(&[42; 32]);
    let mut envelope = Envelope {
        signature: Some(hex::encode(key.sign(payload.as_bytes()).to_bytes())),
        payload,
    };
    alter(&mut envelope);
    let calls = Rc::new(RefCell::new(vec![]));
    let fake = Fake {
        metadata: serde_json::to_vec(&envelope).unwrap(),
        file: file.to_vec(),
        calls: calls.clone(),
    };
    let public = SigningKey::from_bytes(&[verify_seed; 32])
        .verifying_key()
        .to_bytes();
    (UpdateClient::with_public_key(fake, public).unwrap(), calls)
}

fn check(c: &UpdateClient<Fake>) -> Result<Option<AvailableUpdate>, Error> {
    c.check(URL, &Version::parse("1.0.0").unwrap(), TARGETS[0], false)
}

/// 署名のない・書き換えられた・壊れた署名・別の鍵の更新情報は断る。正しいものも、許されてから落とし、
/// 落とした中身が SHA-256 と大きさに合わなければ断る。
#[test]
fn only_a_correctly_signed_update_is_offered_and_downloaded() {
    let (c, calls) = client(|_| {}, 42, b"archive");
    let update = check(&c).unwrap().unwrap();
    assert_eq!(calls.borrow().len(), 1, "許される前に配布物を取らない");
    let verified = c.download(update.approve_download()).unwrap();
    assert_eq!(verified.bytes(), b"archive");
    assert_eq!(verified.version().to_string(), "1.2.0");
    assert_eq!(calls.borrow().len(), 2);

    type Alter = fn(&mut Envelope);
    let rejected: [(&str, Alter, u8); 4] = [
        ("署名なし", |e| e.signature = None, 42),
        ("書き換え", |e| e.payload.push(' '), 42),
        ("壊れた署名", |e| e.signature = Some("00".into()), 42),
        ("別の鍵", |_| {}, 43),
    ];
    for (why, alter, seed) in rejected {
        assert!(check(&client(alter, seed, b"archive").0).is_err(), "{why}");
    }

    for data in [&b"damaged"[..], &[]] {
        let (c, _) = client(|_| {}, 42, data);
        let update = check(&c).unwrap().unwrap();
        assert!(c.download(update.approve_download()).is_err());
    }
}
