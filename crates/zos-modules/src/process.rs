//! ProcessList : processus les plus gourmands en mémoire, via sysinfo, avec cache à durée limitée.

use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use sysinfo::System;
use zos_acs::schema::{Field, Kind};
use zos_acs::{registry, AcsError};
use zos_dispatch::Handler;
use zos_security::AccessLevel;

use crate::cache::TtlCache;

const DEFAULT_LIMIT: usize = 20;
/// Durée pendant laquelle la liste des processus est réutilisée.
pub const PROCESS_CACHE_TTL: Duration = Duration::from_secs(2);

const SCHEMA: &[Field] = &[Field {
    id: registry::F_LIMIT,
    kind: Kind::Int { min: 1, max: 200 },
    required: false,
}];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub memory: u64,
}

/// Source des processus. Par défaut : sysinfo.
pub type ProcessSource = fn() -> Vec<ProcEntry>;

pub fn sysinfo_source() -> Vec<ProcEntry> {
    let mut sys = System::new();
    sys.refresh_processes();
    let mut procs: Vec<ProcEntry> = sys
        .processes()
        .values()
        .map(|p| ProcEntry {
            pid: p.pid().as_u32(),
            name: p.name().to_owned(),
            memory: p.memory(),
        })
        .collect();
    procs.sort_by(|a, b| b.memory.cmp(&a.memory).then(a.pid.cmp(&b.pid)));
    procs
}

pub struct ProcessList {
    cache: TtlCache<Vec<ProcEntry>>,
    source: ProcessSource,
}

impl ProcessList {
    pub fn new() -> Self {
        Self::with_source(PROCESS_CACHE_TTL, sysinfo_source)
    }

    pub fn with_source(ttl: Duration, source: ProcessSource) -> Self {
        Self {
            cache: TtlCache::new(ttl),
            source,
        }
    }
}

impl Default for ProcessList {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for ProcessList {
    fn op(&self) -> &'static str {
        registry::OP_PROCESS_LIST
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::User
    }

    fn schema(&self) -> &'static [Field] {
        SCHEMA
    }

    fn handle(&self, payload: &Value) -> Result<Value, AcsError> {
        let limit = payload
            .get(registry::F_LIMIT)
            .and_then(Value::as_u64)
            .map_or(DEFAULT_LIMIT, |n| n as usize);

        let entries = self.cache.get_or_refresh(Instant::now(), self.source);

        let list: Vec<Value> = entries
            .iter()
            .take(limit)
            .map(|e| {
                let mut m = Map::new();
                m.insert(registry::F_PID.to_owned(), json!(e.pid));
                m.insert(registry::F_NAME.to_owned(), json!(e.name));
                m.insert(registry::F_MEMORY.to_owned(), json!(e.memory));
                Value::Object(m)
            })
            .collect();

        let mut data = Map::new();
        data.insert(registry::F_PROCESSES.to_owned(), Value::Array(list));
        Ok(Value::Object(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::OnceLock;

    /// Compteur d'appels de la source de test.
    static TEST_CALLS: OnceLock<AtomicUsize> = OnceLock::new();

    fn counting_source() -> Vec<ProcEntry> {
        let c = TEST_CALLS.get_or_init(|| AtomicUsize::new(0));
        c.fetch_add(1, Ordering::SeqCst);
        vec![
            ProcEntry {
                pid: 1,
                name: "a".into(),
                memory: 300,
            },
            ProcEntry {
                pid: 2,
                name: "b".into(),
                memory: 200,
            },
            ProcEntry {
                pid: 3,
                name: "c".into(),
                memory: 100,
            },
        ]
    }

    #[test]
    fn cache_evite_les_mesures_repetees() {
        let before = TEST_CALLS
            .get_or_init(|| AtomicUsize::new(0))
            .load(Ordering::SeqCst);
        let p = ProcessList::with_source(Duration::from_secs(60), counting_source);
        for _ in 0..5 {
            let v = p.handle(&json!({ registry::F_LIMIT: 2 })).unwrap();
            assert_eq!(v[registry::F_PROCESSES].as_array().unwrap().len(), 2);
        }
        let after = TEST_CALLS.get().unwrap().load(Ordering::SeqCst);
        assert_eq!(after - before, 1, "une seule mesure pour cinq requêtes");
    }

    #[test]
    fn limite_appliquee_apres_le_cache() {
        let p = ProcessList::with_source(Duration::from_secs(60), counting_source);
        let v = p.handle(&Value::Null).unwrap();
        let list = v[registry::F_PROCESSES].as_array().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0][registry::F_PID], 1);
    }

    #[test]
    fn processus_reels_disponibles() {
        let p = ProcessList::new();
        let v = p.handle(&json!({ registry::F_LIMIT: 5 })).unwrap();
        assert!(!v[registry::F_PROCESSES].as_array().unwrap().is_empty());
    }
}
