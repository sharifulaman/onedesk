//! QUIC transport with mutual TLS pinned to paired-device certificate fingerprints.
//! Unknown peers are refused at the TLS handshake, except in explicit pairing mode, where any cert is
//! accepted ONLY to carry the SPAKE2 exchange; the caller must then check `peer_fingerprint` equals the
//! fingerprint authenticated by `pairing::pair` (this defeats a TLS man-in-the-middle).
use crate::pairing::Fingerprint;
use quinn::{ClientConfig, Connection, Endpoint, ServerConfig};
use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerifier, ServerCertVerified},
    server::danger::{ClientCertVerified, ClientCertVerifier},
    crypto::{ring, verify_tls12_signature, verify_tls13_signature, CryptoProvider},
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    DigitallySignedStruct, DistinguishedName, Error as TlsError, SignatureScheme,
};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, net::SocketAddr, sync::{Arc, RwLock}};

pub fn fingerprint(cert: &[u8]) -> Fingerprint { Sha256::digest(cert).into() }

#[derive(Clone)]
pub struct Identity { pub cert: Vec<u8>, pub key: Vec<u8>, pub fp: Fingerprint }
impl Identity {
    pub fn generate(name: &str) -> Result<Self, String> {
        let c = rcgen::generate_simple_self_signed(vec![name.to_string()]).map_err(|e| e.to_string())?;
        let cert = c.cert.der().to_vec();
        Ok(Self { fp: fingerprint(&cert), cert, key: c.key_pair.serialize_der() })
    }
}

/// Shared, updatable trust list. `open` = pairing mode (accept any cert; see module docs).
#[derive(Clone, Default)]
pub struct Trust { pins: Arc<RwLock<HashSet<Fingerprint>>>, open: bool }
impl Trust {
    pub fn pinned(fps: impl IntoIterator<Item = Fingerprint>) -> Self { Self { pins: Arc::new(RwLock::new(fps.into_iter().collect())), open: false } }
    pub fn pairing_mode() -> Self { Self { pins: Default::default(), open: true } }
    pub fn add(&self, fp: Fingerprint) { self.pins.write().unwrap().insert(fp); }
    /// Replace the whole list, so pairing and removing devices apply without a restart.
    pub fn set(&self, fps: impl IntoIterator<Item = Fingerprint>) { *self.pins.write().unwrap() = fps.into_iter().collect(); }
    fn check(&self, c: &CertificateDer) -> Result<(), TlsError> {
        if self.open || self.pins.read().unwrap().contains(&fingerprint(c)) { Ok(()) }
        else { Err(TlsError::General("unpaired device".into())) }
    }
}

#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> { Arc::new(ring::default_provider()) }

