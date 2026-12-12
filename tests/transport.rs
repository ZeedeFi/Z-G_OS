//! Tests du transport réel : socket Unix, handshake, canal chiffré, contrôles d'accès.

mod common;

use std::fs;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::net::UnixStream;
use zos_acs::{registry, Request, PROTOCOL_VERSION};
use zos_crypto::{random_key, Keyring};
use zos_transport::client::Client;
use zos_transport::frame::{read_frame, write_frame};
use zos_transport::server::Limits;

#[tokio::test]
async fn socket_cree_en_0600() {
    let (socket, _) = common::start("perms", Limits::default()).await;
    let mode = fs::metadata(&socket).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(fs::symlink_metadata(&socket)
        .unwrap()
        .file_type()
        .is_socket());
}

#[tokio::test]
async fn ping_authentifie_et_chiffre() {
    let (socket, kp) = common::start("ping", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c.call(registry::OP_PING, Value::Null).await.unwrap();
    assert_eq!(r.code, registry::C_OK);
}

#[tokio::test]
async fn cle_inconnue_refusee() {
    let (socket, _kp) = common::start("unknownkey", Limits::default()).await;
    let r = Client::connect(&socket, "ZZZZZZZZ", &random_key().unwrap()).await;
    assert!(r.is_err());
}

#[tokio::test]
async fn cle_revoquee_refusee_sans_redemarrage() {
    let (socket, kp) = common::start("revoked", Limits::default()).await;
    let mut ring = Keyring::load(&kp).unwrap();
    let id = ring.active().unwrap().id.clone();
    // Connexion acceptée avant révocation.
    common::connect(&socket, &kp).await;
    ring.revoke(&id).unwrap();
    ring.save(&kp).unwrap();
    // Nouvelle connexion avec la même clé : refusée immédiatement.
    let secret = Keyring::load(&kp).unwrap().entries()[0].secret;
    let r = Client::connect(&socket, &id, &secret).await;
    assert!(r.is_err());
}

#[tokio::test]
async fn rotation_sans_coupure_pour_l_ancienne_cle() {
    let (socket, kp) = common::start("rotation", Limits::default()).await;
    let mut ring = Keyring::load(&kp).unwrap();
    let old = ring.active().unwrap().clone();
    ring.rotate().unwrap();
    ring.save(&kp).unwrap();
    // L'ancienne clé est encore acceptée (état Retiring).
    let mut c = Client::connect(&socket, &old.id, &old.secret)
        .await
        .unwrap();
    assert_eq!(
        c.call(registry::OP_PING, Value::Null).await.unwrap().code,
        registry::C_OK
    );
    // La nouvelle clé active fonctionne aussi.
    let mut c2 = common::connect(&socket, &kp).await;
    assert_eq!(
        c2.call(registry::OP_PING, Value::Null).await.unwrap().code,
        registry::C_OK
    );
}

#[tokio::test]
async fn snapshot_systeme_sans_attente() {
    let (socket, kp) = common::start("snapshot", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let start = std::time::Instant::now();
    let r = c
        .call(registry::OP_SYSTEM_SNAPSHOT, Value::Null)
        .await
        .unwrap();
    assert!(
        start.elapsed() < Duration::from_millis(100),
        "pas de blocage de 250 ms"
    );
    assert_eq!(r.code, registry::C_OK);
    assert!(r.data[registry::F_MEM_TOTAL].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn liste_des_processus_respecte_la_limite() {
    let (socket, kp) = common::start("procs", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c
        .call(registry::OP_PROCESS_LIST, json!({ registry::F_LIMIT: 3 }))
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    let list = r.data[registry::F_PROCESSES].as_array().unwrap();
    assert!(!list.is_empty() && list.len() <= 3);
}

#[tokio::test]
async fn parametres_invalides_refuses() {
    let (socket, kp) = common::start("params", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    for payload in [
        json!({ registry::F_LIMIT: 0 }),
        json!({ registry::F_LIMIT: 9999 }),
        json!({ registry::F_LIMIT: "dix" }),
        json!({ "NOTANID1": 1 }),
    ] {
        let r = c
            .call(registry::OP_PROCESS_LIST, payload.clone())
            .await
            .unwrap();
        assert_eq!(r.code, registry::C_BAD_REQUEST, "{payload}");
    }
    let r = c
        .call(registry::OP_PING, json!({ registry::F_LIMIT: 1 }))
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_BAD_REQUEST);
}

#[tokio::test]
async fn stockage_liste_les_systemes_reels() {
    let (socket, kp) = common::start("storage", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c
        .call(registry::OP_STORAGE_LIST, Value::Null)
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    let disks = r.data[registry::F_DISKS].as_array().unwrap();
    for d in disks {
        assert!(
            d[registry::F_TOTAL].as_u64().unwrap() > 0,
            "capacité nulle non filtrée"
        );
    }
}

#[tokio::test]
async fn operation_inconnue() {
    let (socket, kp) = common::start("unknown", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c.call("ZZZZZZZZ", Value::Null).await.unwrap();
    assert_eq!(r.code, registry::C_UNKNOWN_OP);
}

#[tokio::test]
async fn connexions_simultanees() {
    let (socket, kp) = common::start("concurrent", Limits::default()).await;
    let mut handles = Vec::new();
    for _ in 0..4 {
        let s = socket.clone();
        let k = kp.clone();
        handles.push(tokio::spawn(async move {
            let mut c = common::connect(&s, &k).await;
            for _ in 0..5 {
                let r = c.call(registry::OP_PING, Value::Null).await.unwrap();
                assert_eq!(r.code, registry::C_OK);
            }
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
}

#[tokio::test]
async fn requete_en_clair_refusee() {
    let (socket, _kp) = common::start("plain", Limits::default()).await;
    let mut raw = UnixStream::connect(&socket).await.unwrap();
    let req = Request {
        version: PROTOCOL_VERSION,
        op: registry::OP_PING.to_owned(),
        request_id: "plain-1".to_owned(),
        sequence: 1,
        timestamp: zos_transport::now_secs(),
        payload: Value::Null,
    };
    write_frame(&mut raw, &serde_json::to_vec(&req).unwrap())
        .await
        .unwrap();
    let resp: Value = serde_json::from_slice(&read_frame(&mut raw).await.unwrap()).unwrap();
    assert_ne!(resp["O61LIB76"], registry::C_OK);
}

#[tokio::test]
async fn trame_trop_grande_coupe_la_connexion() {
    use tokio::io::AsyncWriteExt;
    let (socket, _kp) = common::start("oversize", Limits::default()).await;
    let mut raw = UnixStream::connect(&socket).await.unwrap();
    raw.write_u32((zos_transport::frame::MAX_FRAME + 1) as u32)
        .await
        .unwrap();
    assert!(read_frame(&mut raw).await.is_err());
}
