//! Protocole ACS (API Communication Specification) : enveloppes, codes, validation.
//!
//! Les noms de champs JSON sont les identifiants ACS du registre. Les attributs `rename`
//! doivent rester synchronisés avec `registry.rs` ; un test le vérifie.

pub mod registry;
pub mod schema;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zos_core::is_valid_acs_id;

/// Version du protocole ACS filaire acceptée par ce serveur. Passée à 2 en v0.4 : HELLO exige F_KEYID.
pub const PROTOCOL_VERSION: u64 = 2;
/// Longueur maximale de l'identifiant de requête fourni par le client.
pub const MAX_REQUEST_ID_LEN: usize = 64;

/// Codes de résultat. Chaque variante correspond à un identifiant du registre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Ok,
    BadRequest,
    UnknownOp,
    VersionUnsupported,
    Replay,
    Timestamp,
    Unauthorized,
    AuthFailed,
    Busy,
    NotFound,
    Conflict,
    InvalidState,
    BackendError,
    Internal,
}

impl Code {
    pub const fn id(self) -> &'static str {
        match self {
            Code::Ok => registry::C_OK,
            Code::BadRequest => registry::C_BAD_REQUEST,
            Code::UnknownOp => registry::C_UNKNOWN_OP,
            Code::VersionUnsupported => registry::C_VERSION_UNSUPPORTED,
            Code::Replay => registry::C_REPLAY,
            Code::Timestamp => registry::C_TIMESTAMP,
            Code::Unauthorized => registry::C_UNAUTHORIZED,
            Code::AuthFailed => registry::C_AUTH_FAILED,
            Code::Busy => registry::C_BUSY,
            Code::NotFound => registry::C_NOT_FOUND,
            Code::Conflict => registry::C_CONFLICT,
            Code::InvalidState => registry::C_INVALID_STATE,
            Code::BackendError => registry::C_BACKEND_ERROR,
            Code::Internal => registry::C_INTERNAL,
        }
    }
}

/// Erreur protocolaire : un code et un message destiné au client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcsError {
    pub code: Code,
    pub message: String,
}

impl AcsError {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for AcsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.code.id())
    }
}

impl std::error::Error for AcsError {}

/// Requête envoyée par un client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(rename = "T1NYFR0Y")]
    pub version: u64,
    #[serde(rename = "ZBSJNPVA")]
    pub op: String,
    #[serde(rename = "FM6EPY2G")]
    pub request_id: String,
    #[serde(rename = "U2TSJNDK")]
    pub sequence: u64,
    #[serde(rename = "WSIKXH6D")]
    pub timestamp: u64,
    #[serde(rename = "M8H3WN1A", default)]
    pub payload: Value,
}

impl Request {
    /// Vérifie la version, l'identifiant d'opération et l'identifiant de requête.
    pub fn validate(&self) -> Result<(), AcsError> {
        if self.version != PROTOCOL_VERSION {
            return Err(AcsError::new(
                Code::VersionUnsupported,
                format!("version {} non prise en charge", self.version),
            ));
        }
        if !is_valid_acs_id(&self.op) {
            return Err(AcsError::new(
                Code::BadRequest,
                "identifiant d'opération invalide",
            ));
        }
        let len = self.request_id.len();
        let id_ok = len > 0
            && len <= MAX_REQUEST_ID_LEN
            && self.request_id.bytes().all(|b| b.is_ascii_graphic());
        if !id_ok {
            return Err(AcsError::new(
                Code::BadRequest,
                "identifiant de requête invalide",
            ));
        }
        Ok(())
    }
}

/// Réponse renvoyée au client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(rename = "T1NYFR0Y")]
    pub version: u64,
    #[serde(rename = "FM6EPY2G")]
    pub request_id: String,
    #[serde(rename = "O61LIB76")]
    pub code: String,
    #[serde(rename = "Z9RNKVNI", default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
    #[serde(rename = "ACK23R9V", default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(request_id: &str, data: Value) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: request_id.to_owned(),
            code: Code::Ok.id().to_owned(),
            data,
            error: None,
        }
    }

    /// Réponse d'erreur. `request_id` est vide si la requête n'a pas pu être lue.
    pub fn err(request_id: &str, e: &AcsError) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id: request_id.to_owned(),
            code: e.code.id().to_owned(),
            data: Value::Null,
            error: Some(e.message.clone()),
        }
    }
}

