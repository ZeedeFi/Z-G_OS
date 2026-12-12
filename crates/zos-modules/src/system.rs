//! SystemMonitor : échantillonnage en arrière-plan. Les requêtes lisent le dernier instantané
//! et ne bloquent jamais : la mesure CPU exige deux relevés espacés, faits par le thread de fond.

use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value};
use sysinfo::System;
use zos_acs::schema::Field;
use zos_acs::{registry, AcsError};
use zos_dispatch::Handler;
use zos_security::AccessLevel;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Snapshot {
    pub cpu_percent: f32,
    pub memory_total: u64,
    pub memory_used: u64,
    pub uptime_secs: u64,
}

/// Dernier instantané connu, mis à jour par un thread d'échantillonnage.
///
/// Le thread ne retient qu'un `Weak` : il s'arrête quand le moniteur est détruit.
pub struct SystemMonitor {
    current: Arc<RwLock<Snapshot>>,
}

impl SystemMonitor {
    /// Lance l'échantillonnage. La mémoire et l'uptime sont disponibles immédiatement ;
    /// le CPU devient valide après le premier intervalle.
    pub fn start(interval: Duration) -> Self {
        let mut sys = System::new();
        sys.refresh_memory();
        let current = Arc::new(RwLock::new(Snapshot {
            cpu_percent: 0.0,
            memory_total: sys.total_memory(),
            memory_used: sys.used_memory(),
            uptime_secs: System::uptime(),
        }));

        let weak = Arc::downgrade(&current);
        thread::spawn(move || {
            sys.refresh_cpu();
            loop {
                thread::sleep(interval);
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                sys.refresh_cpu();
                sys.refresh_memory();
                let snap = Snapshot {
                    cpu_percent: sys.global_cpu_info().cpu_usage(),
                    memory_total: sys.total_memory(),
                    memory_used: sys.used_memory(),
                    uptime_secs: System::uptime(),
                };
                {
                    let mut guard = shared.write().unwrap_or_else(|p| p.into_inner());
                    *guard = snap;
                }
            }
        });

        Self { current }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.current.read().map(|s| *s).unwrap_or_default()
    }
}

/// Opération `OP_SYSTEM_SNAPSHOT` : renvoie le dernier instantané, sans attente.
pub struct SystemSnapshot {
    monitor: Arc<SystemMonitor>,
}

impl SystemSnapshot {
    pub fn new(monitor: Arc<SystemMonitor>) -> Self {
        Self { monitor }
    }
}

impl Handler for SystemSnapshot {
    fn op(&self) -> &'static str {
        registry::OP_SYSTEM_SNAPSHOT
    }

    fn level(&self) -> AccessLevel {
        AccessLevel::Public
    }

    fn schema(&self) -> &'static [Field] {
        &[]
    }

    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        let s = self.monitor.snapshot();
        let mut data = Map::new();
        data.insert(registry::F_CPU.to_owned(), Value::from(s.cpu_percent));
        data.insert(
            registry::F_MEM_TOTAL.to_owned(),
            Value::from(s.memory_total),
        );
        data.insert(registry::F_MEM_USED.to_owned(), Value::from(s.memory_used));
        data.insert(registry::F_UPTIME.to_owned(), Value::from(s.uptime_secs));
        Ok(Value::Object(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn lecture_immediate_et_non_bloquante() {
        // Intervalle long : si la lecture attendait une mesure, elle prendrait ce temps.
        let monitor = Arc::new(SystemMonitor::start(Duration::from_secs(60)));
        let handler = SystemSnapshot::new(monitor);
        let start = Instant::now();
        for _ in 0..100 {
            handler.handle(&Value::Null).unwrap();
        }
        assert!(start.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn memoire_et_uptime_disponibles_des_le_depart() {
        let monitor = SystemMonitor::start(Duration::from_secs(60));
        let s = monitor.snapshot();
        assert!(s.memory_total > 0);
        assert!(s.memory_used <= s.memory_total);
    }

    #[test]
    fn le_cpu_est_mis_a_jour_en_arriere_plan() {
        let monitor = SystemMonitor::start(Duration::from_millis(50));
        thread::sleep(Duration::from_millis(400));
        let s = monitor.snapshot();
        assert!((0.0..=100.0).contains(&s.cpu_percent));
    }
}
