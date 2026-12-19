//! Registre ACS. GÉNÉRÉ par acs/gen_registry.py à partir de acs/registry.tsv : ne pas éditer à la main.
//! Un identifiant a une signification fixe ; un identifiant retiré ne doit jamais être réutilisé.

// Opérations
pub const OP_PING: &str = "H996SCUJ";
pub const OP_SYSTEM_SNAPSHOT: &str = "KT736EDM";
pub const OP_HANDSHAKE_HELLO: &str = "PVC4LRBB";
pub const OP_HANDSHAKE_AUTH: &str = "A6PH959Z";
pub const OP_PROCESS_LIST: &str = "KGE9DTQF";
pub const OP_STORAGE_LIST: &str = "HVW0N58L";
pub const OP_GAME_ADD: &str = "G53MGCU2";
pub const OP_GAME_REMOVE: &str = "SD6G386X";
pub const OP_GAME_GET: &str = "QPWXHIUL";
pub const OP_GAME_LIST: &str = "XVBD81FZ";
pub const OP_GAME_PREPARE: &str = "L1UPXEVT";
pub const OP_GAME_VERIFY: &str = "HDHTFYJQ";
pub const OP_GAME_UNINSTALL: &str = "Y4DZW42U";
pub const OP_LUTRIS_STATUS: &str = "K2NTOPOF";
pub const OP_LUTRIS_GAMES: &str = "CBOPEEZ8";
pub const OP_GAME_LAUNCH: &str = "ZOEUDAAD";
pub const OP_GAME_RUN_STATUS: &str = "ODOERVGX";
pub const OP_GAME_STOP: &str = "Y5QNKXC2";
pub const OP_GAME_STATS: &str = "FR9RHYL6";
pub const OP_LUTRIS_GAME_CONFIG: &str = "X7SCSMIW";
pub const OP_LUTRIS_GAME_CONFIG_SET: &str = "S2MK5EFQ";
pub const OP_LUTRIS_GAME_RENAME: &str = "SDHEQWI8";
pub const OP_LUTRIS_INVENTORY: &str = "Z1BTRU74";
pub const OP_LUTRIS_GAME_DETAILS: &str = "XUWETROL";

