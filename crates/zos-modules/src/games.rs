//! Handlers ACS du GameManager. La logique métier reste dans `zos-games` ; ce module ne fait que
//! valider les paramètres, appliquer le niveau d'accès et traduire les erreurs en codes ACS.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Map, Value};
use zos_acs::schema::{Field, Kind};
use zos_acs::{registry, AcsError, Code};
use zos_dispatch::Handler;
use zos_games::{Game, GameError, GameManager, GameStats, RunStatus};
use zos_security::AccessLevel;

const ID_FIELD: Field = Field {
    id: registry::F_GAME_ID,
    kind: Kind::Text { max_len: 64 },
    required: true,
};

const ID_SCHEMA: &[Field] = &[ID_FIELD];

const ADD_SCHEMA: &[Field] = &[
    ID_FIELD,
    Field {
        id: registry::F_TITLE,
        kind: Kind::Text { max_len: 128 },
        required: true,
    },
    Field {
        id: registry::F_BACKEND,
        kind: Kind::Text { max_len: 16 },
        required: true,
    },
    Field {
        id: registry::F_BACKEND_REF,
        kind: Kind::Text { max_len: 128 },
        required: false,
    },
];

const EMPTY_SCHEMA: &[Field] = &[];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOp {
    Add,
    Remove,
    Get,
    List,
    Prepare,
    Verify,
    Uninstall,
    Launch,
    RunStatus,
    Stop,
    Stats,
}

/// Traduit une erreur du gestionnaire en erreur de protocole.
pub fn to_acs(e: GameError) -> AcsError {
    let msg = e.to_string();
    let code = match &e {
        GameError::InvalidId
        | GameError::InvalidTitle
        | GameError::InvalidRef
        | GameError::UnknownBackend(_) => Code::BadRequest,
        GameError::NotFound(_) => Code::NotFound,
        GameError::Conflict(_) => Code::Conflict,
        GameError::InvalidState { .. } | GameError::Busy(_) => Code::InvalidState,
        GameError::Backend(_) | GameError::Combined { .. } => Code::BackendError,
        GameError::Storage(_) | GameError::StateUnsaved { .. } => Code::Internal,
    };
    AcsError::new(code, msg)
}

/// Représentation JSON des statistiques durables d'un jeu.
///
/// Une valeur jamais mesurée est absente : aucune date ni aucun code de sortie n'est inventé. Les
/// mêmes identifiants servent à `OP_GAME_STATS` et aux informations complètes de `GAME_GET`/`GAME_LIST`.
pub fn stats_json(s: &GameStats) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(registry::F_PLAYTIME_SECS.to_owned(), json!(s.playtime_secs));
    m.insert(registry::F_SESSIONS.to_owned(), json!(s.sessions));
    if let Some(at) = s.last_launch_at {
        m.insert(registry::F_LAST_LAUNCH_AT.to_owned(), json!(at));
    }
    if let Some(at) = s.last_end_at {
        m.insert(registry::F_LAST_END_AT.to_owned(), json!(at));
    }
    if let Some(code) = s.last_exit_code {
        m.insert(registry::F_EXIT_CODE.to_owned(), json!(code));
    }
    m
}

/// Représentation JSON complète d'un jeu : informations, emplacement connu et statistiques.
pub fn game_json(g: &Game, location: Option<PathBuf>) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(registry::F_GAME_ID.to_owned(), json!(g.id));
    m.insert(registry::F_TITLE.to_owned(), json!(g.title));
    m.insert(registry::F_BACKEND.to_owned(), json!(g.backend));
    if let Some(r) = &g.backend_ref {
        m.insert(registry::F_BACKEND_REF.to_owned(), json!(r));
    }
    m.insert(registry::F_STATE.to_owned(), json!(g.state.as_str()));
    if let Some(loc) = location {
        m.insert(
            registry::F_LOCATION.to_owned(),
            json!(loc.to_string_lossy()),
        );
    }
    if let Some(err) = &g.last_error {
        m.insert(registry::F_ERROR.to_owned(), json!(err));
    }
    for (k, v) in stats_json(&g.stats) {
        m.insert(k, v);
    }
    m
}

