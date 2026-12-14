//! Length-prefixed Msg framing over any async stream. TCP for now; QUIC (quinn) replaces the
//! transport in P1 together with pairing/TLS. NOT encrypted yet — LAN testing only.
pub mod pairing;
pub mod quic;
use onedesk_proto::{decode, encode, Msg};
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const MAX_FRAME: u32 = 16 * 1024 * 1024;

pub async fn send<W: AsyncWrite + Unpin>(w: &mut W, m: &Msg) -> io::Result<()> {
    let b = encode(m).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    w.write_all(&(b.len() as u32).to_le_bytes()).await?;
    w.write_all(&b).await
}

pub async fn recv<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<Msg> {
    let mut l = [0u8; 4];
    r.read_exact(&mut l).await?;
    let n = u32::from_le_bytes(l);
    if n > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large")); }
    let mut b = vec![0u8; n as usize];
    r.read_exact(&mut b).await?;
    decode(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use onedesk_proto::Msg;
    #[tokio::test]
    async fn loopback() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        send(&mut a, &Msg::Ping(42)).await.unwrap();
        send(&mut a, &Msg::Leave).await.unwrap();
        assert_eq!(recv(&mut b).await.unwrap(), Msg::Ping(42));
        assert_eq!(recv(&mut b).await.unwrap(), Msg::Leave);
    }
    #[tokio::test]
    async fn oversize_rejected() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&u32::MAX.to_le_bytes()).await.unwrap();
        assert!(recv(&mut b).await.is_err());
    }
}