#[derive(Debug)] struct SV(Trust2, Arc<CryptoProvider>);
#[derive(Debug)] struct CV(Trust2, Arc<CryptoProvider>);
#[derive(Clone)] struct Trust2(Trust);
impl std::fmt::Debug for Trust2 { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Trust") } }

macro_rules! sigs { () => {
    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> { verify_tls12_signature(m, c, d, &self.1.signature_verification_algorithms) }
    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> { verify_tls13_signature(m, c, d, &self.1.signature_verification_algorithms) }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> { self.1.signature_verification_algorithms.supported_schemes() }
}}
impl ServerCertVerifier for SV {
    fn verify_server_cert(&self, e: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, TlsError> { (self.0).0.check(e)?; Ok(ServerCertVerified::assertion()) }
    sigs!();
}
impl ClientCertVerifier for CV {
    fn root_hint_subjects(&self) -> &[DistinguishedName] { &[] }
    fn verify_client_cert(&self, e: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: UnixTime) -> Result<ClientCertVerified, TlsError> { (self.0).0.check(e)?; Ok(ClientCertVerified::assertion()) }
    sigs!();
}

fn tls(id: &Identity) -> (Vec<CertificateDer<'static>>, PrivateKeyDer<'static>) {
    (vec![CertificateDer::from(id.cert.clone())], PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(id.key.clone())))
}

/// One endpoint that can both accept (server) and dial (client), sharing identity and trust.
pub fn endpoint(id: &Identity, trust: Trust, bind: SocketAddr) -> Result<Endpoint, String> {
    let p = provider();
    let (c, k) = tls(id);
    let sc = rustls::ServerConfig::builder_with_provider(p.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .with_client_cert_verifier(Arc::new(CV(Trust2(trust.clone()), p.clone()))).with_single_cert(c.clone(), k.clone_key()).map_err(|e| e.to_string())?;
    let cc = rustls::ClientConfig::builder_with_provider(p.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .dangerous().with_custom_certificate_verifier(Arc::new(SV(Trust2(trust), p))).with_client_auth_cert(c, k).map_err(|e| e.to_string())?;
    // Without pings an idle link (nobody typing) is dropped by QUIC's idle timeout.
    let mut transport = quinn::TransportConfig::default();
    transport.keep_alive_interval(Some(std::time::Duration::from_secs(4)));
    let transport = Arc::new(transport);
    let mut server = ServerConfig::with_crypto(Arc::new(quinn::crypto::rustls::QuicServerConfig::try_from(sc).map_err(|e| e.to_string())?));
    server.transport_config(transport.clone());
    let mut client = ClientConfig::new(Arc::new(quinn::crypto::rustls::QuicClientConfig::try_from(cc).map_err(|e| e.to_string())?));
    client.transport_config(transport);
    let mut ep = Endpoint::server(server, bind).map_err(|e| e.to_string())?;
    ep.set_default_client_config(client);
    Ok(ep)
}

pub async fn dial(ep: &Endpoint, addr: SocketAddr) -> Result<Connection, String> {
    ep.connect(addr, "onedesk").map_err(|e| e.to_string())?.await.map_err(|e| e.to_string())
}

/// Fingerprint of the certificate the remote presented during the TLS handshake.
pub fn peer_fingerprint(c: &Connection) -> Option<Fingerprint> {
    let v = c.peer_identity()?.downcast::<Vec<CertificateDer<'static>>>().ok()?;
    v.first().map(|c| fingerprint(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pairing::pair, recv, send};
    use onedesk_proto::Msg;
    const ANY: &str = "127.0.0.1:0";

    #[tokio::test]
    async fn datagrams_roundtrip_between_paired_peers() {
        let (ia, ib) = (Identity::generate("a").unwrap(), Identity::generate("b").unwrap());
        let ea = endpoint(&ia, Trust::pinned([ib.fp]), ANY.parse().unwrap()).unwrap();
        let eb = endpoint(&ib, Trust::pinned([ia.fp]), ANY.parse().unwrap()).unwrap();
        let addr = ea.local_addr().unwrap();
        let srv = tokio::spawn({ let ea = ea.clone(); async move {
            let c = ea.accept().await.unwrap().await.unwrap();
            let d = c.read_datagram().await.unwrap(); (onedesk_proto::decode(&d).unwrap(), c)
        }});
        let c = dial(&eb, addr).await.unwrap();
        let m = onedesk_proto::Msg::MouseAbs { x: 0.25, y: 0.75, seq: 1 };
        c.send_datagram(onedesk_proto::encode(&m).unwrap().into()).unwrap();
        assert_eq!(srv.await.unwrap().0, m);
        ea.close(0u32.into(), b""); eb.close(0u32.into(), b"");
    }

    #[tokio::test]
    async fn pair_then_pinned_connect_and_reject_strangers() {
        let (ia, ib, ic) = (Identity::generate("a").unwrap(), Identity::generate("b").unwrap(), Identity::generate("c").unwrap());
        let (ta, tb) = (Trust::pairing_mode(), Trust::pairing_mode());
        let ea = endpoint(&ia, ta.clone(), ANY.parse().unwrap()).unwrap();
        let eb = endpoint(&ib, tb.clone(), ANY.parse().unwrap()).unwrap();
        let a_addr = ea.local_addr().unwrap();

        // --- pairing session ---
        let srv = tokio::spawn({ let ea = ea.clone(); let fa = ia.fp; async move {
            let c = ea.accept().await.unwrap().await.unwrap();
            let (mut tx, mut rx) = c.accept_bi().await.unwrap();
            let mut s = tokio::io::join(&mut rx, &mut tx);
            let fp = pair(&mut s, "527309", fa, "A").await.unwrap().0;
            assert_eq!(Some(fp), peer_fingerprint(&c), "TLS cert must match authenticated fingerprint");
            fp
        }});
        let c = dial(&eb, a_addr).await.unwrap();
        let (mut tx, mut rx) = c.open_bi().await.unwrap();
        let fp_a = { let mut s = tokio::io::join(&mut rx, &mut tx); pair(&mut s, "527309", ib.fp, "B").await.unwrap().0 };
        assert_eq!(Some(fp_a), peer_fingerprint(&c));
        let fp_b = srv.await.unwrap();
        assert_eq!((fp_a, fp_b), (ia.fp, ib.fp));
        c.close(0u32.into(), b"paired"); ea.close(0u32.into(), b""); eb.close(0u32.into(), b"");

        // --- normal operation: strict pinning ---
        let ea = endpoint(&ia, Trust::pinned([ib.fp]), ANY.parse().unwrap()).unwrap();
        let a_addr = ea.local_addr().unwrap();
        let (mtx, mut mrx) = tokio::sync::mpsc::unbounded_channel();
        let srv = tokio::spawn({ let ea = ea.clone(); async move {
            while let Some(inc) = ea.accept().await {
                let mtx = mtx.clone();
                tokio::spawn(async move {
                    let Ok(c) = inc.await else { return };
                    if let Ok(mut r) = c.accept_uni().await { if let Ok(m) = recv(&mut r).await { let _ = mtx.send(m); } }
                });
            }
        }});
        let eb = endpoint(&ib, Trust::pinned([ia.fp]), ANY.parse().unwrap()).unwrap();
        let c = dial(&eb, a_addr).await.unwrap();
        let mut tx = c.open_uni().await.unwrap();
        send(&mut tx, &Msg::Ping(9)).await.unwrap(); tx.finish().unwrap();
        assert_eq!(mrx.recv().await, Some(Msg::Ping(9)));

        // stranger with a valid-but-unpinned cert is refused
        let ec = endpoint(&ic, Trust::pinned([ia.fp]), ANY.parse().unwrap()).unwrap();
        // Stranger: whatever the client side sees (TLS 1.3 lets it finish first), the server must never deliver its data.
        if let Ok(c) = dial(&ec, a_addr).await {
            if let Ok(mut tx) = c.open_uni().await { let _ = send(&mut tx, &Msg::Ping(666)).await; let _ = tx.finish(); }
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), c.closed()).await;
        }
        assert!(tokio::time::timeout(std::time::Duration::from_millis(300), mrx.recv()).await.is_err(), "stranger's message was delivered");
        srv.abort();
        for e in [&ea, &eb, &ec] { e.close(0u32.into(), b""); }
    }
}
