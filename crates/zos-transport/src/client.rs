//! Client : connexion au socket, handshake, appels chiffrés.
//!
//! Les champs sont publics pour les tests bas niveau (rejeu, altération) ; l'usage normal passe par `call`.

use std::path::Path;

use serde_json::{json, Value};
use tokio::net::UnixStream;
use zos_acs::{registry, Response};
use zos_crypto::{Channel, ClientHandshake, Key};

use crate::frame::{read_frame, write_frame};
use crate::{b64, decode_key, encode_request, ensure_ok, TransportError};

pub struct Client {
    pub stream: UnixStream,
    pub channel: Channel,
    pub next_seq: u64,
}

impl Client {
    /// Se connecte et s'authentifie avec la clé `key_id` (secret `secret`).
    pub async fn connect(
        socket: &Path,
        key_id: &str,
        secret: &Key,
    ) -> Result<Self, TransportError> {
        let mut stream = UnixStream::connect(socket).await?;
        let hs = ClientHandshake::start(key_id, secret)?;
        let (cpub, cnonce) = hs.hello();

        let mut seq = 1u64;
        let hello = encode_request(
            registry::OP_HANDSHAKE_HELLO,
            json!({
                registry::F_KEYID: key_id,
                registry::F_PUBKEY: b64(&cpub),
                registry::F_NONCE: b64(&cnonce),
            }),
            seq,
        )?;
        seq += 1;
        write_frame(&mut stream, &hello).await?;

        let resp = read_plain_response(&mut stream).await?;
        ensure_ok(&resp)?;
        let spub = decode_key(&resp.data, registry::F_PUBKEY)?;
        let snonce = decode_key(&resp.data, registry::F_NONCE)?;
        let smac = decode_key(&resp.data, registry::F_MAC)?;

        let (client_mac, channel) = hs.finish(&spub, &snonce, &smac)?;

        let auth = encode_request(
            registry::OP_HANDSHAKE_AUTH,
            json!({ registry::F_MAC: b64(&client_mac) }),
            seq,
        )?;
        seq += 1;
        write_frame(&mut stream, &auth).await?;
        let resp = read_plain_response(&mut stream).await?;
        ensure_ok(&resp)?;

        Ok(Self {
            stream,
            channel,
            next_seq: seq,
        })
    }

    /// Envoie une requête ACS chiffrée et renvoie la réponse (succès ou erreur ACS).
    pub async fn call(&mut self, op: &str, payload: Value) -> Result<Response, TransportError> {
        let raw = encode_request(op, payload, self.next_seq)?;
        self.next_seq += 1;
        let sealed = self.channel.seal(&raw)?;
        write_frame(&mut self.stream, &sealed).await?;
        let frame = read_frame(&mut self.stream).await?;
        let plain = self.channel.open(&frame)?;
        Ok(serde_json::from_slice(&plain)?)
    }
}

async fn read_plain_response(stream: &mut UnixStream) -> Result<Response, TransportError> {
    let raw = read_frame(stream).await?;
    Ok(serde_json::from_slice(&raw)?)
}
