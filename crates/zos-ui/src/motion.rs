//! Primitives d'animation événementielles. Aucune boucle continue : l'appelant ne demande un
//! repaint que tant qu'une interpolation est active.

use std::time::{Duration, Instant};

/// Interpolation Cubic-bezier-like (approximation simple, CPU négligeable).
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Valeur animée entre deux positions, avec durée et horodatage.
#[derive(Debug, Clone)]
pub struct Tween {
    from: f32,
    to: f32,
    duration: Duration,
    started: Option<Instant>,
}

impl Tween {
    pub fn new(value: f32, duration_secs: f32) -> Self {
        Self {
            from: value,
            to: value,
            duration: Duration::from_secs_f32(duration_secs.max(0.016)),
            started: None,
        }
    }

    /// Lance une transition vers `target`. Renvoie `true` si une nouvelle transition a démarré.
    pub fn to(&mut self, target: f32, now: Instant) -> bool {
        if (self.to - target).abs() < f32::EPSILON {
            return false;
        }
        self.from = self.value(now);
        self.to = target;
        self.started = Some(now);
        true
    }

    pub fn value(&self, now: Instant) -> f32 {
        match self.started {
            None => self.to,
            Some(start) => {
                let t = now.duration_since(start).as_secs_f32() / self.duration.as_secs_f32();
                self.from + (self.to - self.from) * ease_out_cubic(t)
            }
        }
    }

    pub fn is_running(&self, now: Instant) -> bool {
        match self.started {
            None => false,
            Some(start) => now.duration_since(start) < self.duration,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_aux_bornes() {
        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tween_sans_transition_est_au_repos() {
        let now = Instant::now();
        let t = Tween::new(3.0, 0.5);
        assert!((t.value(now) - 3.0).abs() < 1e-6);
        assert!(!t.is_running(now));
    }

    #[test]
    fn tween_transitionne_puis_se_termine() {
        let now = Instant::now();
        let mut t = Tween::new(0.0, 0.2);
        assert!(t.to(10.0, now));
        assert!(t.is_running(now));
        assert!((t.value(now) - 0.0).abs() < 1e-6);
        assert!(!t.is_running(now + Duration::from_millis(250)));
        assert!((t.value(now + Duration::from_millis(250)) - 10.0).abs() < 1e-6);
    }
}
