//! Cryptographie de Z-OS_API. Aucun algorithme n'est réimplémenté : on combine des crates RustCrypto
//! et x25519-dalek.
//!
//! Protocole de session v2 (clé PSK identifiée, gérée par `Keyring`) :
//! 1. Le client envoie son identifiant de clé `K`, une clé publique X25519 éphémère `Ec` et un nonce `Nc`.
//! 2. Le serveur retrouve la clé `PSK` associée à `K` (refus si absente ou révoquée), répond avec `Es`, `Ns`
//!    et `M_s = HMAC(PSK, "server" || T)`, où `T = SHA-256(domaine || |K| || K || Ec || Nc || Es || Ns)`.
//! 3. Le client vérifie `M_s` (il authentifie le serveur), puis envoie `M_c = HMAC(PSK, "client" || T)`.
//! 4. Le serveur vérifie `M_c` (il authentifie le client). Clés de session : HKDF-SHA256(sel = T, IKM = secret X25519),
//!    une clé par sens. Un secret de faible ordre est refusé.
//! 5. Trames : ChaCha20-Poly1305, nonce = 4 octets à zéro + compteur 64 bits par sens, strictement croissant.

pub mod keyring;

use std::io;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
pub use keyring::{KeyEntry, KeyState, Keyring};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

/// Taille de toutes les clés, nonces et empreintes.
pub const KEY_LEN: usize = 32;
pub type Key = [u8; KEY_LEN];

const HANDSHAKE_DOMAIN: &[u8] = b"zos-api handshake v2";
const LABEL_SERVER: &[u8] = b"server";
const LABEL_CLIENT: &[u8] = b"client";
const FRAME_AAD: &[u8] = b"zos-api frame v2";

#[derive(Debug)]
pub enum CryptoError {
    /// Le générateur d'aléa du système a échoué.
    Random,
    /// Fichier de clés refusé (permissions, format, contenu).
    InvalidKeyFile(String),
    /// Clé inconnue lors d'une opération de gestion.
    UnknownKey,
    Io(io::Error),
    /// Échec d'authentification (MAC, secret faible, trame invalide).
    Auth,
    /// Compteur de trames épuisé : la session doit être renouvelée.
    CounterExhausted,
}

impl std::fmt::Display for CryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CryptoError::Random => write!(f, "échec du générateur d'aléa"),
            CryptoError::InvalidKeyFile(m) => write!(f, "fichier de clés refusé : {m}"),
            CryptoError::UnknownKey => write!(f, "identifiant de clé inconnu"),
            CryptoError::Io(e) => write!(f, "erreur d'E/S : {e}"),
            CryptoError::Auth => write!(f, "échec d'authentification"),
            CryptoError::CounterExhausted => write!(f, "compteur de trames épuisé"),
        }
    }
}

impl std::error::Error for CryptoError {}

impl From<io::Error> for CryptoError {
    fn from(e: io::Error) -> Self {
        CryptoError::Io(e)
    }
}

pub fn random_key() -> Result<Key, CryptoError> {
    let mut b = [0u8; KEY_LEN];
    getrandom::getrandom(&mut b).map_err(|_| CryptoError::Random)?;
    Ok(b)
}

/// Paire éphémère X25519 et nonce de handshake.
struct Ephemeral {
    secret: StaticSecret,
    public: Key,
    nonce: Key,
}

impl Ephemeral {
    fn generate() -> Result<Self, CryptoError> {
        let secret = StaticSecret::from(random_key()?);
        let public = PublicKey::from(&secret).to_bytes();
        let nonce = random_key()?;
        Ok(Self {
            secret,
            public,
            nonce,
        })
    }

    /// Secret partagé avec la clé publique du pair. Refuse les points de faible ordre.
    fn shared_with(&self, peer: &Key) -> Result<Key, CryptoError> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(*peer));
        if !shared.was_contributory() {
            return Err(CryptoError::Auth);
        }
        Ok(shared.to_bytes())
    }
}

