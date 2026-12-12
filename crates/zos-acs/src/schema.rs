//! Validation stricte des paramètres ACS. Chaque opération déclare son schéma.
//!
//! Règles : la charge utile doit être un objet (ou absente) ; tout champ inconnu est refusé ;
//! tout champ requis doit être présent ; chaque valeur doit respecter son type et ses bornes.

use base64::Engine;
use serde_json::Value;

use crate::{AcsError, Code};

/// Type attendu d'un champ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Entier dans l'intervalle [min, max].
    Int {
        min: i64,
        max: i64,
    },
    /// Chaîne non vide d'au plus `max_len` octets.
    Text {
        max_len: usize,
    },
    /// Chaîne base64 décodant en exactement `len` octets.
    Bytes {
        len: usize,
    },
    Bool,
}

/// Déclaration d'un champ de charge utile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub id: &'static str,
    pub kind: Kind,
    pub required: bool,
}

fn bad(msg: impl Into<String>) -> AcsError {
    AcsError::new(Code::BadRequest, msg)
}

/// Valide une charge utile contre son schéma.
pub fn validate(schema: &[Field], payload: &Value) -> Result<(), AcsError> {
    let map = match payload {
        Value::Null => None,
        Value::Object(m) => Some(m),
        _ => return Err(bad("la charge utile doit être un objet")),
    };

    if let Some(m) = map {
        if let Some(key) = m
            .keys()
            .find(|k| !schema.iter().any(|f| f.id == k.as_str()))
        {
            return Err(bad(format!("champ inconnu : {key}")));
        }
    }

    for field in schema {
        match map.and_then(|m| m.get(field.id)) {
            None if field.required => {
                return Err(bad(format!("champ requis absent : {}", field.id)));
            }
            None => {}
            Some(value) => check_value(field, value)?,
        }
    }
    Ok(())
}

fn check_value(field: &Field, value: &Value) -> Result<(), AcsError> {
    let ok = match field.kind {
        Kind::Int { min, max } => value.as_i64().is_some_and(|n| n >= min && n <= max),
        Kind::Text { max_len } => value
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= max_len),
        Kind::Bytes { len } => value
            .as_str()
            .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok())
            .is_some_and(|b| b.len() == len),
        Kind::Bool => value.is_boolean(),
    };
    if ok {
        Ok(())
    } else {
        Err(bad(format!("valeur invalide pour {}", field.id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SCHEMA: &[Field] = &[
        Field {
            id: "PB6TPL4T",
            kind: Kind::Int { min: 1, max: 200 },
            required: false,
        },
        Field {
            id: "EKKHLZMI",
            kind: Kind::Text { max_len: 8 },
            required: true,
        },
        Field {
            id: "G6SYCUJY",
            kind: Kind::Bytes { len: 4 },
            required: false,
        },
        Field {
            id: "E64HTOE8",
            kind: Kind::Bool,
            required: false,
        },
    ];

    #[test]
    fn accepte_une_charge_valide() {
        let p = json!({"PB6TPL4T": 10, "EKKHLZMI": "abc", "G6SYCUJY": "AAAAAA=="});
        // "AAAAAA==" décode en 4 octets.
        assert!(validate(SCHEMA, &p).is_ok());
    }

    #[test]
    fn accepte_null_si_aucun_champ_requis() {
        const OPTIONAL: &[Field] = &[Field {
            id: "PB6TPL4T",
            kind: Kind::Bool,
            required: false,
        }];
        assert!(validate(OPTIONAL, &Value::Null).is_ok());
    }

    #[test]
    fn refuse_champ_inconnu() {
        let p = json!({"EKKHLZMI": "abc", "ZZZZZZZZ": 1});
        assert_eq!(validate(SCHEMA, &p).unwrap_err().code, Code::BadRequest);
    }

    #[test]
    fn refuse_champ_requis_absent() {
        let p = json!({"PB6TPL4T": 1});
        assert_eq!(validate(SCHEMA, &p).unwrap_err().code, Code::BadRequest);
    }

    #[test]
    fn refuse_bornes_et_types() {
        for p in [
            json!({"EKKHLZMI": "abc", "PB6TPL4T": 0}),
            json!({"EKKHLZMI": "abc", "PB6TPL4T": 201}),
            json!({"EKKHLZMI": "abc", "PB6TPL4T": "10"}),
            json!({"EKKHLZMI": ""}),
            json!({"EKKHLZMI": "trop-long-pour-le-champ"}),
            json!({"EKKHLZMI": "abc", "G6SYCUJY": "AAAA"}), // 3 octets, attendu 4
            json!({"EKKHLZMI": "abc", "E64HTOE8": 1}),
        ] {
            assert_eq!(
                validate(SCHEMA, &p).unwrap_err().code,
                Code::BadRequest,
                "{p}"
            );
        }
    }

    #[test]
    fn refuse_payload_non_objet() {
        assert_eq!(
            validate(SCHEMA, &json!([1, 2])).unwrap_err().code,
            Code::BadRequest
        );
    }
}
