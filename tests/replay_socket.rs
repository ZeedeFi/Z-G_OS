//! Anti-rejeu sur de vrais sockets Unix : rejeu de trame, désordre, altération, rejeu inter-sessions,
//! rejeu applicatif (numéro de séquence ACS déjà utilisé).

mod common;

use serde_json::Value;
use zos_acs::registry;
use zos_transport::client::Client;
use zos_transport::encode_request;
use zos_transport::frame::{read_frame, write_frame};
use zos_transport::server::Limits;

#[tokio::test]
async fn rejeu_de_trame_ferme_la_connexion() {
    let (socket, kp) = common::start("replay1", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let sealed = c
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, 100).unwrap())
        .unwrap();
    write_frame(&mut c.stream, &sealed).await.unwrap();
    let resp = read_frame(&mut c.stream).await.unwrap();
    let first = zos_crypto_open_response(&mut c, &resp);
    assert_eq!(first, registry::C_OK);
    // Même trame renvoyée : le compteur de transport a avancé, le déchiffrement échoue.
    write_frame(&mut c.stream, &sealed).await.unwrap();
    assert!(
        read_frame(&mut c.stream).await.is_err(),
        "connexion fermée après rejeu"
    );
}

#[tokio::test]
async fn trames_desordonnees_ferment_la_connexion() {
    let (socket, kp) = common::start("reorder", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let a = c
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, 200).unwrap())
        .unwrap();
    let b = c
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, 201).unwrap())
        .unwrap();
    write_frame(&mut c.stream, &b).await.unwrap();
    assert!(read_frame(&mut c.stream).await.is_err());
    // La trame a n'a jamais été acceptée : elle ne peut pas être utilisée sur cette connexion fermée.
    let _ = a;
}

#[tokio::test]
async fn trame_alteree_ferme_la_connexion() {
    let (socket, kp) = common::start("tamper", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let mut sealed = c
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, 300).unwrap())
        .unwrap();
    sealed[3] ^= 0x01;
    write_frame(&mut c.stream, &sealed).await.unwrap();
    assert!(read_frame(&mut c.stream).await.is_err());
}

#[tokio::test]
async fn trame_d_une_session_precedente_refusee() {
    let (socket, kp) = common::start("crosssession", Limits::default()).await;
    let mut old = common::connect(&socket, &kp).await;
    let captured = old
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, 400).unwrap())
        .unwrap();

    let mut fresh = common::connect(&socket, &kp).await;
    write_frame(&mut fresh.stream, &captured).await.unwrap();
    assert!(
        read_frame(&mut fresh.stream).await.is_err(),
        "clés de session différentes"
    );
}

#[tokio::test]
async fn rejeu_applicatif_renvoie_une_erreur_protocolaire() {
    // Trame bien chiffrée (compteur neuf) mais numéro de séquence ACS déjà utilisé.
    let (socket, kp) = common::start("replayapp", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let seq = c.next_seq;
    let r = c.call(registry::OP_PING, Value::Null).await.unwrap();
    assert_eq!(r.code, registry::C_OK);
    let sealed = c
        .channel
        .seal(&encode_request(registry::OP_PING, Value::Null, seq).unwrap())
        .unwrap();
    write_frame(&mut c.stream, &sealed).await.unwrap();
    let resp = read_frame(&mut c.stream).await.unwrap();
    let plain = c.channel.open(&resp).unwrap();
    let v: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(v["O61LIB76"], registry::C_REPLAY);
}

#[tokio::test]
async fn connexion_avec_mauvaise_cle_jamais_authentifiee() {
    let (socket, kp) = common::start("badkey", Limits::default()).await;
    let ring = zos_crypto::Keyring::load(&kp).unwrap();
    let id = ring.active().unwrap().id.clone();
    let wrong = [5u8; 32];
    let r = Client::connect(&socket, &id, &wrong).await;
    assert!(r.is_err());
}

/// Ouvre la réponse chiffrée et renvoie son code.
fn zos_crypto_open_response(c: &mut Client, frame: &[u8]) -> String {
    let plain = c.channel.open(frame).unwrap();
    let v: Value = serde_json::from_slice(&plain).unwrap();
    v["O61LIB76"].as_str().unwrap().to_owned()
}
