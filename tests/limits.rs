//! Limites de connexions, délais de handshake, d'inactivité et de durée de session, sur sockets réels.

mod common;

use std::time::Duration;

use serde_json::Value;
use tokio::net::UnixStream;
use zos_acs::registry;
use zos_transport::client::Client;
use zos_transport::frame::read_frame;
use zos_transport::server::Limits;

#[tokio::test]
async fn connexion_refusee_quand_le_nombre_maximal_est_atteint() {
    let limits = Limits {
        max_connections: 1,
        handshake_timeout: Duration::from_secs(5),
        ..Limits::default()
    };
    let (socket, kp) = common::start("busy", limits).await;

    // Une connexion muette occupe le seul slot.
    let idle = UnixStream::connect(&socket).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;

    let ring = zos_crypto::Keyring::load(&kp).unwrap();
    let e = ring.active().unwrap();
    match Client::connect(&socket, &e.id, &e.secret).await {
        Ok(_) => panic!("connexion acceptée alors que le serveur est saturé"),
        Err(zos_transport::TransportError::Remote { code, .. }) => {
            assert_eq!(code, registry::C_BUSY);
        }
        Err(other) => panic!("erreur inattendue : {other}"),
    }

    // Libération du slot : la connexion suivante réussit.
    drop(idle);
    let mut ok = false;
    for _ in 0..50 {
        if Client::connect(&socket, &e.id, &e.secret).await.is_ok() {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ok, "slot libéré après fermeture");
}

#[tokio::test]
async fn handshake_expire_sans_donnees() {
    let limits = Limits {
        handshake_timeout: Duration::from_millis(300),
        ..Limits::default()
    };
    let (socket, _kp) = common::start("hsto", limits).await;
    let mut raw = UnixStream::connect(&socket).await.unwrap();
    let r = tokio::time::timeout(Duration::from_secs(3), read_frame(&mut raw)).await;
    let closed = matches!(r, Ok(Err(_)));
    assert!(closed, "le serveur doit fermer un handshake muet");
}

#[tokio::test]
async fn session_inactive_fermee() {
    let limits = Limits {
        idle_timeout: Duration::from_millis(300),
        ..Limits::default()
    };
    let (socket, kp) = common::start("idle", limits).await;
    let mut c = common::connect(&socket, &kp).await;
    assert_eq!(
        c.call(registry::OP_PING, Value::Null).await.unwrap().code,
        registry::C_OK
    );
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(c.call(registry::OP_PING, Value::Null).await.is_err());
}

#[tokio::test]
async fn duree_maximale_de_session_respectee() {
    let limits = Limits {
        max_session: Duration::from_millis(400),
        ..Limits::default()
    };
    let (socket, kp) = common::start("maxsess", limits).await;
    let mut c = common::connect(&socket, &kp).await;
    assert_eq!(
        c.call(registry::OP_PING, Value::Null).await.unwrap().code,
        registry::C_OK
    );
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(c.call(registry::OP_PING, Value::Null).await.is_err());
}
