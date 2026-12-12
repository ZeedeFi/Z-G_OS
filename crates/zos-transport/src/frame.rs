//! Trames : préfixe de longueur u32 big-endian, taille maximale bornée.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Taille maximale d'une trame (en octets, chiffrement inclus).
pub const MAX_FRAME: usize = 64 * 1024;

pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<Vec<u8>> {
    let len = r.read_u32().await? as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "trame trop grande",
        ));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    Ok(buf)
}

pub async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, data: &[u8]) -> io::Result<()> {
    if data.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "trame trop grande",
        ));
    }
    w.write_u32(data.len() as u32).await?;
    w.write_all(data).await?;
    w.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn aller_retour_et_limite() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        write_frame(&mut a, b"bonjour").await.unwrap();
        assert_eq!(read_frame(&mut b).await.unwrap(), b"bonjour");

        let too_big = vec![0u8; MAX_FRAME + 1];
        assert!(write_frame(&mut a, &too_big).await.is_err());
    }

    #[tokio::test]
    async fn refuse_une_longueur_annoncee_trop_grande() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_u32((MAX_FRAME + 1) as u32).await.unwrap();
        let err = read_frame(&mut b).await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
