//! Routage des opérations ACS vers les handlers enregistrés.

use std::collections::HashMap;

use serde_json::Value;
use zos_acs::schema::{validate, Field};
use zos_acs::{parse_request, AcsError, Code, Request, Response};
use zos_security::{authorize, check_timestamp, AccessLevel, ReplayGuard, SecurityError};

/// Écart maximal toléré entre l'horodatage d'une requête et l'horloge du serveur.
pub const MAX_CLOCK_SKEW_SECS: u64 = 30;

/// Une opération du protocole. Chaque module métier implémente ce trait.
pub trait Handler: Send + Sync {
    /// Identifiant ACS de l'opération.
    fn op(&self) -> &'static str;
    /// Niveau d'accès minimal requis.
    fn level(&self) -> AccessLevel;
    /// Schéma de la charge utile. Un schéma vide refuse tout champ.
    fn schema(&self) -> &'static [Field];
    /// Exécute l'opération ; la charge utile a déjà été validée contre le schéma.
    fn handle(&self, payload: &Value) -> Result<Value, AcsError>;
}

/// État d'une connexion cliente : niveau d'accès et anti-rejeu.
#[derive(Debug)]
pub struct Session {
    level: AccessLevel,
    guard: ReplayGuard,
}

impl Session {
    pub fn new(level: AccessLevel) -> Self {
        Self {
            level,
            guard: ReplayGuard::new(),
        }
    }

    pub fn level(&self) -> AccessLevel {
        self.level
    }
}

#[derive(Default)]
pub struct Dispatcher {
    handlers: HashMap<&'static str, Box<dyn Handler>>,
}

impl Dispatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enregistre un handler. Refuse une opération déjà enregistrée.
    pub fn register(&mut self, handler: Box<dyn Handler>) -> Result<(), String> {
        let op = handler.op();
        if self.handlers.contains_key(op) {
            return Err(format!("opération {op} déjà enregistrée"));
        }
        self.handlers.insert(op, handler);
        Ok(())
    }

    /// Traite une trame JSON déjà déchiffrée et renvoie toujours une réponse.
    pub fn handle_frame(&self, raw: &str, session: &mut Session, now: u64) -> Response {
        match parse_request(raw) {
            Ok(req) => match self.dispatch(&req, session, now) {
                Ok(data) => Response::ok(&req.request_id, data),
                Err(e) => Response::err(&req.request_id, &e),
            },
            Err(e) => Response::err("", &e),
        }
    }

    fn dispatch(&self, req: &Request, session: &mut Session, now: u64) -> Result<Value, AcsError> {
        // L'horodatage est vérifié avant l'anti-rejeu, pour qu'une requête périmée
        // ne consomme pas un numéro de séquence.
        check_timestamp(now, req.timestamp, MAX_CLOCK_SKEW_SECS).map_err(security_error)?;
        session.guard.accept(req.sequence).map_err(security_error)?;

        let handler = self
            .handlers
            .get(req.op.as_str())
            .ok_or_else(|| AcsError::new(Code::UnknownOp, "opération inconnue"))?;

        // L'autorisation précède la validation : un appelant non autorisé n'obtient aucun détail de schéma.
        if !authorize(session.level, handler.level()) {
            return Err(AcsError::new(
                Code::Unauthorized,
                "niveau d'accès insuffisant",
            ));
        }
        validate(handler.schema(), &req.payload)?;
        handler.handle(&req.payload)
    }
}

fn security_error(e: SecurityError) -> AcsError {
    match e {
        SecurityError::Replay => {
            AcsError::new(Code::Replay, "séquence déjà utilisée ou trop ancienne")
        }
        SecurityError::Timestamp => {
            AcsError::new(Code::Timestamp, "horodatage hors fenêtre tolérée")
        }
    }
}