/// Lit et valide une trame JSON reçue.
///
/// La version est contrôlée avant la désérialisation complète : une requête d'une version
/// inconnue reçoit `VersionUnsupported`, même si ses champs diffèrent.
pub fn parse_request(raw: &str) -> Result<Request, AcsError> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|e| AcsError::new(Code::BadRequest, format!("requête mal formée : {e}")))?;
    if let Some(v) = value.get(registry::F_VERSION) {
        if v.as_u64() != Some(PROTOCOL_VERSION) {
            return Err(AcsError::new(
                Code::VersionUnsupported,
                format!("version {v} non prise en charge"),
            ));
        }
    }
    let req: Request = serde_json::from_value(value)
        .map_err(|e| AcsError::new(Code::BadRequest, format!("requête mal formée : {e}")))?;
    req.validate()?;
    Ok(req)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Request {
        Request {
            version: PROTOCOL_VERSION,
            op: registry::OP_PING.to_owned(),
            request_id: "abc-1".to_owned(),
            sequence: 1,
            timestamp: 1_700_000_000,
            payload: Value::Null,
        }
    }

    #[test]
    fn aller_retour_json() {
        let raw = serde_json::to_string(&sample()).unwrap();
        assert_eq!(parse_request(&raw).unwrap(), sample());
    }

    #[test]
    fn les_cles_json_sont_les_identifiants_du_registre() {
        let v = serde_json::to_value(sample()).unwrap();
        let obj = v.as_object().unwrap();
        for id in [
            registry::F_VERSION,
            registry::F_OP,
            registry::F_REQUEST_ID,
            registry::F_SEQUENCE,
            registry::F_TIMESTAMP,
        ] {
            assert!(obj.contains_key(id), "clé absente : {id}");
        }
    }

    #[test]
    fn rejette_json_invalide() {
        let e = parse_request("{pas du json").unwrap_err();
        assert_eq!(e.code, Code::BadRequest);
    }

    #[test]
    fn rejette_champ_inconnu() {
        let raw = r#"{"T1NYFR0Y":2,"ZBSJNPVA":"H996SCUJ","FM6EPY2G":"a","U2TSJNDK":1,"WSIKXH6D":1,"XXXXXXXX":0}"#;
        assert_eq!(parse_request(raw).unwrap_err().code, Code::BadRequest);
    }

    #[test]
    fn version_inconnue_prioritaire_sur_les_autres_erreurs() {
        // Version 99 avec un champ inconnu : la version est signalée en premier.
        let raw = r#"{"T1NYFR0Y":99,"ZBSJNPVA":"H996SCUJ","FM6EPY2G":"a","U2TSJNDK":1,"WSIKXH6D":1,"XXXXXXXX":0}"#;
        assert_eq!(
            parse_request(raw).unwrap_err().code,
            Code::VersionUnsupported
        );
    }

    #[test]
    fn rejette_version_inconnue() {
        let mut r = sample();
        r.version = 99;
        let raw = serde_json::to_string(&r).unwrap();
        assert_eq!(
            parse_request(&raw).unwrap_err().code,
            Code::VersionUnsupported
        );
    }

    #[test]
    fn rejette_operation_mal_formee() {
        let mut r = sample();
        r.op = "minuscule".to_owned();
        let raw = serde_json::to_string(&r).unwrap();
        assert_eq!(parse_request(&raw).unwrap_err().code, Code::BadRequest);
    }

    #[test]
    fn rejette_identifiant_de_requete_vide_ou_trop_long() {
        let mut r = sample();
        r.request_id = String::new();
        assert_eq!(r.validate().unwrap_err().code, Code::BadRequest);
        r.request_id = "x".repeat(MAX_REQUEST_ID_LEN + 1);
        assert_eq!(r.validate().unwrap_err().code, Code::BadRequest);
    }
}
