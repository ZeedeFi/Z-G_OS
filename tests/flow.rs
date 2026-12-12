//! Tests de bout en bout : trame brute -> validation -> sécurité -> handler -> réponse.

use serde_json::Value;
use zos_acs::{registry, AcsError, Request, Response, PROTOCOL_VERSION};
use zos_dispatch::{Dispatcher, Handler, Session};
use zos_security::AccessLevel;

const NOW: u64 = 1_700_000_000;

fn frame(op: &str, seq: u64, ts: u64) -> String {
    serde_json::to_string(&Request {
        version: PROTOCOL_VERSION,
        op: op.to_owned(),
        request_id: format!("req-{seq}"),
        sequence: seq,
        timestamp: ts,
        payload: Value::Null,
    })
    .unwrap()
}

fn run(d: &Dispatcher, s: &mut Session, raw: &str) -> Response {
    d.handle_frame(raw, s, NOW)
}

fn dispatcher() -> Dispatcher {
    let mut dir = std::env::temp_dir();
    dir.push(format!(
        "zos-flow-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let cfg = zos_modules::ModuleConfig { data_dir: dir };
    zos_modules::default_dispatcher(&cfg).unwrap()
}

static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[test]
fn ping_repond_ok_et_repete_l_identifiant() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let r = run(&d, &mut s, &frame(registry::OP_PING, 1, NOW));
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.request_id, "req-1");
    assert!(r.error.is_none());
}

#[test]
fn instantane_systeme_renvoie_les_champs_du_registre() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let r = run(&d, &mut s, &frame(registry::OP_SYSTEM_SNAPSHOT, 1, NOW));
    assert_eq!(r.code, registry::C_OK);
    let data = r.data.as_object().expect("données attendues");
    assert!(data[registry::F_MEM_TOTAL].as_u64().unwrap() > 0);
    assert!(data.contains_key(registry::F_CPU));
    assert!(data.contains_key(registry::F_MEM_USED));
    assert!(data.contains_key(registry::F_UPTIME));
}

#[test]
fn operation_inconnue() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let r = run(&d, &mut s, &frame("ZZZZZZZZ", 1, NOW));
    assert_eq!(r.code, registry::C_UNKNOWN_OP);
}

#[test]
fn rejeu_refuse_le_second_envoi() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let raw = frame(registry::OP_PING, 7, NOW);
    assert_eq!(run(&d, &mut s, &raw).code, registry::C_OK);
    assert_eq!(run(&d, &mut s, &raw).code, registry::C_REPLAY);
}

#[test]
fn horodatage_perime_refuse_sans_consommer_la_sequence() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let perime = frame(registry::OP_PING, 3, NOW - 3600);
    assert_eq!(run(&d, &mut s, &perime).code, registry::C_TIMESTAMP);
    // La même séquence, avec un horodatage valide, reste acceptée.
    let valide = frame(registry::OP_PING, 3, NOW);
    assert_eq!(run(&d, &mut s, &valide).code, registry::C_OK);
}

#[test]
fn trame_non_json_renvoie_une_erreur_sans_identifiant() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let r = run(&d, &mut s, "{pas du json");
    assert_eq!(r.code, registry::C_BAD_REQUEST);
    assert_eq!(r.request_id, "");
    assert!(r.error.is_some());
}

#[test]
fn version_inconnue_refusee() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let raw = serde_json::to_string(&Request {
        version: 99,
        op: registry::OP_PING.to_owned(),
        request_id: "v2".to_owned(),
        sequence: 1,
        timestamp: NOW,
        payload: Value::Null,
    })
    .unwrap();
    assert_eq!(run(&d, &mut s, &raw).code, registry::C_VERSION_UNSUPPORTED);
}

/// Handler de test réservé aux appelants privilégiés, branché sur un identifiant du registre.
struct PrivilegedOnly;

impl Handler for PrivilegedOnly {
    fn op(&self) -> &'static str {
        registry::OP_SYSTEM_SNAPSHOT
    }
    fn level(&self) -> AccessLevel {
        AccessLevel::Privileged
    }
    fn schema(&self) -> &'static [zos_acs::schema::Field] {
        &[]
    }
    fn handle(&self, _payload: &Value) -> Result<Value, AcsError> {
        Ok(Value::Bool(true))
    }
}

#[test]
fn niveau_insuffisant_refuse_puis_accepte_avec_le_bon_niveau() {
    let mut d = Dispatcher::new();
    d.register(Box::new(PrivilegedOnly)).unwrap();

    let mut user = Session::new(AccessLevel::User);
    let r = run(&d, &mut user, &frame(registry::OP_SYSTEM_SNAPSHOT, 1, NOW));
    assert_eq!(r.code, registry::C_UNAUTHORIZED);

    let mut admin = Session::new(AccessLevel::Privileged);
    let r = run(&d, &mut admin, &frame(registry::OP_SYSTEM_SNAPSHOT, 1, NOW));
    assert_eq!(r.code, registry::C_OK);
}

#[test]
fn enregistrement_en_double_refuse() {
    let mut d = Dispatcher::new();
    d.register(Box::new(PrivilegedOnly)).unwrap();
    assert!(d.register(Box::new(PrivilegedOnly)).is_err());
}

#[test]
fn reponse_utilise_les_identifiants_du_registre() {
    let d = dispatcher();
    let mut s = Session::new(AccessLevel::User);
    let r = run(&d, &mut s, &frame(registry::OP_PING, 1, NOW));
    let v = serde_json::to_value(&r).unwrap();
    let obj = v.as_object().unwrap();
    assert!(obj.contains_key(registry::F_CODE));
    assert!(obj.contains_key(registry::F_REQUEST_ID));
}