// Champs
pub const F_VERSION: &str = "T1NYFR0Y";
pub const F_OP: &str = "ZBSJNPVA";
pub const F_REQUEST_ID: &str = "FM6EPY2G";
pub const F_SEQUENCE: &str = "U2TSJNDK";
pub const F_TIMESTAMP: &str = "WSIKXH6D";
pub const F_PAYLOAD: &str = "M8H3WN1A";
pub const F_CODE: &str = "O61LIB76";
pub const F_ERROR: &str = "ACK23R9V";
pub const F_DATA: &str = "Z9RNKVNI";
pub const F_CPU: &str = "NQEUT83C";
pub const F_MEM_TOTAL: &str = "OBPR0MUM";
pub const F_MEM_USED: &str = "HEFAS2ZL";
pub const F_UPTIME: &str = "CZCOSK5I";
pub const F_PUBKEY: &str = "E64HTOE8";
pub const F_NONCE: &str = "OM9I97OI";
pub const F_MAC: &str = "G6SYCUJY";
pub const F_LIMIT: &str = "PB6TPL4T";
pub const F_PROCESSES: &str = "FK5ZRCG0";
pub const F_PID: &str = "KR412OAW";
pub const F_NAME: &str = "EKKHLZMI";
pub const F_MEMORY: &str = "CZPSS52L";
pub const F_DISKS: &str = "D8K6JQPB";
pub const F_MOUNT: &str = "FZYIV0DC";
pub const F_TOTAL: &str = "Z1LT6X5E";
pub const F_AVAILABLE: &str = "BDE9X3XX";
pub const F_KEYID: &str = "YLNF6PHO";
pub const F_GAME_ID: &str = "GKG80YIL";
pub const F_TITLE: &str = "Y1GICSCY";
pub const F_BACKEND: &str = "HDOH0FHP";
pub const F_BACKEND_REF: &str = "P5PYXTRS";
pub const F_STATE: &str = "SJ2L9VXM";
pub const F_LOCATION: &str = "QKMX4VCC";
pub const F_GAMES: &str = "R016N32N";
pub const F_INSTALLED: &str = "SY8CDWL9";
pub const F_LUTRIS_STATE: &str = "SXSUD9QF";
pub const F_INSTALL_KIND: &str = "EDFRR879";
pub const F_DISTRIBUTION: &str = "UDNI3YY8";
pub const F_PACKAGE_MANAGER: &str = "K7BQT81C";
pub const F_PACKAGE_NAME: &str = "UPMYS0FH";
pub const F_PACKAGE_VERSION: &str = "EU9AYK68";
pub const F_UPSTREAM_VERSION: &str = "EQSQGISM";
pub const F_BINARY_PATH: &str = "QOKURWE5";
pub const F_LUTRIS_ID: &str = "JJAKU57J";
pub const F_RUNNER: &str = "D9GJ8TXN";
pub const F_CONFIG_PATH: &str = "TXTD4HTT";
pub const F_RUN_STATE: &str = "MBL7W0JQ";
pub const F_STARTED_AT: &str = "TSST9GVG";
pub const F_EXIT_CODE: &str = "D47ROUWF";
pub const F_PLAYTIME_SECS: &str = "WRS4EEC3";
pub const F_SESSIONS: &str = "CQL6EGX8";
pub const F_LAST_LAUNCH_AT: &str = "P7DZ702W";
pub const F_LAST_END_AT: &str = "B0QV07DU";
pub const F_SECTION: &str = "EBS8YVLN";
pub const F_CONFIG_KEY: &str = "GJPGE3U8";
pub const F_CONFIG_VALUE: &str = "AXVHAGUW";
pub const F_SECTIONS: &str = "FDLQ921U";
pub const F_SORTNAME: &str = "XUZTYPS3";
pub const F_INSTALLER_SLUG: &str = "NK6ZFOQH";
pub const F_PARENT_SLUG: &str = "CBK6D9NM";
pub const F_GAME_EXECUTABLE: &str = "QB843QCT";
pub const F_GAME_UPDATED: &str = "SVC3D2CC";
pub const F_LASTPLAYED: &str = "AJT2Q80U";
pub const F_INSTALLED_AT: &str = "I0P5GMR6";
pub const F_GAME_YEAR: &str = "SDKS0AJC";
pub const F_PLAYTIME_HOURS: &str = "O3H0NGPM";
pub const F_GAME_SERVICE: &str = "WNSP2M6S";
pub const F_SERVICE_ID: &str = "C53Q6L2H";
pub const F_DISCORD_ID: &str = "X4Z57HI3";
pub const F_CATEGORIES: &str = "B6ID836G";
pub const F_IS_HIDDEN: &str = "X6DAN64E";
pub const F_IS_FAVORITE: &str = "JWRCHE2I";
pub const F_ART_PATH: &str = "H0LUNNIQ";
pub const F_ART_KIND: &str = "S2JZ0UBA";
pub const F_ART_EXISTS: &str = "WA7YUCCQ";
pub const F_RUNNERS: &str = "EVYA1JK1";
pub const F_RUNTIME_COMPONENTS: &str = "PEGMMQ15";
pub const F_DEPENDENCIES: &str = "X47ZC9OJ";
pub const F_CONFIG_DIR: &str = "CMVZJTC3";
pub const F_DATA_DIR: &str = "K53FDRPV";
pub const F_DB_PATH: &str = "RM71D4T0";
pub const F_GAMES_DIR: &str = "N4C06W3S";
pub const F_COVERART_DIR: &str = "QMOGRLWR";
pub const F_BANNERS_DIR: &str = "DRA94YXG";
pub const F_ICONS_DIR: &str = "VG6JADKC";
pub const F_RUNNER_NAME: &str = "C201XCD6";
pub const F_RUNNER_SOURCE: &str = "XGVT7BHC";
pub const F_RUNNER_INSTALLED: &str = "PSI17AH9";
pub const F_RUNNER_VERSION: &str = "VU12P0PX";
pub const F_COMPONENT_VERSION: &str = "XYIE8BHZ";
pub const F_TOOL_AVAILABLE: &str = "GON3MD1G";
pub const F_COMPONENT_NAME: &str = "IET0SOMU";
pub const F_TOOL_NAME: &str = "MR8MK8BW";
pub const F_ART: &str = "G6S2KS6D";

// Codes
pub const C_OK: &str = "NE89Y4F1";
pub const C_BAD_REQUEST: &str = "DIQBM6O6";
pub const C_UNKNOWN_OP: &str = "BCWU35AR";
pub const C_VERSION_UNSUPPORTED: &str = "N16NFEOO";
pub const C_REPLAY: &str = "A9V8KSF4";
pub const C_UNAUTHORIZED: &str = "OEUEB7JU";
pub const C_INTERNAL: &str = "UFVOJUJH";
pub const C_TIMESTAMP: &str = "G0DBBIE1";
pub const C_AUTH_FAILED: &str = "FEOYJTS5";
pub const C_BUSY: &str = "GSP4F532";
pub const C_NOT_FOUND: &str = "UCNRSZJT";
pub const C_CONFLICT: &str = "N9539R2D";
pub const C_INVALID_STATE: &str = "Q1HAD2Y3";
pub const C_BACKEND_ERROR: &str = "HSWRMK7L";

