//! Point d'entrée de Z-OS_API.
//!
//! Usage :
//!   zos-api serve    [--socket CHEMIN] [--keyring CHEMIN]
//!   zos-api request  [--socket CHEMIN] [--keyring CHEMIN] OPERATION [PAYLOAD_JSON]
//!   zos-api keys     [--keyring CHEMIN] list | rotate | revoke IDENTIFIANT
//!
//! La gestion des clés agit directement sur le fichier de trousseau ; le serveur relit ce fichier à chaque
//! connexion, donc une révocation prend effet sans redémarrage.

use std::env;
use std::error::Error;
use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use zos_crypto::Keyring;
use zos_transport::client::Client;
use zos_transport::server::{self, Limits};

struct Opts {
    socket: PathBuf,
    keyring: PathBuf,
    rest: Vec<String>,
}

fn config_home() -> Result<PathBuf, String> {
    match env::var_os("XDG_CONFIG_HOME") {
        Some(d) => Ok(PathBuf::from(d)),
        None => Ok(
            PathBuf::from(env::var_os("HOME").ok_or("HOME absent : indiquer --keyring")?)
                .join(".config"),
        ),
    }
}

fn default_socket() -> Result<PathBuf, String> {
    let dir = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR absent : indiquer --socket")?;
    Ok(PathBuf::from(dir).join("zos-api").join("api.sock"))
}

fn default_keyring() -> Result<PathBuf, String> {
    Ok(config_home()?.join("zos-api").join("keyring.json"))
}

fn default_data_dir() -> Result<PathBuf, String> {
    match env::var_os("XDG_DATA_HOME") {
        Some(d) => Ok(PathBuf::from(d).join("zos-api")),
        None => {
            Ok(PathBuf::from(env::var_os("HOME").ok_or("HOME absent")?)
                .join(".local/share/zos-api"))
        }
    }
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut socket = None;
    let mut keyring = None;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--socket" => socket = Some(PathBuf::from(it.next().ok_or("--socket sans valeur")?)),
            "--keyring" => keyring = Some(PathBuf::from(it.next().ok_or("--keyring sans valeur")?)),
            _ => rest.push(a.clone()),
        }
    }
    Ok(Opts {
        socket: match socket {
            Some(s) => s,
            None => default_socket()?,
        },
        keyring: match keyring {
            Some(k) => k,
            None => default_keyring()?,
        },
        rest,
    })
}

fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// Écrit une ligne sur stdout. Un tube fermé (`| head`) n'est pas une erreur.
fn write_line(s: &str) -> std::io::Result<()> {
    use std::io::Write;
    match writeln!(std::io::stdout().lock(), "{s}") {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

fn init_tracing() {
    use std::io::IsTerminal;
    // Journal sur la sortie d'erreur. Aucun secret n'est journalisé.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();
}

async fn cmd_serve(o: Opts) -> Result<(), Box<dyn Error>> {
    if let Some(d) = o.socket.parent() {
        ensure_private_dir(d)?;
    }
    if let Some(d) = o.keyring.parent() {
        ensure_private_dir(d)?;
    }
    Keyring::load_or_create(&o.keyring)?;
    ensure_private_dir(&default_data_dir()?)?;
    let cfg = zos_modules::ModuleConfig {
        data_dir: default_data_dir()?,
    };
    let dispatcher = Arc::new(zos_modules::default_dispatcher(&cfg)?);
    let listener = server::bind(&o.socket).await?;
    tracing::info!(socket = %o.socket.display(), "zos-api en écoute");
    server::serve(listener, dispatcher, o.keyring, Limits::default()).await?;
    Ok(())
}

async fn cmd_request(o: Opts) -> Result<(), Box<dyn Error>> {
    let op = o.rest.first().ok_or("opération manquante")?;
    let payload = match o.rest.get(1) {
        Some(p) => serde_json::from_str(p)?,
        None => serde_json::Value::Null,
    };
    let ring = Keyring::load(&o.keyring)?;
    let entry = ring.active().ok_or("aucune clé active dans le trousseau")?;
    let mut client = Client::connect(&o.socket, &entry.id, &entry.secret).await?;
    let resp = client.call(op, payload).await?;
    write_line(&serde_json::to_string(&resp)?)?;
    Ok(())
}

fn cmd_keys(o: Opts) -> Result<(), Box<dyn Error>> {
    let mut ring = Keyring::load(&o.keyring)?;
    match o
        .rest
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["list"] => {
            for e in ring.entries() {
                write_line(&format!("{} {:?}", e.id, e.state))?;
            }
        }
        ["rotate"] => {
            let id = ring.rotate()?;
            ring.save(&o.keyring)?;
            write_line(&format!("nouvelle clé active : {id}"))?;
        }
        ["revoke", id] => {
            ring.revoke(id)?;
            ring.save(&o.keyring)?;
            write_line(&format!("clé révoquée : {id}"))?;
        }
        _ => return Err("usage : zos-api keys list | rotate | revoke IDENTIFIANT".into()),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    init_tracing();
    let args: Vec<String> = env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r.to_vec()),
        None => ("", Vec::new()),
    };
    let result: Result<(), Box<dyn Error>> = match parse_opts(&rest) {
        Err(e) => Err(e.into()),
        Ok(opts) => match cmd {
            "serve" => cmd_serve(opts).await,
            "request" => cmd_request(opts).await,
            "keys" => cmd_keys(opts),
            _ => Err("usage : zos-api serve | request | keys".into()),
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
