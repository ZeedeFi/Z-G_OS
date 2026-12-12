//! Trousseau de clés PSK : rotation et révocation.
//!
//! Un trousseau contient plusieurs clés identifiées. Une seule est `Active` : c'est celle qu'un client
//! utilise pour se connecter. Une clé `Retiring` reste acceptée par le serveur pendant la transition
//! (clients non encore mis à jour). Une clé `Revoked` est refusée immédiatement.
//!
//! Le serveur relit le fichier à chaque handshake : une révocation prend effet sans redémarrage.
//! Une session déjà établie reste active jusqu'à sa durée maximale (voir `Limits::max_session`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::{random_key, CryptoError, Key, KEY_LEN};

/// Longueur des identifiants de clé (même convention que les identifiants ACS).
pub const KEY_ID_LEN: usize = 8;
const KEY_ID_ALPHABET: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyState {
    Active,
    Retiring,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEntry {
    pub id: String,
    pub secret: Key,
    pub state: KeyState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyring {
    entries: Vec<KeyEntry>,
}

#[derive(Serialize, Deserialize)]
struct FileDto {
    keys: Vec<KeyDto>,
}

#[derive(Serialize, Deserialize)]
struct KeyDto {
    id: String,
    secret: String,
    state: KeyState,
}

fn invalid(msg: impl Into<String>) -> CryptoError {
    CryptoError::InvalidKeyFile(msg.into())
}

fn valid_id(id: &str) -> bool {
    id.len() == KEY_ID_LEN && id.bytes().all(|b| KEY_ID_ALPHABET.contains(&b))
}

/// Génère un identifiant de 8 caractères A-Z0-9, tiré sans biais (rejet des valeurs excédentaires).
fn new_id(existing: &[KeyEntry]) -> Result<String, CryptoError> {
    loop {
        let mut id = String::with_capacity(KEY_ID_LEN);
        while id.len() < KEY_ID_LEN {
            let bytes = random_key()?;
            for b in bytes {
                // 252 = 36 * 7 : multiple de 36, donc pas de biais après modulo.
                if b < 252 && id.len() < KEY_ID_LEN {
                    id.push(KEY_ID_ALPHABET[(b % 36) as usize] as char);
                }
            }
        }
        if !existing.iter().any(|e| e.id == id) {
            return Ok(id);
        }
    }
}

/// Vérifie qu'un fichier est privé à son propriétaire (aucun droit pour le groupe ni les autres).
fn check_private(path: &Path) -> Result<(), CryptoError> {
    let mode = fs::metadata(path)?.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(invalid(format!(
            "permissions {mode:o} trop ouvertes (attendu 600)"
        )));
    }
    Ok(())
}

impl Keyring {
    /// Trousseau neuf avec une seule clé active.
    pub fn new() -> Result<Self, CryptoError> {
        let id = new_id(&[])?;
        Ok(Self {
            entries: vec![KeyEntry {
                id,
                secret: random_key()?,
                state: KeyState::Active,
            }],
        })
    }

    pub fn entries(&self) -> &[KeyEntry] {
        &self.entries
    }

    /// Clé à utiliser pour une nouvelle connexion.
    pub fn active(&self) -> Option<&KeyEntry> {
        self.entries.iter().find(|e| e.state == KeyState::Active)
    }

    /// Clé acceptée par le serveur (active ou en transition). Une clé révoquée n'est jamais renvoyée.
    pub fn accepted(&self, id: &str) -> Option<&KeyEntry> {
        self.entries
            .iter()
            .find(|e| e.id == id && e.state != KeyState::Revoked)
    }

    /// Crée une nouvelle clé active. L'ancienne clé active passe en `Retiring`.
    pub fn rotate(&mut self) -> Result<String, CryptoError> {
        let id = new_id(&self.entries)?;
        for e in &mut self.entries {
            if e.state == KeyState::Active {
                e.state = KeyState::Retiring;
            }
        }
        self.entries.push(KeyEntry {
            id: id.clone(),
            secret: random_key()?,
            state: KeyState::Active,
        });
        Ok(id)
    }

    /// Révoque une clé. Irréversible : une clé révoquée n'est jamais réactivée.
    pub fn revoke(&mut self, id: &str) -> Result<(), CryptoError> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(CryptoError::UnknownKey)?;
        entry.state = KeyState::Revoked;
        Ok(())
    }

    /// Lit un trousseau. Refuse un fichier accessible par d'autres, mal formé ou à identifiants dupliqués.
    pub fn load(path: &Path) -> Result<Self, CryptoError> {
        check_private(path)?;
        let text = fs::read_to_string(path)?;
        let dto: FileDto =
            serde_json::from_str(&text).map_err(|e| invalid(format!("JSON invalide : {e}")))?;
        let mut entries: Vec<KeyEntry> = Vec::with_capacity(dto.keys.len());
        for k in dto.keys {
            if !valid_id(&k.id) {
                return Err(invalid("identifiant de clé invalide"));
            }
            if entries.iter().any(|e| e.id == k.id) {
                return Err(invalid("identifiant de clé dupliqué"));
            }
            let raw = base64::engine::general_purpose::STANDARD
                .decode(&k.secret)
                .map_err(|_| invalid("secret mal encodé"))?;
            let secret = <Key>::try_from(raw.as_slice()).map_err(|_| {
                invalid(format!("secret de {} octets, attendu {KEY_LEN}", raw.len()))
            })?;
            entries.push(KeyEntry {
                id: k.id,
                secret,
                state: k.state,
            });
        }
        let active = entries
            .iter()
            .filter(|e| e.state == KeyState::Active)
            .count();
        if active > 1 {
            return Err(invalid("plusieurs clés actives"));
        }
        Ok(Self { entries })
    }

    /// Charge le trousseau s'il existe, sinon en crée un (fichier 0600, création exclusive).
    pub fn load_or_create(path: &Path) -> Result<Self, CryptoError> {
        match fs::metadata(path) {
            Ok(_) => Self::load(path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let ring = Self::new()?;
                ring.save_new(path)?;
                Ok(ring)
            }
            Err(e) => Err(e.into()),
        }
    }

    fn to_json(&self) -> Result<String, CryptoError> {
        let dto = FileDto {
            keys: self
                .entries
                .iter()
                .map(|e| KeyDto {
                    id: e.id.clone(),
                    secret: base64::engine::general_purpose::STANDARD.encode(e.secret),
                    state: e.state,
                })
                .collect(),
        };
        serde_json::to_string_pretty(&dto).map_err(|e| invalid(e.to_string()))
    }

    fn save_new(&self, path: &Path) -> Result<(), CryptoError> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(self.to_json()?.as_bytes())?;
        f.sync_all()?;
        Ok(())
    }

    /// Écrit le trousseau de façon atomique : fichier temporaire 0600, puis renommage.
    pub fn save(&self, path: &Path) -> Result<(), CryptoError> {
        let name = path
            .file_name()
            .ok_or_else(|| invalid("chemin de trousseau invalide"))?;
        let mut tmp = path.to_path_buf();
        tmp.set_file_name(format!(".{}.tmp", name.to_string_lossy()));
        let _ = fs::remove_file(&tmp);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(self.to_json()?.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("zos-keyring-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn identifiants_au_format_acs() {
        let ring = Keyring::new().unwrap();
        let id = &ring.active().unwrap().id;
        assert!(valid_id(id), "{id}");
    }

    #[test]
    fn creation_puis_relecture() {
        let d = dir("roundtrip");
        let path = d.join("keyring.json");
        let created = Keyring::load_or_create(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(Keyring::load(&path).unwrap(), created);
    }

    #[test]
    fn rotation_garde_l_ancienne_cle_en_transition() {
        let mut ring = Keyring::new().unwrap();
        let old = ring.active().unwrap().clone();
        let new_id = ring.rotate().unwrap();
        assert_ne!(new_id, old.id);
        assert_eq!(ring.active().unwrap().id, new_id);
        assert!(
            ring.accepted(&old.id).is_some(),
            "ancienne clé encore acceptée"
        );
        assert_eq!(ring.accepted(&old.id).unwrap().state, KeyState::Retiring);
    }

    #[test]
    fn revocation_est_immediate_et_definitive() {
        let mut ring = Keyring::new().unwrap();
        let id = ring.active().unwrap().id.clone();
        ring.revoke(&id).unwrap();
        assert!(ring.accepted(&id).is_none());
        assert!(ring.active().is_none());
        assert!(matches!(
            ring.revoke("ZZZZZZZZ"),
            Err(CryptoError::UnknownKey)
        ));
    }

    #[test]
    fn sauvegarde_atomique_conserve_les_etats() {
        let d = dir("save");
        let path = d.join("keyring.json");
        let mut ring = Keyring::new().unwrap();
        ring.rotate().unwrap();
        let first = ring.entries()[0].id.clone();
        ring.revoke(&first).unwrap();
        ring.save(&path).unwrap();
        let back = Keyring::load(&path).unwrap();
        assert_eq!(back, ring);
        assert!(!d.join(".keyring.json.tmp").exists());
    }

    #[test]
    fn refuse_permissions_trop_ouvertes() {
        let d = dir("perms");
        let path = d.join("keyring.json");
        Keyring::new().unwrap().save(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(matches!(
            Keyring::load(&path),
            Err(CryptoError::InvalidKeyFile(_))
        ));
    }

    #[test]
    fn refuse_json_malforme_et_doublons() {
        let d = dir("bad");
        let path = d.join("keyring.json");
        fs::write(&path, "{ pas du json").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            Keyring::load(&path),
            Err(CryptoError::InvalidKeyFile(_))
        ));

        let secret = base64::engine::general_purpose::STANDARD.encode([1u8; 32]);
        let dup = format!(
            r#"{{"keys":[{{"id":"AAAAAAAA","secret":"{secret}","state":"active"}},{{"id":"AAAAAAAA","secret":"{secret}","state":"revoked"}}]}}"#
        );
        fs::write(&path, dup).unwrap();
        assert!(matches!(
            Keyring::load(&path),
            Err(CryptoError::InvalidKeyFile(_))
        ));
    }

    #[test]
    fn refuse_deux_cles_actives() {
        let d = dir("two-active");
        let path = d.join("keyring.json");
        let secret = base64::engine::general_purpose::STANDARD.encode([2u8; 32]);
        let text = format!(
            r#"{{"keys":[{{"id":"AAAAAAAA","secret":"{secret}","state":"active"}},{{"id":"BBBBBBBB","secret":"{secret}","state":"active"}}]}}"#
        );
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            Keyring::load(&path),
            Err(CryptoError::InvalidKeyFile(_))
        ));
    }
}