/// Transcription du handshake, liée à l'identifiant de clé et à tous les éléments échangés.
pub fn transcript(
    key_id: &str,
    client_pub: &Key,
    client_nonce: &Key,
    server_pub: &Key,
    server_nonce: &Key,
) -> Key {
    let mut h = Sha256::new();
    h.update(HANDSHAKE_DOMAIN);
    h.update([key_id.len() as u8]);
    h.update(key_id.as_bytes());
    h.update(client_pub);
    h.update(client_nonce);
    h.update(server_pub);
    h.update(server_nonce);
    h.finalize().into()
}

fn new_hmac(psk: &Key, label: &[u8], t: &Key) -> Hmac<Sha256> {
    // HMAC accepte une clé de n'importe quelle taille : la construction est infaillible.
    let mut m =
        <Hmac<Sha256> as Mac>::new_from_slice(psk).expect("HMAC accepte toute taille de clé");
    m.update(label);
    m.update(t);
    m
}

/// MAC d'authentification sur la transcription.
pub fn compute_mac(psk: &Key, label: &[u8], t: &Key) -> Key {
    new_hmac(psk, label, t).finalize().into_bytes().into()
}

fn verify_mac(psk: &Key, label: &[u8], t: &Key, tag: &[u8]) -> bool {
    new_hmac(psk, label, t).verify_slice(tag).is_ok()
}

fn derive_keys(shared: &Key, t: &Key) -> (Key, Key) {
    let hk = Hkdf::<Sha256>::new(Some(t), shared);
    let mut c2s = [0u8; KEY_LEN];
    let mut s2c = [0u8; KEY_LEN];
    // Longueurs fixes et inférieures à la limite HKDF : l'expansion ne peut pas échouer.
    hk.expand(b"zos-api c2s v2", &mut c2s)
        .expect("longueur HKDF valide");
    hk.expand(b"zos-api s2c v2", &mut s2c)
        .expect("longueur HKDF valide");
    (c2s, s2c)
}

/// État du client entre l'envoi de son HELLO et la réception de la réponse du serveur.
pub struct ClientHandshake {
    eph: Ephemeral,
    key_id: String,
    secret: Key,
}

impl ClientHandshake {
    pub fn start(key_id: &str, secret: &Key) -> Result<Self, CryptoError> {
        Ok(Self {
            eph: Ephemeral::generate()?,
            key_id: key_id.to_owned(),
            secret: *secret,
        })
    }

    /// Clé publique et nonce à envoyer dans le HELLO.
    pub fn hello(&self) -> (Key, Key) {
        (self.eph.public, self.eph.nonce)
    }

    /// Vérifie le MAC du serveur. Renvoie le MAC client à envoyer et le canal de session.
    pub fn finish(
        self,
        server_pub: &Key,
        server_nonce: &Key,
        server_mac: &[u8],
    ) -> Result<(Key, Channel), CryptoError> {
        let t = transcript(
            &self.key_id,
            &self.eph.public,
            &self.eph.nonce,
            server_pub,
            server_nonce,
        );
        if !verify_mac(&self.secret, LABEL_SERVER, &t, server_mac) {
            return Err(CryptoError::Auth);
        }
        let shared = self.eph.shared_with(server_pub)?;
        let client_mac = compute_mac(&self.secret, LABEL_CLIENT, &t);
        let (c2s, s2c) = derive_keys(&shared, &t);
        Ok((client_mac, Channel::new(c2s, s2c)))
    }
}

/// État du serveur entre la réponse au HELLO et la réception du MAC client.
pub struct ServerHandshake {
    pub public: Key,
    pub nonce: Key,
    pub mac: Key,
    secret: Key,
    shared: Key,
    transcript: Key,
}

