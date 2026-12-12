//! Opérations de bibliothèque de jeux via ACS, sur socket Unix réel, avec handshake et canal chiffré.

mod common;

use std::fs;

use serde_json::{json, Value};
use zos_acs::{registry, Code};
use zos_transport::server::Limits;

fn code(r: &zos_acs::Response) -> &str {
    &r.code
}

#[tokio::test]
async fn cycle_de_vie_complet_via_acs() {
    let (socket, kp) = common::start("games-cycle", Limits::default()).await;
    let data = socket.parent().unwrap().join("data");
    let mut c = common::connect(&socket, &kp).await;

    // Ajout
    let r = c
        .call(
            registry::OP_GAME_ADD,
            json!({
                registry::F_GAME_ID: "celeste",
                registry::F_TITLE: "Celeste",
                registry::F_BACKEND: "native",
            }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.data[registry::F_STATE], "registered");

    // Lecture : emplacement connu, confiné à la racine des jeux
    let r = c
        .call(
            registry::OP_GAME_GET,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    let loc = r.data[registry::F_LOCATION].as_str().unwrap();
    assert_eq!(loc, data.join("games").join("celeste").to_string_lossy());

    // Préparation
    let r = c
        .call(
            registry::OP_GAME_PREPARE,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.data[registry::F_STATE], "prepared");

    // Vérification : pas encore de contenu
    let r = c
        .call(
            registry::OP_GAME_VERIFY,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.data[registry::F_INSTALLED], false);

    // Contenu posé à la main, puis vérification
    fs::write(data.join("games").join("celeste").join("Celeste.bin"), b"x").unwrap();
    let r = c
        .call(
            registry::OP_GAME_VERIFY,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.data[registry::F_INSTALLED], true);
    assert_eq!(r.data[registry::F_STATE], "installed");

    // Retrait refusé tant que le jeu est installé
    let r = c
        .call(
            registry::OP_GAME_REMOVE,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_INVALID_STATE);

    // Désinstallation
    let r = c
        .call(
            registry::OP_GAME_UNINSTALL,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.data[registry::F_STATE], "registered");
    assert!(!data.join("games").join("celeste").exists());

    // Retrait de la bibliothèque
    let r = c
        .call(
            registry::OP_GAME_REMOVE,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    let r = c
        .call(
            registry::OP_GAME_GET,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_NOT_FOUND);
}

#[tokio::test]
async fn doublons_et_entrees_invalides_via_acs() {
    let (socket, kp) = common::start("games-invalid", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let add = |id: &str| {
        json!({
            registry::F_GAME_ID: id,
            registry::F_TITLE: "T",
            registry::F_BACKEND: "native",
        })
    };

    assert_eq!(
        code(&c.call(registry::OP_GAME_ADD, add("dup")).await.unwrap()),
        registry::C_OK
    );
    assert_eq!(
        code(&c.call(registry::OP_GAME_ADD, add("dup")).await.unwrap()),
        registry::C_CONFLICT
    );
    assert_eq!(
        code(&c.call(registry::OP_GAME_ADD, add("../evil")).await.unwrap()),
        registry::C_BAD_REQUEST
    );
    assert_eq!(
        code(
            &c.call(registry::OP_GAME_ADD, add("Majuscule"))
                .await
                .unwrap()
        ),
        registry::C_BAD_REQUEST
    );
    // Champ requis absent et champ inconnu
    assert_eq!(
        code(
            &c.call(registry::OP_GAME_ADD, json!({ registry::F_GAME_ID: "x" }))
                .await
                .unwrap()
        ),
        registry::C_BAD_REQUEST
    );
    let mut extra = add("extra");
    extra["NOTANID1"] = json!(1);
    assert_eq!(
        code(&c.call(registry::OP_GAME_ADD, extra).await.unwrap()),
        registry::C_BAD_REQUEST
    );
    // Backend inconnu
    let mut steam = add("steamgame");
    steam[registry::F_BACKEND] = json!("steam");
    assert_eq!(
        code(&c.call(registry::OP_GAME_ADD, steam).await.unwrap()),
        registry::C_BAD_REQUEST
    );
}

#[tokio::test]
async fn operations_sur_jeu_absent_et_mauvaise_transition() {
    let (socket, kp) = common::start("games-states", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let id = json!({ registry::F_GAME_ID: "ghost" });
    assert_eq!(
        code(&c.call(registry::OP_GAME_PREPARE, id.clone()).await.unwrap()),
        registry::C_NOT_FOUND
    );
    assert_eq!(
        code(&c.call(registry::OP_GAME_VERIFY, id.clone()).await.unwrap()),
        registry::C_NOT_FOUND
    );
    assert_eq!(
        code(&c.call(registry::OP_GAME_UNINSTALL, id).await.unwrap()),
        registry::C_NOT_FOUND
    );

    c.call(
        registry::OP_GAME_ADD,
        json!({
            registry::F_GAME_ID: "fresh", registry::F_TITLE: "F", registry::F_BACKEND: "native"
        }),
    )
    .await
    .unwrap();
    // Désinstaller un jeu jamais préparé : transition interdite.
    assert_eq!(
        code(
            &c.call(
                registry::OP_GAME_UNINSTALL,
                json!({ registry::F_GAME_ID: "fresh" })
            )
            .await
            .unwrap()
        ),
        registry::C_INVALID_STATE
    );
}

#[tokio::test]
async fn lutris_enregistrable_mais_operations_signalees() {
    let (socket, kp) = common::start("games-lutris", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c
        .call(
            registry::OP_GAME_ADD,
            json!({
                registry::F_GAME_ID: "ori",
                registry::F_TITLE: "Ori",
                registry::F_BACKEND: "lutris",
                registry::F_BACKEND_REF: "ori-and-the-blind-forest",
            }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert!(
        r.data.get(registry::F_LOCATION).is_none(),
        "emplacement géré par Lutris"
    );

    let r = c
        .call(
            registry::OP_GAME_PREPARE,
            json!({ registry::F_GAME_ID: "ori" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_BACKEND_ERROR);
    assert_eq!(r.data, Value::Null);
}

#[tokio::test]
async fn liste_des_jeux() {
    let (socket, kp) = common::start("games-list", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;
    for id in ["alpha", "beta"] {
        c.call(
            registry::OP_GAME_ADD,
            json!({
                registry::F_GAME_ID: id, registry::F_TITLE: id, registry::F_BACKEND: "native"
            }),
        )
        .await
        .unwrap();
    }
    let r = c.call(registry::OP_GAME_LIST, Value::Null).await.unwrap();
    assert_eq!(r.code, registry::C_OK);
    let games = r.data[registry::F_GAMES].as_array().unwrap();
    assert_eq!(games.len(), 2);
    assert_eq!(games[0][registry::F_GAME_ID], "alpha");
}

/// Bibliothèque v3 avec un jeu à deux sessions comptabilisées et un jeu sans aucune statistique.
const LIBRARY_SEED: &str = r#"{
  "kind": "z-games-library",
  "version": 3,
  "games": [
    {"id":"celeste","title":"Celeste","backend":"native","backend_ref":null,
     "state":"installed","last_error":null,"revision":3,
     "stats":{"playtime_secs":150,"sessions":2,"last_launch_at":2000,
              "last_end_at":2030,"last_exit_code":0}},
    {"id":"neuf","title":"Neuf","backend":"native","backend_ref":null,
     "state":"registered","last_error":null,"revision":0,
     "stats":{"playtime_secs":0,"sessions":0}}
  ]
}"#;

#[tokio::test]
async fn statistiques_durables_lues_depuis_le_fichier() {
    let (socket, kp) =
        common::start_with_library("games-stats", Limits::default(), Some(LIBRARY_SEED)).await;
    let mut c = common::connect(&socket, &kp).await;

    // Jeu à plusieurs sessions : toutes les valeurs viennent du fichier, aucune n'est recalculée.
    let r = c
        .call(
            registry::OP_GAME_STATS,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.data[registry::F_PLAYTIME_SECS], 150);
    assert_eq!(r.data[registry::F_SESSIONS], 2);
    assert_eq!(r.data[registry::F_LAST_LAUNCH_AT], 2000);
    assert_eq!(r.data[registry::F_LAST_END_AT], 2030);
    assert_eq!(r.data[registry::F_EXIT_CODE], 0);

    // Jeu sans statistiques : zéros, et aucune date ni code inventés.
    let r = c
        .call(
            registry::OP_GAME_STATS,
            json!({ registry::F_GAME_ID: "neuf" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.data[registry::F_PLAYTIME_SECS], 0);
    assert_eq!(r.data[registry::F_SESSIONS], 0);
    assert!(r.data.get(registry::F_LAST_LAUNCH_AT).is_none());
    assert!(r.data.get(registry::F_LAST_END_AT).is_none());
    assert!(r.data.get(registry::F_EXIT_CODE).is_none());
}

#[tokio::test]
async fn informations_completes_portent_les_memes_statistiques() {
    let (socket, kp) =
        common::start_with_library("games-stats-full", Limits::default(), Some(LIBRARY_SEED)).await;
    let mut c = common::connect(&socket, &kp).await;

    let stats = c
        .call(
            registry::OP_GAME_STATS,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    let full = c
        .call(
            registry::OP_GAME_GET,
            json!({ registry::F_GAME_ID: "celeste" }),
        )
        .await
        .unwrap();
    assert_eq!(full.code, registry::C_OK);
    assert_eq!(full.data[registry::F_TITLE], "Celeste");
    for (field, value) in stats.data.as_object().unwrap() {
        assert_eq!(&full.data[field], value, "champ {field}");
    }

    // La liste porte aussi les statistiques de chaque jeu.
    let list = c.call(registry::OP_GAME_LIST, Value::Null).await.unwrap();
    let games = list.data[registry::F_GAMES].as_array().unwrap();
    let neuf = games
        .iter()
        .find(|g| g[registry::F_GAME_ID] == "neuf")
        .unwrap();
    assert_eq!(neuf[registry::F_SESSIONS], 0);
    assert!(neuf.get(registry::F_LAST_END_AT).is_none());
}

#[tokio::test]
async fn statistiques_d_un_jeu_inexistant_et_demandes_invalides() {
    let (socket, kp) = common::start("games-stats-errors", Limits::default()).await;
    let mut c = common::connect(&socket, &kp).await;

    let r = c
        .call(
            registry::OP_GAME_STATS,
            json!({ registry::F_GAME_ID: "ghost" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_NOT_FOUND);
    assert_eq!(r.data, Value::Null);

    // Champ requis absent, champ inconnu, identifiant mal formé, charge utile non objet.
    for payload in [
        json!({}),
        json!({ registry::F_GAME_ID: "ghost", "NOTANID1": 1 }),
        json!({ registry::F_GAME_ID: "a".repeat(65) }),
        json!([]),
    ] {
        let r = c
            .call(registry::OP_GAME_STATS, payload.clone())
            .await
            .unwrap();
        assert_eq!(r.code, registry::C_BAD_REQUEST, "{payload}");
    }
}

#[tokio::test]
async fn statistiques_conservees_apres_redemarrage() {
    let (socket, kp) = common::start("games-stats-restart", Limits::default()).await;
    let data = socket.parent().unwrap().join("data");
    let mut c = common::connect(&socket, &kp).await;
    c.call(
        registry::OP_GAME_ADD,
        json!({
            registry::F_GAME_ID: "doom", registry::F_TITLE: "Doom", registry::F_BACKEND: "native"
        }),
    )
    .await
    .unwrap();
    let before = c.call(registry::OP_GAME_LIST, Value::Null).await.unwrap();
    assert_eq!(before.data[registry::F_GAMES][0][registry::F_SESSIONS], 0);

    // Le fichier écrit par le serveur reste lisible et redevient la source au démarrage suivant.
    let text = fs::read_to_string(data.join("library.json")).unwrap();
    assert!(text.contains("\"kind\": \"z-games-library\""));
    let (socket, kp) =
        common::start_with_library("games-stats-reload", Limits::default(), Some(&text)).await;
    let mut c = common::connect(&socket, &kp).await;
    let r = c
        .call(
            registry::OP_GAME_STATS,
            json!({ registry::F_GAME_ID: "doom" }),
        )
        .await
        .unwrap();
    assert_eq!(r.code, registry::C_OK);
    assert_eq!(r.data[registry::F_SESSIONS], 0);
    assert_eq!(r.data[registry::F_PLAYTIME_SECS], 0);
}

#[test]
fn codes_d_erreur_distincts() {
    // Les nouveaux codes ont des identifiants distincts de tous les autres.
    let ids = [
        Code::NotFound.id(),
        Code::Conflict.id(),
        Code::InvalidState.id(),
        Code::BackendError.id(),
    ];
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), 4);
}
