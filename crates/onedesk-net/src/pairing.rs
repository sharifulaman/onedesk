//! Code-based pairing (spec §7.1). Both devices run symmetric SPAKE2 over the 6-digit code, then exchange
//! their TLS certificate fingerprints, each authenticated with an HMAC under the SPAKE2 key.
//! A wrong code yields different keys, so the HMAC check fails and no fingerprint is trusted.
//! An attacker gets ONE guess per pairing attempt; callers must rate-limit attempts (not done here).
use crate::{recv, send};
use hmac::{Hmac, Mac};
use onedesk_proto::Msg;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use tokio::io::{AsyncRead, AsyncWrite};

pub type Fingerprint = [u8; 32];

#[derive(Debug, PartialEq, Eq)]
pub enum PairError { Io(String), BadCode, Protocol }
impl From<std::io::Error> for PairError { fn from(e: std::io::Error) -> Self { PairError::Io(e.to_string()) } }

fn mac(key: &[u8], fp: &Fingerprint) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).unwrap();
    m.update(b"onedesk-pair-v1"); m.update(fp);
    m.finalize().into_bytes().to_vec()
}

/// Returns the peer's authenticated certificate fingerprint. Both sides call this concurrently.
pub async fn pair<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, code: &str, my_fp: Fingerprint) -> Result<Fingerprint, PairError> {
    let (st, out) = Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &Identity::new(b"onedesk"));
    send(s, &Msg::PairRequest { spake_msg: out }).await?;
    let Msg::PairRequest { spake_msg } = recv(s).await? else { return Err(PairError::Protocol) };
    let key = st.finish(&spake_msg).map_err(|_| PairError::Protocol)?;

    let mut payload = my_fp.to_vec(); payload.extend(mac(&key, &my_fp));
    send(s, &Msg::PairConfirm { spake_msg: payload }).await?;
    let Msg::PairConfirm { spake_msg: p } = recv(s).await? else { return Err(PairError::Protocol) };
    if p.len() != 64 { return Err(PairError::Protocol); }
    let fp: Fingerprint = p[..32].try_into().unwrap();
    let mut m = Hmac::<Sha256>::new_from_slice(&key).unwrap();
    m.update(b"onedesk-pair-v1"); m.update(&fp);
    m.verify_slice(&p[32..]).map_err(|_| PairError::BadCode)?;
    Ok(fp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn same_code_exchanges_fingerprints() {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let (fa, fb) = ([1u8; 32], [2u8; 32]);
        let (ra, rb) = tokio::join!(pair(&mut a, "527309", fa), pair(&mut b, "527309", fb));
        assert_eq!(ra.unwrap(), fb); assert_eq!(rb.unwrap(), fa);
    }
    #[tokio::test]
    async fn wrong_code_rejected_on_both_sides() {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let (ra, rb) = tokio::join!(pair(&mut a, "527309", [1; 32]), pair(&mut b, "000000", [2; 32]));
        assert_eq!(ra, Err(PairError::BadCode)); assert_eq!(rb, Err(PairError::BadCode));
    }
}
