//! Transport IPC : socket Unix SOCK_STREAM, trames à préfixe de longueur, handshake ACS et canal chiffré.
//!
//! Déroulement d'une connexion :
//! 1. Le serveur vérifie l'uid de l'appelant (SO_PEERCRED) et en déduit un niveau d'accès.
//! 2. Un slot de connexion est réservé ; si aucun n'est libre, le serveur répond `C_BUSY` et ferme.
//! 3. Handshake en clair (requêtes ACS `OP_HANDSHAKE_HELLO` puis `OP_HANDSHAKE_AUTH`), sous délai.
//! 4. Les requêtes suivantes sont des trames chiffrées ; inactivité et durée de session sont bornées.

pub mod client;
pub mod frame;
pub mod server;

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde_json::Value;
use zos_acs::schema::{Field, Kind};
use zos_acs::{registry, AcsError, Code, Request, Response, PROTOCOL_VERSION};
use zos_crypto::{CryptoError, Key, KEY_LEN};

/// Schéma du HELLO : identifiant de clé, clé publique et nonce du client.
pub const HELLO_SCHEMA: &[Field] = &[
    Field {
        id: registry::F_KEYID,
        kind: Kind::Text { max_len: 16 },
        required: true,
    },
    Field {
        id: registry::F_PUBKEY,
        kind: Kind::Bytes { len: KEY_LEN },
        required: true,
    },
    Field {
        id: registry::F_NONCE,
        kind: Kind::Bytes { len: KEY_LEN },
        required: true,
    },
];

/// Schéma du AUTH : MAC client, 32 octets.
pub const AUTH_SCHEMA: &[Field] = &[Field {
    id: registry::F_MAC,
    kind: Kind::Bytes { len: KEY_LEN },
    required: true,
}];

#[derive(Debug)]
pub enum TransportError {
    Io(std::io::Error),
    Crypto(CryptoError),
    /// Erreur ACS détectée localement (requête invalide, etc.).
    Acs(AcsError),
    Json(serde_json::Error),
    /// Le serveur a refusé la connexion ou la requête : code et message reçus.
    Remote {
        code: String,
        message: String,
    },
    /// Appelant non autorisé (uid absent de la liste de confiance).
    Rejected,
    /// Délai dépassé (handshake trop long).
    Timeout,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::Io(e) => write!(f, "erreur d'E/S : {e}"),
            TransportError::Crypto(e) => write!(f, "cryptographie : {e}"),
            TransportError::Acs(e) => write!(f, "protocole : {e}"),
            TransportError::Json(e) => write!(f, "JSON : {e}"),
            TransportError::Remote { code, message } => write!(f, "serveur : {message} ({code})"),
            TransportError::Rejected => write!(f, "appelant non autorisé"),
            TransportError::Timeout => write!(f, "délai dépassé"),
        }
    }
}

impl std::error::Error for TransportError {}

impl From<std::io::Error> for TransportError {
    fn from(e: std::io::Error) -> Self {
        TransportError::Io(e)
    }
}
impl From<CryptoError> for TransportError {
    fn from(e: CryptoError) -> Self {
        TransportError::Crypto(e)
    }
}
impl From<AcsError> for TransportError {
    fn from(e: AcsError) -> Self {
        TransportError::Acs(e)
    }
}
impl From<serde_json::Error> for TransportError {
    fn from(e: serde_json::Error) -> Self {
        TransportError::Json(e)
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Lit un champ base64 de 32 octets dans une charge utile.
pub fn decode_key(payload: &Value, field: &str) -> Result<Key, AcsError> {
    let bad = || AcsError::new(Code::BadRequest, format!("champ {field} invalide"));
    let s = payload.get(field).and_then(Value::as_str).ok_or_else(bad)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(s)
        .map_err(|_| bad())?;
    <Key>::try_from(bytes.as_slice()).map_err(|_| bad())
}

/// Sérialise une requête ACS prête à être chiffrée ou envoyée en clair.
pub fn encode_request(op: &str, payload: Value, seq: u64) -> Result<Vec<u8>, TransportError> {
    let req = Request {
        version: PROTOCOL_VERSION,
        op: op.to_owned(),
        request_id: format!("c{seq}"),
        sequence: seq,
        timestamp: now_secs(),
        payload,
    };
    Ok(serde_json::to_vec(&req)?)
}

/// Vérifie qu'une réponse est un succès, sinon renvoie l'erreur du serveur.
pub fn ensure_ok(resp: &Response) -> Result<(), TransportError> {
    if resp.code == registry::C_OK {
        Ok(())
    } else {
        Err(TransportError::Remote {
            code: resp.code.clone(),
            message: resp.error.clone().unwrap_or_default(),
        })
    }
}
