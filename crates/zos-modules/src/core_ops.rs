//! Opérations de base du protocole.

use serde_json::Value;
use zos_acs::schema::Field;
use zos_acs::{registry, AcsError};
use zos_dispatch::Handler;
use zos_security::AccessLevel;

/// Test de vie : répond un succès vide.
pub struct Ping;

impl Handler for Ping {
    fn op(&self) -> &'static str {
        registry::OP_PING
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::Public
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        Ok(Value::Null)
    }
}
