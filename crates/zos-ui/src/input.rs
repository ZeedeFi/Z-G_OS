//! Lecture de la manette sur un thread dédié, sans dépendance vers l'UI.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

use gilrs::{EventType, Gilrs};

use crate::actions::{action_from_gilrs, Action};

/// Message envoyé du thread manette vers l'application.
#[derive(Debug, Clone)]
pub enum InputMessage {
    Action(Action),
    Gamepad(String),
    Error(String),
}

/// Démarre le thread de lecture et renvoie le récepteur des messages.
pub fn spawn_gamepad() -> Receiver<InputMessage> {
    let (tx, rx) = channel();
    thread::Builder::new()
        .name("zos-ui-gamepad".to_owned())
        .spawn(move || run(tx))
        .expect("lancement du thread manette");
    rx
}

fn run(tx: Sender<InputMessage>) {
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(err) => {
            let _ = tx.send(InputMessage::Error(format!("manette indisponible : {err}")));
            return;
        }
    };

    for (_, gamepad) in gilrs.gamepads() {
        let _ = tx.send(InputMessage::Gamepad(gamepad.name().to_owned()));
    }

    loop {
        let mut had_event = false;
        while let Some(event) = gilrs.next_event() {
            had_event = true;
            if matches!(event.event, EventType::Connected) {
                let gamepad = gilrs.gamepad(event.id);
                let _ = tx.send(InputMessage::Gamepad(gamepad.name().to_owned()));
            }
            if let Some(action) = action_from_gilrs(&event) {
                let _ = tx.send(InputMessage::Action(action));
            }
        }
        // Sans manette, on dort 20 ms : aucun busy-loop, GPU et CPU préservés.
        if !had_event {
            thread::sleep(Duration::from_millis(20));
        }
    }
}