/// Représentation protocolaire de l'état d'un processus.
pub fn run_json(st: &RunStatus) -> Value {
    let mut m = Map::new();
    m.insert(registry::F_RUN_STATE.to_owned(), json!(st.phase.as_str()));
    if let Some(pid) = st.pid {
        m.insert(registry::F_PID.to_owned(), json!(pid));
    }
    if let Some(started) = st.started_at {
        m.insert(registry::F_STARTED_AT.to_owned(), json!(started));
    }
    if let Some(code) = st.exit_code {
        m.insert(registry::F_EXIT_CODE.to_owned(), json!(code));
    }
    if let Some(message) = &st.message {
        m.insert(registry::F_ERROR.to_owned(), json!(message));
    }
    Value::Object(m)
}

fn str_field<'a>(payload: &'a Value, id: &str) -> Result<&'a str, AcsError> {
    payload
        .get(id)
        .and_then(Value::as_str)
        .ok_or_else(|| AcsError::new(Code::BadRequest, format!("champ {id} absent")))
}

pub struct GameHandler {
    op: GameOp,
    manager: Arc<GameManager>,
}

impl GameHandler {
    pub fn new(op: GameOp, manager: Arc<GameManager>) -> Self {
        Self { op, manager }
    }
}

impl Handler for GameHandler {
    fn op(&self) -> &'static str {
        match self.op {
            GameOp::Add => registry::OP_GAME_ADD,
            GameOp::Remove => registry::OP_GAME_REMOVE,
            GameOp::Get => registry::OP_GAME_GET,
            GameOp::List => registry::OP_GAME_LIST,
            GameOp::Prepare => registry::OP_GAME_PREPARE,
            GameOp::Verify => registry::OP_GAME_VERIFY,
            GameOp::Uninstall => registry::OP_GAME_UNINSTALL,
            GameOp::Launch => registry::OP_GAME_LAUNCH,
            GameOp::RunStatus => registry::OP_GAME_RUN_STATUS,
            GameOp::Stop => registry::OP_GAME_STOP,
            GameOp::Stats => registry::OP_GAME_STATS,
        }
    }

    fn level(&self) -> AccessLevel {
        // La bibliothèque appartient à l'utilisateur : toutes les opérations exigent au moins User.
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        match self.op {
            GameOp::Add => ADD_SCHEMA,
            GameOp::List => EMPTY_SCHEMA,
            _ => ID_SCHEMA,
        }
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let m = &self.manager;
        match self.op {
            GameOp::Add => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let title = str_field(payload, registry::F_TITLE)?;
                let backend = str_field(payload, registry::F_BACKEND)?;
                let backend_ref = payload.get(registry::F_BACKEND_REF).and_then(Value::as_str);
                let g = m.add(id, title, backend, backend_ref).map_err(to_acs)?;
                let loc = m.location(&g.id).map_err(to_acs)?;
                Ok(Value::Object(game_json(&g, loc)))
            }
            GameOp::Remove => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                m.remove(id).map_err(to_acs)?;
                Ok(Value::Null)
            }
            GameOp::Get => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let (g, loc) = m.get(id).map_err(to_acs)?;
                Ok(Value::Object(game_json(&g, loc)))
            }
            GameOp::List => {
                let games: Vec<Value> = m
                    .list()
                    .iter()
                    .map(|g| {
                        let loc = m.location(&g.id).ok().flatten();
                        Value::Object(game_json(g, loc))
                    })
                    .collect();
                let mut data = Map::new();
                data.insert(registry::F_GAMES.to_owned(), Value::Array(games));
                Ok(Value::Object(data))
            }
            GameOp::Prepare => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let g = m.prepare(id).map_err(to_acs)?;
                let loc = m.location(&g.id).map_err(to_acs)?;
                Ok(Value::Object(game_json(&g, loc)))
            }
            GameOp::Verify => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let (installed, g) = m.verify(id).map_err(to_acs)?;
                let loc = m.location(&g.id).map_err(to_acs)?;
                let mut data = game_json(&g, loc);
                data.insert(registry::F_INSTALLED.to_owned(), json!(installed));
                Ok(Value::Object(data))
            }
            GameOp::Uninstall => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let g = m.uninstall(id).map_err(to_acs)?;
                let loc = m.location(&g.id).map_err(to_acs)?;
                Ok(Value::Object(game_json(&g, loc)))
            }
            GameOp::Launch => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let st = m.launch(id).map_err(to_acs)?;
                Ok(run_json(&st))
            }
            GameOp::RunStatus => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let st = m.run_status(id).map_err(to_acs)?;
                Ok(run_json(&st))
            }
            GameOp::Stop => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let st = m.stop(id).map_err(to_acs)?;
                Ok(run_json(&st))
            }
            GameOp::Stats => {
                let id = str_field(payload, registry::F_GAME_ID)?;
                let stats = m.stats(id).map_err(to_acs)?;
                Ok(Value::Object(stats_json(&stats)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduction_des_erreurs() {
        assert_eq!(to_acs(GameError::InvalidId).code, Code::BadRequest);
        assert_eq!(to_acs(GameError::NotFound("x".into())).code, Code::NotFound);
        assert_eq!(to_acs(GameError::Conflict("x".into())).code, Code::Conflict);
        assert_eq!(
            to_acs(GameError::InvalidState {
                op: "verify",
                state: zos_games::GameState::Registered
            })
            .code,
            Code::InvalidState
        );
    }

    #[test]
    fn busy_et_erreurs_combinees_gardent_les_codes_existants() {
        use zos_games::{BackendError, LibraryError};
        assert_eq!(to_acs(GameError::Busy("x".into())).code, Code::InvalidState);
        let combined = GameError::Combined {
            backend: BackendError::Unavailable("b".into()),
            storage: LibraryError::Io(std::io::Error::other("s")),
        };
        let e = to_acs(combined);
        assert_eq!(e.code, Code::BackendError);
        assert!(e.message.contains("b") && e.message.contains("s"));
        let unsaved = GameError::StateUnsaved {
            op: "uninstall",
            storage: LibraryError::Io(std::io::Error::other("s")),
        };
        assert_eq!(to_acs(unsaved).code, Code::Internal);
    }

    #[test]
    fn schemas_distincts_par_operation() {
        let m = Arc::new(
            GameManager::open(std::env::temp_dir().join("zos-unused.json"), vec![]).unwrap(),
        );
        assert_eq!(GameHandler::new(GameOp::Add, m.clone()).schema().len(), 4);
        assert_eq!(GameHandler::new(GameOp::Get, m.clone()).schema().len(), 1);
        assert_eq!(GameHandler::new(GameOp::Stats, m.clone()).schema().len(), 1);
        assert!(GameHandler::new(GameOp::List, m).schema().is_empty());
    }

    #[test]
    fn statistiques_vides_sans_valeur_inventee() {
        let m = stats_json(&GameStats::default());
        assert_eq!(m[registry::F_PLAYTIME_SECS], json!(0));
        assert_eq!(m[registry::F_SESSIONS], json!(0));
        assert!(!m.contains_key(registry::F_LAST_LAUNCH_AT));
        assert!(!m.contains_key(registry::F_LAST_END_AT));
        assert!(!m.contains_key(registry::F_EXIT_CODE));
    }

    #[test]
    fn statistiques_rendues_avec_les_memes_identifiants() {
        let mut s = GameStats::default();
        s.record_launch(1_000);
        s.record_session(120, 1_120, Some(0));
        let m = stats_json(&s);
        assert_eq!(m[registry::F_PLAYTIME_SECS], json!(120));
        assert_eq!(m[registry::F_SESSIONS], json!(1));
        assert_eq!(m[registry::F_LAST_LAUNCH_AT], json!(1_000));
        assert_eq!(m[registry::F_LAST_END_AT], json!(1_120));
        assert_eq!(m[registry::F_EXIT_CODE], json!(0));
        // GAME_GET et GAME_LIST portent les mêmes champs que GAME_STATS.
        let g = Game {
            id: "celeste".into(),
            title: "Celeste".into(),
            backend: "native".into(),
            backend_ref: None,
            state: zos_games::GameState::Installed,
            last_error: None,
            revision: 1,
            stats: s,
        };
        let full = game_json(&g, None);
        for (k, v) in m {
            assert_eq!(full[&k], v, "champ {k}");
        }
    }

    #[test]
    fn statistiques_d_un_jeu_absent() {
        let m = Arc::new(
            GameManager::open(std::env::temp_dir().join("zos-unused-stats.json"), vec![]).unwrap(),
        );
        let h = GameHandler::new(GameOp::Stats, m);
        assert_eq!(h.schema().len(), 1);
        let e = h
            .handle(&json!({ registry::F_GAME_ID: "ghost" }))
            .unwrap_err();
        assert_eq!(e.code, Code::NotFound);
    }
}