impl ServerHandshake {
    /// Traite un HELLO client avec la clé `secret` identifiée par `key_id`.
    pub fn respond(
        secret: &Key,
        key_id: &str,
        client_pub: &Key,
        client_nonce: &Key,
    ) -> Result<Self, CryptoError> {
        let eph = Ephemeral::generate()?;
        let shared = eph.shared_with(client_pub)?;
        let t = transcript(key_id, client_pub, client_nonce, &eph.public, &eph.nonce);
        let mac = compute_mac(secret, LABEL_SERVER, &t);
        Ok(Self {
            public: eph.public,
            nonce: eph.nonce,
            mac,
            secret: *secret,
            shared,
            transcript: t,
        })
    }

    /// Vérifie le MAC client et renvoie le canal de session.
    pub fn finish(self, client_mac: &[u8]) -> Result<Channel, CryptoError> {
        if !verify_mac(&self.secret, LABEL_CLIENT, &self.transcript, client_mac) {
            return Err(CryptoError::Auth);
        }
        let (c2s, s2c) = derive_keys(&self.shared, &self.transcript);
        Ok(Channel::new(s2c, c2s))
    }
}

/// Canal chiffré d'une session : une clé et un compteur par sens.
pub struct Channel {
    send: ChaCha20Poly1305,
    recv: ChaCha20Poly1305,
    send_ctr: u64,
    recv_ctr: u64,
}

fn frame_nonce(ctr: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&ctr.to_be_bytes());
    *Nonce::from_slice(&n)
}

