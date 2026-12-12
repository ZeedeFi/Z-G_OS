//! Serveur : liaison du socket, limites de connexions, délais, handshake, boucle de requêtes chiffrées.

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{debug, info, warn};
use zos_acs::{parse_request, registry, schema, AcsError, Code, Request, Response};
use zos_crypto::{Channel, Keyring, ServerHandshake};
use zos_dispatch::{Dispatcher, Session};
use zos_security::AccessLevel;

use crate::frame::{read_frame, write_frame};
use crate::{b64, decode_key, now_secs, TransportError, AUTH_SCHEMA, HELLO_SCHEMA};

/// Bornes de fonctionnement du serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Connexions simultanées (handshake compris).
    pub max_connections: usize,
    /// Délai maximal pour terminer le handshake.
    pub handshake_timeout: Duration,
    /// Délai maximal sans trame reçue sur une session établie.
    pub idle_timeout: Duration,
    /// Durée maximale d'une session, quelle que soit son activité.
    pub max_session: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_connections: 64,
            handshake_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(300),
            max_session: Duration::from_secs(3600),
        }
    }
}

/// Niveau d'accès d'un appelant selon son uid. `None` : appelant rejeté.
///
/// Le serveur lui-même (même uid) agit en `User`, root en `Privileged`, les autres sont refusés.
pub fn level_for_uid(caller: u32, server_uid: u32) -> Option<AccessLevel> {
    if caller == 0 {
        Some(AccessLevel::Privileged)
    } else if caller == server_uid {
        Some(AccessLevel::User)
    } else {
        None
    }
}

/// Crée le socket d'écoute. Le répertoire parent ne doit pas être inscriptible par d'autres.
/// Le socket est mis en 0600 juste après sa création.
pub async fn bind(path: &Path) -> io::Result<UnixListener> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "chemin de socket invalide"))?;
    if fs::metadata(parent)?.permissions().mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "répertoire du socket inscriptible par d'autres",
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "le chemin existe et n'est pas un socket",
            ))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Accepte les connexions jusqu'à l'arrêt du processus. Chaque connexion acceptée a sa propre tâche.
