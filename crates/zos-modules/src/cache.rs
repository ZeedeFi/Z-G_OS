//! Cache à durée de vie limitée. Un seul rafraîchissement à la fois : les requêtes concurrentes
//! attendent le résultat au lieu de relancer une mesure coûteuse.

use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct TtlCache<T: Clone> {
    ttl: Duration,
    slot: Mutex<Option<(Instant, T)>>,
}

impl<T: Clone> TtlCache<T> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            slot: Mutex::new(None),
        }
    }

    /// Renvoie la valeur mise en cache si elle a moins de `ttl`, sinon appelle `refresh`.
    pub fn get_or_refresh<F: FnOnce() -> T>(&self, now: Instant, refresh: F) -> T {
        let mut slot = self.slot.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, value)) = slot.as_ref() {
            if now.saturating_duration_since(*at) < self.ttl {
                return value.clone();
            }
        }
        let value = refresh();
        *slot = Some((now, value.clone()));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn reutilise_la_valeur_dans_la_duree_de_vie() {
        let cache = TtlCache::new(Duration::from_secs(1));
        let calls = Cell::new(0);
        let t0 = Instant::now();
        let refresh = || {
            calls.set(calls.get() + 1);
            42
        };
        assert_eq!(cache.get_or_refresh(t0, refresh), 42);
        assert_eq!(
            cache.get_or_refresh(t0 + Duration::from_millis(500), refresh),
            42
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(
            cache.get_or_refresh(t0 + Duration::from_secs(2), refresh),
            42
        );
        assert_eq!(calls.get(), 2);
    }
}