impl Channel {
    fn new(send_key: Key, recv_key: Key) -> Self {
        Self {
            send: ChaCha20Poly1305::new_from_slice(&send_key).expect("clé de 32 octets"),
            recv: ChaCha20Poly1305::new_from_slice(&recv_key).expect("clé de 32 octets"),
            send_ctr: 0,
            recv_ctr: 0,
        }
    }

    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        if self.send_ctr == u64::MAX {
            return Err(CryptoError::CounterExhausted);
        }
        let ct = self
            .send
            .encrypt(
                &frame_nonce(self.send_ctr),
                Payload {
                    msg: plaintext,
                    aad: FRAME_AAD,
                },
            )
            .map_err(|_| CryptoError::Auth)?;
        self.send_ctr += 1;
        Ok(ct)
    }

    /// Déchiffre la trame attendue. Un rejeu, un désordre ou une altération échouent.
    pub fn open(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let pt = self
            .recv
            .decrypt(
                &frame_nonce(self.recv_ctr),
                Payload {
                    msg: ciphertext,
                    aad: FRAME_AAD,
                },
            )
            .map_err(|_| CryptoError::Auth)?;
        self.recv_ctr += 1;
        Ok(pt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KID: &str = "AAAA1111";

    fn session_pair(secret: &Key) -> (Channel, Channel) {
        let client = ClientHandshake::start(KID, secret).unwrap();
        let (cpub, cnonce) = client.hello();
        let server = ServerHandshake::respond(secret, KID, &cpub, &cnonce).unwrap();
        let (spub, snonce, smac) = (server.public, server.nonce, server.mac);
        let (client_mac, client_chan) = client.finish(&spub, &snonce, &smac).unwrap();
        let server_chan = server.finish(&client_mac).unwrap();
        (client_chan, server_chan)
    }

    #[test]
    fn handshake_puis_echange_dans_les_deux_sens() {
        let k = random_key().unwrap();
        let (mut c, mut s) = session_pair(&k);
        let ct = c.seal(b"bonjour serveur").unwrap();
        assert_eq!(s.open(&ct).unwrap(), b"bonjour serveur");
        let ct = s.seal(b"bonjour client").unwrap();
        assert_eq!(c.open(&ct).unwrap(), b"bonjour client");
    }

    #[test]
    fn client_refuse_un_serveur_sans_la_bonne_cle() {
        let k = random_key().unwrap();
        let other = random_key().unwrap();
        let client = ClientHandshake::start(KID, &k).unwrap();
        let (cpub, cnonce) = client.hello();
        let server = ServerHandshake::respond(&other, KID, &cpub, &cnonce).unwrap();
        let r = client.finish(&server.public, &server.nonce, &server.mac);
        assert!(matches!(r, Err(CryptoError::Auth)));
    }

    #[test]
    fn serveur_refuse_un_client_sans_la_bonne_cle() {
        let k = random_key().unwrap();
        let other = random_key().unwrap();
        let client = ClientHandshake::start(KID, &other).unwrap();
        let (cpub, cnonce) = client.hello();
        let server = ServerHandshake::respond(&k, KID, &cpub, &cnonce).unwrap();
        let (spub, snonce) = (server.public, server.nonce);
        // Le client doit pouvoir traiter la réponse ; il calcule son MAC avec sa propre clé.
        let t = transcript(KID, &cpub, &cnonce, &spub, &snonce);
        let forged_server_mac = compute_mac(&other, LABEL_SERVER, &t);
        let (client_mac, _chan) = client.finish(&spub, &snonce, &forged_server_mac).unwrap();
        assert!(matches!(server.finish(&client_mac), Err(CryptoError::Auth)));
    }

    #[test]
    fn identifiant_de_cle_lie_a_la_transcription() {
        // Un serveur qui répond avec un autre identifiant que celui annoncé est détecté.
        let k = random_key().unwrap();
        let client = ClientHandshake::start("AAAA1111", &k).unwrap();
        let (cpub, cnonce) = client.hello();
        let server = ServerHandshake::respond(&k, "BBBB2222", &cpub, &cnonce).unwrap();
        let r = client.finish(&server.public, &server.nonce, &server.mac);
        assert!(matches!(r, Err(CryptoError::Auth)));
    }

    #[test]
    fn transcription_modifiee_est_detectee() {
        let k = random_key().unwrap();
        let client = ClientHandshake::start(KID, &k).unwrap();
        let (cpub, cnonce) = client.hello();
        let server = ServerHandshake::respond(&k, KID, &cpub, &cnonce).unwrap();
        let mut forged_pub = server.public;
        forged_pub[0] ^= 1;
        let r = client.finish(&forged_pub, &server.nonce, &server.mac);
        assert!(matches!(r, Err(CryptoError::Auth)));
    }

    #[test]
    fn point_de_faible_ordre_refuse() {
        let k = random_key().unwrap();
        let zero = [0u8; KEY_LEN];
        assert!(ServerHandshake::respond(&k, KID, &zero, &zero).is_err());
    }

    #[test]
    fn trame_alteree_refusee() {
        let k = random_key().unwrap();
        let (mut c, mut s) = session_pair(&k);
        let mut ct = c.seal(b"donnees").unwrap();
        ct[0] ^= 0x80;
        assert!(matches!(s.open(&ct), Err(CryptoError::Auth)));
    }

    #[test]
    fn rejeu_de_trame_refuse() {
        let k = random_key().unwrap();
        let (mut c, mut s) = session_pair(&k);
        let ct = c.seal(b"une seule fois").unwrap();
        assert!(s.open(&ct).is_ok());
        assert!(matches!(s.open(&ct), Err(CryptoError::Auth)));
    }

    #[test]
    fn trames_desordonnees_refusees() {
        let k = random_key().unwrap();
        let (mut c, mut s) = session_pair(&k);
        let first = c.seal(b"1").unwrap();
        let second = c.seal(b"2").unwrap();
        assert!(matches!(s.open(&second), Err(CryptoError::Auth)));
        assert!(s.open(&first).is_ok());
    }

    #[test]
    fn trame_d_une_autre_session_refusee() {
        let k = random_key().unwrap();
        let (mut c1, _s1) = session_pair(&k);
        let (_c2, mut s2) = session_pair(&k);
        let ct = c1.seal(b"ancienne session").unwrap();
        assert!(matches!(s2.open(&ct), Err(CryptoError::Auth)));
    }
}