pub async fn serve(
    listener: UnixListener,
    dispatcher: Arc<Dispatcher>,
    keyring_path: PathBuf,
    limits: Limits,
) -> io::Result<()> {
    let own_uid = nix::unistd::getuid().as_raw();
    let slots = Arc::new(Semaphore::new(limits.max_connections));
    let keyring_path = Arc::new(keyring_path);
    loop {
        match listener.accept().await {
            Ok((stream, _)) => match slots.clone().try_acquire_owned() {
                Ok(permit) => {
                    let d = dispatcher.clone();
                    let kp = keyring_path.clone();
                    tokio::spawn(async move {
                        if let Err(e) =
                            handle_connection(stream, d, kp, own_uid, limits, permit).await
                        {
                            info!("connexion terminée : {e}");
                        }
                    });
                }
                Err(_) => {
                    warn!(
                        "connexion refusée : nombre maximal atteint ({})",
                        limits.max_connections
                    );
                    tokio::spawn(reject_busy(stream));
                }
            },
            Err(e) => {
                // Erreur transitoire (ex. descripteurs épuisés) : on ralentit au lieu d'arrêter le serveur.
                warn!("accept en échec : {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

/// Informe un client refusé faute de place, puis ferme. Délai borné pour ne pas bloquer une tâche.
async fn reject_busy(mut stream: UnixStream) {
    let resp = Response::err("", &AcsError::new(Code::Busy, "serveur saturé"));
    if let Ok(bytes) = serde_json::to_vec(&resp) {
        let _ =
            tokio::time::timeout(Duration::from_secs(1), write_frame(&mut stream, &bytes)).await;
    }
}

async fn handle_connection(
    mut stream: UnixStream,
    dispatcher: Arc<Dispatcher>,
    keyring_path: Arc<PathBuf>,
    own_uid: u32,
    limits: Limits,
    _slot: OwnedSemaphorePermit,
) -> Result<(), TransportError> {
    let uid = stream.peer_cred()?.uid();
    let level = match level_for_uid(uid, own_uid) {
        Some(l) => l,
        None => {
            warn!(uid, "appelant rejeté : uid non autorisé");
            return Err(TransportError::Rejected);
        }
    };

    let mut channel = match tokio::time::timeout(
        limits.handshake_timeout,
        handshake(&mut stream, &keyring_path),
    )
    .await
    {
        Ok(result) => result?,
        Err(_) => {
            warn!(uid, "handshake interrompu : délai dépassé");
            return Err(TransportError::Timeout);
        }
    };
    info!(uid, ?level, "session établie");

    let mut session = Session::new(level);
    let (mut rd, mut wr) = stream.into_split();
    let deadline = Instant::now() + limits.max_session;

    loop {
        let now = Instant::now();
        if now >= deadline {
            info!(uid, "session arrivée à sa durée maximale");
            return Ok(());
        }
        let wait = limits
            .idle_timeout
            .min(deadline.saturating_duration_since(now));
        let frame = match tokio::time::timeout(wait, read_frame(&mut rd)).await {
            Err(_) => {
                debug!(uid, "session fermée : inactivité");
                return Ok(());
            }
            Ok(Ok(f)) => f,
            Ok(Err(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Ok(Err(e)) => return Err(e.into()),
        };

        let plain = match channel.open(&frame) {
            Ok(p) => p,
            Err(e) => {
                warn!(uid, "trame rejetée (intégrité, rejeu ou désordre) : {e}");
                return Err(e.into());
            }
        };
        let text = String::from_utf8(plain)
            .map_err(|_| AcsError::new(Code::BadRequest, "requête non UTF-8"))?;

        // Le traitement peut être long (ex. liste de processus) : il part hors du runtime asynchrone.
        let d = dispatcher.clone();
        let (back, resp) = tokio::task::spawn_blocking(move || {
            let mut s = session;
            let r = d.handle_frame(&text, &mut s, now_secs());
            (s, r)
        })
        .await
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        session = back;

        let bytes = serde_json::to_vec(&resp)?;
        let sealed = channel.seal(&bytes)?;
        write_frame(&mut wr, &sealed).await?;
    }
}

async fn read_request(
    stream: &mut UnixStream,
    op: &str,
    schema_fields: &[Field],
) -> Result<Request, TransportError> {
    let raw = read_frame(stream).await?;
    let text = std::str::from_utf8(&raw)
        .map_err(|_| AcsError::new(Code::BadRequest, "trame non UTF-8"))?;
    let req = parse_request(text)?;
    if req.op != op {
        return Err(AcsError::new(
            Code::BadRequest,
            "opération inattendue pendant le handshake",
        )
        .into());
    }
    schema::validate(schema_fields, &req.payload)?;
    Ok(req)
}

use zos_acs::schema::Field;

async fn write_response(stream: &mut UnixStream, resp: &Response) -> Result<(), TransportError> {
    let bytes = serde_json::to_vec(resp)?;
    write_frame(stream, &bytes).await?;
    Ok(())
}

/// Exécute le handshake. En cas d'erreur ACS, renvoie une réponse d'erreur avant de fermer.
async fn handshake(
    stream: &mut UnixStream,
    keyring_path: &Path,
) -> Result<Channel, TransportError> {
    let mut request_id = String::new();
    match handshake_steps(stream, keyring_path, &mut request_id).await {
        Ok(channel) => Ok(channel),
        Err(TransportError::Acs(e)) => {
            write_response(stream, &Response::err(&request_id, &e)).await?;
            Err(TransportError::Acs(e))
        }
        Err(other) => Err(other),
    }
}

async fn handshake_steps(
    stream: &mut UnixStream,
    keyring_path: &Path,
    request_id: &mut String,
) -> Result<Channel, TransportError> {
    let hello = read_request(stream, registry::OP_HANDSHAKE_HELLO, HELLO_SCHEMA).await?;
    *request_id = hello.request_id.clone();
    let key_id = hello
        .payload
        .get(registry::F_KEYID)
        .and_then(Value::as_str)
        .ok_or_else(|| AcsError::new(Code::BadRequest, "identifiant de clé absent"))?
        .to_owned();
    let client_pub = decode_key(&hello.payload, registry::F_PUBKEY)?;
    let client_nonce = decode_key(&hello.payload, registry::F_NONCE)?;

    // Relecture du trousseau à chaque handshake : une révocation prend effet immédiatement.
    let keyring = Keyring::load(keyring_path).map_err(|e| {
        warn!("trousseau illisible : {e}");
        AcsError::new(Code::Internal, "trousseau indisponible")
    })?;
    let entry = match keyring.accepted(&key_id) {
        Some(e) => e,
        None => {
            warn!(key_id = %key_id, "clé inconnue ou révoquée");
            return Err(AcsError::new(Code::AuthFailed, "authentification refusée").into());
        }
    };

    let hs = ServerHandshake::respond(&entry.secret, &key_id, &client_pub, &client_nonce)
        .map_err(|_| AcsError::new(Code::AuthFailed, "échange de clés refusé"))?;
    let data = json!({
        registry::F_PUBKEY: b64(&hs.public),
        registry::F_NONCE: b64(&hs.nonce),
        registry::F_MAC: b64(&hs.mac),
    });
    write_response(stream, &Response::ok(&hello.request_id, data)).await?;

    let auth = read_request(stream, registry::OP_HANDSHAKE_AUTH, AUTH_SCHEMA).await?;
    *request_id = auth.request_id.clone();
    let mac = decode_key(&auth.payload, registry::F_MAC)?;
    let channel = hs.finish(&mac).map_err(|_| {
        warn!(key_id = %key_id, "MAC client invalide");
        AcsError::new(Code::AuthFailed, "authentification refusée")
    })?;
    write_response(stream, &Response::ok(&auth.request_id, Value::Null)).await?;
    Ok(channel)
}