/// Version du registre. Incrémentée à chaque ajout d'identifiant ; documentée dans acs/REGISTRY.md.
pub const REGISTRY_VERSION: u32 = 11;

/// Tous les identifiants, pour les tests de format et d'unicité.
pub const ALL: &[(&str, &str)] = &[
    ("OP_PING", OP_PING),
    ("OP_SYSTEM_SNAPSHOT", OP_SYSTEM_SNAPSHOT),
    ("OP_HANDSHAKE_HELLO", OP_HANDSHAKE_HELLO),
    ("OP_HANDSHAKE_AUTH", OP_HANDSHAKE_AUTH),
    ("OP_PROCESS_LIST", OP_PROCESS_LIST),
    ("OP_STORAGE_LIST", OP_STORAGE_LIST),
    ("F_VERSION", F_VERSION),
    ("F_OP", F_OP),
    ("F_REQUEST_ID", F_REQUEST_ID),
    ("F_SEQUENCE", F_SEQUENCE),
    ("F_TIMESTAMP", F_TIMESTAMP),
    ("F_PAYLOAD", F_PAYLOAD),
    ("F_CODE", F_CODE),
    ("F_ERROR", F_ERROR),
    ("F_DATA", F_DATA),
    ("F_CPU", F_CPU),
    ("F_MEM_TOTAL", F_MEM_TOTAL),
    ("F_MEM_USED", F_MEM_USED),
    ("F_UPTIME", F_UPTIME),
    ("F_PUBKEY", F_PUBKEY),
    ("F_NONCE", F_NONCE),
    ("F_MAC", F_MAC),
    ("F_LIMIT", F_LIMIT),
    ("F_PROCESSES", F_PROCESSES),
    ("F_PID", F_PID),
    ("F_NAME", F_NAME),
    ("F_MEMORY", F_MEMORY),
    ("F_DISKS", F_DISKS),
    ("F_MOUNT", F_MOUNT),
    ("F_TOTAL", F_TOTAL),
    ("F_AVAILABLE", F_AVAILABLE),
    ("F_KEYID", F_KEYID),
    ("C_OK", C_OK),
    ("C_BAD_REQUEST", C_BAD_REQUEST),
    ("C_UNKNOWN_OP", C_UNKNOWN_OP),
    ("C_VERSION_UNSUPPORTED", C_VERSION_UNSUPPORTED),
    ("C_REPLAY", C_REPLAY),
    ("C_UNAUTHORIZED", C_UNAUTHORIZED),
    ("C_INTERNAL", C_INTERNAL),
    ("C_TIMESTAMP", C_TIMESTAMP),
    ("C_AUTH_FAILED", C_AUTH_FAILED),
    ("C_BUSY", C_BUSY),
    ("OP_GAME_ADD", OP_GAME_ADD),
    ("OP_GAME_REMOVE", OP_GAME_REMOVE),
    ("OP_GAME_GET", OP_GAME_GET),
    ("OP_GAME_LIST", OP_GAME_LIST),
    ("OP_GAME_PREPARE", OP_GAME_PREPARE),
    ("OP_GAME_VERIFY", OP_GAME_VERIFY),
    ("OP_GAME_UNINSTALL", OP_GAME_UNINSTALL),
    ("F_GAME_ID", F_GAME_ID),
    ("F_TITLE", F_TITLE),
    ("F_BACKEND", F_BACKEND),
    ("F_BACKEND_REF", F_BACKEND_REF),
    ("F_STATE", F_STATE),
    ("F_LOCATION", F_LOCATION),
    ("F_GAMES", F_GAMES),
    ("F_INSTALLED", F_INSTALLED),
    ("C_NOT_FOUND", C_NOT_FOUND),
    ("C_CONFLICT", C_CONFLICT),
    ("C_INVALID_STATE", C_INVALID_STATE),
    ("C_BACKEND_ERROR", C_BACKEND_ERROR),
    ("OP_LUTRIS_STATUS", OP_LUTRIS_STATUS),
    ("F_LUTRIS_STATE", F_LUTRIS_STATE),
    ("F_INSTALL_KIND", F_INSTALL_KIND),
    ("F_DISTRIBUTION", F_DISTRIBUTION),
    ("F_PACKAGE_MANAGER", F_PACKAGE_MANAGER),
    ("F_PACKAGE_NAME", F_PACKAGE_NAME),
    ("F_PACKAGE_VERSION", F_PACKAGE_VERSION),
    ("F_UPSTREAM_VERSION", F_UPSTREAM_VERSION),
    ("F_BINARY_PATH", F_BINARY_PATH),
    ("OP_LUTRIS_GAMES", OP_LUTRIS_GAMES),
    ("F_LUTRIS_ID", F_LUTRIS_ID),
    ("F_RUNNER", F_RUNNER),
    ("F_CONFIG_PATH", F_CONFIG_PATH),
    ("OP_GAME_LAUNCH", OP_GAME_LAUNCH),
    ("OP_GAME_RUN_STATUS", OP_GAME_RUN_STATUS),
    ("OP_GAME_STOP", OP_GAME_STOP),
    ("F_RUN_STATE", F_RUN_STATE),
    ("F_STARTED_AT", F_STARTED_AT),
    ("F_EXIT_CODE", F_EXIT_CODE),
    ("OP_GAME_STATS", OP_GAME_STATS),
    ("F_PLAYTIME_SECS", F_PLAYTIME_SECS),
    ("F_SESSIONS", F_SESSIONS),
    ("F_LAST_LAUNCH_AT", F_LAST_LAUNCH_AT),
    ("F_LAST_END_AT", F_LAST_END_AT),
    ("OP_LUTRIS_GAME_CONFIG", OP_LUTRIS_GAME_CONFIG),
    ("OP_LUTRIS_GAME_CONFIG_SET", OP_LUTRIS_GAME_CONFIG_SET),
    ("OP_LUTRIS_GAME_RENAME", OP_LUTRIS_GAME_RENAME),
    ("F_SECTION", F_SECTION),
    ("F_CONFIG_KEY", F_CONFIG_KEY),
    ("F_CONFIG_VALUE", F_CONFIG_VALUE),
    ("F_SECTIONS", F_SECTIONS),
    ("OP_LUTRIS_INVENTORY", OP_LUTRIS_INVENTORY),
    ("OP_LUTRIS_GAME_DETAILS", OP_LUTRIS_GAME_DETAILS),
    ("F_SORTNAME", F_SORTNAME),
    ("F_INSTALLER_SLUG", F_INSTALLER_SLUG),
    ("F_PARENT_SLUG", F_PARENT_SLUG),
    ("F_GAME_EXECUTABLE", F_GAME_EXECUTABLE),
    ("F_GAME_UPDATED", F_GAME_UPDATED),
    ("F_LASTPLAYED", F_LASTPLAYED),
    ("F_INSTALLED_AT", F_INSTALLED_AT),
    ("F_GAME_YEAR", F_GAME_YEAR),
    ("F_PLAYTIME_HOURS", F_PLAYTIME_HOURS),
    ("F_GAME_SERVICE", F_GAME_SERVICE),
    ("F_SERVICE_ID", F_SERVICE_ID),
    ("F_DISCORD_ID", F_DISCORD_ID),
    ("F_CATEGORIES", F_CATEGORIES),
    ("F_IS_HIDDEN", F_IS_HIDDEN),
    ("F_IS_FAVORITE", F_IS_FAVORITE),
    ("F_ART_PATH", F_ART_PATH),
    ("F_ART_KIND", F_ART_KIND),
    ("F_ART_EXISTS", F_ART_EXISTS),
    ("F_RUNNERS", F_RUNNERS),
    ("F_RUNTIME_COMPONENTS", F_RUNTIME_COMPONENTS),
    ("F_DEPENDENCIES", F_DEPENDENCIES),
    ("F_CONFIG_DIR", F_CONFIG_DIR),
    ("F_DATA_DIR", F_DATA_DIR),
    ("F_DB_PATH", F_DB_PATH),
    ("F_GAMES_DIR", F_GAMES_DIR),
    ("F_COVERART_DIR", F_COVERART_DIR),
    ("F_BANNERS_DIR", F_BANNERS_DIR),
    ("F_ICONS_DIR", F_ICONS_DIR),
    ("F_RUNNER_NAME", F_RUNNER_NAME),
    ("F_RUNNER_SOURCE", F_RUNNER_SOURCE),
    ("F_RUNNER_INSTALLED", F_RUNNER_INSTALLED),
    ("F_RUNNER_VERSION", F_RUNNER_VERSION),
    ("F_COMPONENT_VERSION", F_COMPONENT_VERSION),
    ("F_TOOL_AVAILABLE", F_TOOL_AVAILABLE),
    ("F_COMPONENT_NAME", F_COMPONENT_NAME),
    ("F_TOOL_NAME", F_TOOL_NAME),
    ("F_ART", F_ART),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identifiants_valides_et_uniques() {
        let mut seen = HashSet::new();
        for (name, id) in ALL {
            assert!(zos_core::is_valid_acs_id(id), "format invalide : {name}");
            assert!(seen.insert(*id), "doublon : {name}");
        }
    }

    #[test]
    fn nombre_d_identifiants() {
        assert_eq!(ALL.len(), 131);
    }
}
