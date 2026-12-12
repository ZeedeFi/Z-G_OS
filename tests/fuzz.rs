//! Fuzzing par propriétés (proptest) : le parseur ACS, les schémas, le framing et le trousseau ne doivent
//! jamais paniquer sur une entrée arbitraire, et les requêtes valides doivent survivre à un aller-retour.
//!
//! Note : ce n'est pas un fuzzing guidé par la couverture (cargo-fuzz exige un toolchain nightly, indisponible
//! dans cet environnement). Les tests génèrent des entrées aléatoires et mutées en grand nombre.

use proptest::prelude::*;
use serde_json::Value;
use zos_acs::{parse_request, registry, Request, PROTOCOL_VERSION};
use zos_transport::frame::{read_frame, MAX_FRAME};
use zos_transport::{AUTH_SCHEMA, HELLO_SCHEMA};

fn valid_request_json(seq: u64, ts: u64, id: &str) -> String {
    serde_json::to_string(&Request {
        version: PROTOCOL_VERSION,
        op: registry::OP_PING.to_owned(),
        request_id: id.to_owned(),
        sequence: seq,
        timestamp: ts,
        payload: Value::Null,
    })
    .unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn parseur_acs_ne_panique_jamais(s in ".*") {
        let _ = parse_request(&s);
    }

    #[test]
    fn parseur_acs_ne_panique_pas_sur_json_arbitraire(v in arbitrary_json()) {
        let _ = parse_request(&v.to_string());
    }

    #[test]
    fn requete_valide_survit_a_un_aller_retour(
        seq in any::<u64>(),
        ts in any::<u64>(),
        id in "[!-~]{1,64}",
    ) {
        let raw = valid_request_json(seq, ts, &id);
        let parsed = parse_request(&raw).unwrap();
        prop_assert_eq!(parsed.sequence, seq);
        prop_assert_eq!(parsed.request_id, id);
    }

    #[test]
    fn mutation_d_une_requete_valide_ne_panique_pas(
        pos in any::<usize>(),
        byte in any::<u8>(),
    ) {
        let mut bytes = valid_request_json(1, 1_700_000_000, "fuzz").into_bytes();
        let i = pos % bytes.len();
        bytes[i] = byte;
        if let Ok(s) = String::from_utf8(bytes) {
            let _ = parse_request(&s);
        }
    }

    #[test]
    fn schemas_de_handshake_ne_paniquent_pas(v in arbitrary_json()) {
        let _ = zos_acs::schema::validate(HELLO_SCHEMA, &v);
        let _ = zos_acs::schema::validate(AUTH_SCHEMA, &v);
    }

    #[test]
    fn framing_ne_panique_pas_et_respecte_la_limite(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let mut slice: &[u8] = &data;
            if let Ok(frame) = read_frame(&mut slice).await {
                prop_assert!(frame.len() <= MAX_FRAME);
            }
            Ok::<(), TestCaseError>(())
        })?;
    }

    #[test]
    fn trousseau_ne_panique_pas_sur_contenu_arbitraire(content in ".*") {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-fuzz-keyring-{}", std::process::id()));
        std::fs::write(&p, content.as_bytes()).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let _ = zos_crypto::Keyring::load(&p);
        let _ = std::fs::remove_file(&p);
    }
}

/// Génère du JSON arbitraire, borné en profondeur.
fn arbitrary_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(Value::from),
        ".{0,32}".prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 32, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            proptest::collection::hash_map("[A-Z0-9]{0,9}", inner, 0..4)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}
