use super::{CertificateInfo, TlsError, invalid};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use x509_parser::prelude::*;

/// A key and certificate chain sorted out of whatever PEM was supplied: the private key, the
/// leaf certificate matching it and the chain ordered by issuer from that leaf. Every other
/// block (CSR, unrelated certificates, text) is dropped.
pub(super) struct Normalized {
    /// PEM of the private key alone.
    pub key: String,
    /// PEM of the leaf followed by its issuers (the full chain nginx and the mail daemons read).
    pub chain: String,
    pub info: CertificateInfo,
}

/// Validate the key, chain signatures, validity and SAN coverage (see [`normalize`]).
/// `CertificateInfo.domains` lists the leaf's actual SAN DNS names (wildcards included), which
/// cover every requested domain.
#[cfg(test)]
pub fn validate_pem(
    key: &str,
    chain: &str,
    domains: &[String],
    now: i64,
) -> Result<CertificateInfo, TlsError> {
    normalize(key, chain, domains, now).map(|n| n.info)
}

/// Sorts out the private key and certificates found in `key` and `chain` together (they may be
/// the same bundle, in any order, with CSRs, comments or unrelated certificates in between),
/// then validates the result: the key matches the leaf, the chain is signed in order, every
/// certificate of it is valid at `now` and the leaf covers `domains`. The final issuer may be
/// omitted (normal fullchains omit the root). This checks chain consistency, not public
/// browser trust; custom/private CAs are allowed.
pub(super) fn normalize(
    key: &str,
    chain: &str,
    domains: &[String],
    now: i64,
) -> Result<Normalized, TlsError> {
    if domains.is_empty()
        || domains
            .iter()
            .any(|d| !super::super::valid_domain(d.strip_prefix("*.").unwrap_or(d)))
    {
        return Err(invalid("requested domains"));
    }
    let (keys, certs) = read_bundle(&[key, chain])?;
    if certs.is_empty() {
        return Err(invalid("empty certificate chain"));
    }
    if keys.is_empty() {
        let encrypted = [key, chain]
            .iter()
            .any(|b| b.contains("ENCRYPTED PRIVATE KEY") || b.contains("Proc-Type: 4,ENCRYPTED"));
        return Err(invalid(if encrypted {
            "encrypted private keys are not supported; upload the key without a passphrase"
        } else {
            "no private key found"
        }));
    }
    let parsed = certs
        .iter()
        .map(|c| {
            let (rest, cert) =
                parse_x509_certificate(c.as_ref()).map_err(|_| invalid("malformed X.509"))?;
            if !rest.is_empty() {
                return Err(invalid("trailing certificate data"));
            }
            Ok(cert)
        })
        .collect::<Result<Vec<_>, TlsError>>()?;
    let (key_index, leaf_index) = pick_pair(&keys, &certs, &parsed, now)?;
    let order = chain_order(&parsed, leaf_index, now);
    let ordered: Vec<&X509Certificate> = order.iter().map(|&i| &parsed[i]).collect();
    let info = check_chain(&ordered, domains, now)?;
    let chain = order
        .iter()
        .map(|&i| encode("CERTIFICATE", certs[i].as_ref()))
        .collect();
    Ok(Normalized {
        key: encode_key(&keys[key_index]),
        chain,
        info,
    })
}

/// Distinct private keys and certificates of the blobs, in order of appearance. Unknown blocks
/// (CSRs, parameters) and text outside blocks are skipped.
type Bundle = (Vec<PrivateKeyDer<'static>>, Vec<CertificateDer<'static>>);
fn read_bundle(blobs: &[&str]) -> Result<Bundle, TlsError> {
    let (mut keys, mut certs): Bundle = (Vec::new(), Vec::new());
    for blob in blobs {
        for item in rustls_pemfile::read_all(&mut blob.as_bytes()) {
            let key: PrivateKeyDer<'static> =
                match item.map_err(|_| invalid("unreadable PEM block"))? {
                    rustls_pemfile::Item::X509Certificate(c) => {
                        if !certs.contains(&c) {
                            certs.push(c);
                        }
                        continue;
                    }
                    rustls_pemfile::Item::Pkcs1Key(k) => k.into(),
                    rustls_pemfile::Item::Pkcs8Key(k) => k.into(),
                    rustls_pemfile::Item::Sec1Key(k) => k.into(),
                    _ => continue,
                };
            if !keys.iter().any(|k| k.secret_der() == key.secret_der()) {
                keys.push(key);
            }
        }
    }
    Ok((keys, certs))
}

/// The private key and the certificate it belongs to. Several certificates of one key (a
/// renewal that kept the key): a non-CA one valid at `now` with the latest expiry. Refused when
/// no certificate matches any key, or when different keys each have their own certificate.
fn pick_pair(
    keys: &[PrivateKeyDer<'static>],
    certs: &[CertificateDer<'static>],
    parsed: &[X509Certificate],
    now: i64,
) -> Result<(usize, usize), TlsError> {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut usable_key = false;
    for (k, key) in keys.iter().enumerate() {
        let Ok(signing) = rustls::crypto::ring::sign::any_supported_type(key) else {
            continue;
        };
        usable_key = true;
        for (c, cert) in certs.iter().enumerate() {
            if CertifiedKey::new(vec![cert.clone()], signing.clone())
                .keys_match()
                .is_ok()
            {
                pairs.push((k, c));
            }
        }
    }
    if !usable_key {
        return Err(invalid("unsupported private key"));
    }
    let mut matched: Vec<usize> = pairs.iter().map(|p| p.0).collect();
    matched.dedup();
    match matched.len() {
        0 => return Err(invalid("key does not match any certificate")),
        1 => {}
        _ => {
            return Err(invalid(
                "several private keys with their own certificates; upload one key and its chain",
            ));
        }
    }
    let rank = |c: usize| {
        let v = parsed[c].validity();
        let valid = v.not_before.timestamp() <= now && v.not_after.timestamp() > now;
        (!parsed[c].is_ca(), valid, v.not_after.timestamp())
    };
    pairs
        .into_iter()
        .max_by_key(|&(_, c)| rank(c))
        .ok_or_else(|| invalid("key does not match any certificate"))
}

/// Indices of the leaf and its issuers: each next certificate is one whose subject is the
/// previous one's issuer and whose key verifies its signature (a valid one with the latest
/// expiry when several do, e.g. cross-signed intermediates). Stops at a self-issued
/// certificate or when the bundle has no issuer for the last one.
fn chain_order(parsed: &[X509Certificate], leaf: usize, now: i64) -> Vec<usize> {
    let mut order = vec![leaf];
    while let Some(&last) = order.last() {
        let current = &parsed[last];
        if current.issuer() == current.subject() {
            break;
        }
        let next = (0..parsed.len())
            .filter(|i| !order.contains(i))
            .filter(|&i| {
                parsed[i].subject() == current.issuer()
                    && current
                        .verify_signature(Some(parsed[i].public_key()))
                        .is_ok()
            })
            .max_by_key(|&i| {
                let v = parsed[i].validity();
                (
                    v.not_before.timestamp() <= now && v.not_after.timestamp() > now,
                    v.not_after.timestamp(),
                )
            });
        match next {
            Some(i) => order.push(i),
            None => break,
        }
    }
    order
}

/// Validity, issuer constraints and signatures of the ordered chain, then the leaf's purpose
/// and its coverage of `domains`. The info lists the leaf's SAN DNS names.
fn check_chain(
    parsed: &[&X509Certificate],
    domains: &[String],
    now: i64,
) -> Result<CertificateInfo, TlsError> {
    let mut expires_at = i64::MAX;
    for cert in parsed {
        let validity = cert.validity();
        if validity.not_before.timestamp() > now || validity.not_after.timestamp() <= now {
            return Err(invalid("certificate expired or not yet valid"));
        }
        expires_at = expires_at.min(validity.not_after.timestamp());
    }
    for (index, pair) in parsed.windows(2).enumerate() {
        let (child, issuer) = (pair[0], pair[1]);
        if child.issuer() != issuer.subject() || !issuer.is_ca() {
            return Err(invalid("unordered chain or non-CA issuer"));
        }
        if let Some(usage) = issuer
            .key_usage()
            .map_err(|_| invalid("issuer key usage"))?
            && !usage.value.key_cert_sign()
        {
            return Err(invalid("issuer cannot sign certificates"));
        }
        if let Some(constraints) = issuer
            .basic_constraints()
            .map_err(|_| invalid("issuer constraints"))?
            && constraints
                .value
                .path_len_constraint
                .is_some_and(|limit| index > limit as usize)
        {
            return Err(invalid("chain path length exceeded"));
        }
        child
            .verify_signature(Some(issuer.public_key()))
            .map_err(|_| invalid("chain signature"))?;
    }
    let leaf = parsed[0];
    if leaf.is_ca() {
        return Err(invalid("leaf must not be a CA"));
    }
    if let Some(usage) = leaf
        .extended_key_usage()
        .map_err(|_| invalid("extended key usage"))?
        && !usage.value.server_auth
        && !usage.value.any
    {
        return Err(invalid("certificate is not for server authentication"));
    }
    leaf.subject_alternative_name()
        .map_err(|_| invalid("SAN"))?
        .ok_or_else(|| invalid("missing SAN"))?;
    let names = san_names(leaf);
    for domain in domains {
        if !name_covered(&names, domain) {
            return Err(invalid("certificate does not cover requested domain"));
        }
    }
    Ok(CertificateInfo {
        domains: names,
        expires_at,
        issuer: issuer_name(leaf),
    })
}

/// The SAN DNS names of a certificate, lowercased, deduplicated, valid host names (or `*.`
/// wildcards of one) only.
fn san_names(cert: &X509Certificate) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Ok(Some(san)) = cert.subject_alternative_name() else {
        return names;
    };
    for n in &san.value.general_names {
        if let GeneralName::DNSName(d) = n {
            let d = d.to_ascii_lowercase();
            if super::super::valid_domain(d.strip_prefix("*.").unwrap_or(&d)) && !names.contains(&d)
            {
                names.push(d);
            }
        }
    }
    names
}

/// PEM text of one DER block, 64 characters per line.
fn encode(label: &str, der: &[u8]) -> String {
    let b64 = crate::hosting::smtp::base64(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

fn encode_key(key: &PrivateKeyDer) -> String {
    let label = match key {
        PrivateKeyDer::Pkcs1(_) => "RSA PRIVATE KEY",
        PrivateKeyDer::Sec1(_) => "EC PRIVATE KEY",
        _ => "PRIVATE KEY",
    };
    encode(label, key.secret_der())
}

/// Common name of the leaf's issuer (e.g. `R11`), with the organization in front when there
/// is one; the full DN when neither is present. Display only.
fn issuer_name(leaf: &X509Certificate) -> String {
    let issuer = leaf.issuer();
    let cn = issuer
        .iter_common_name()
        .next()
        .and_then(|a| a.as_str().ok())
        .map(str::to_string);
    let org = issuer
        .iter_organization()
        .next()
        .and_then(|a| a.as_str().ok())
        .map(str::to_string);
    let name = match (org, cn) {
        (Some(o), Some(c)) if o != c => format!("{o} {c}"),
        (Some(n), _) | (None, Some(n)) => n,
        (None, None) => issuer.to_string(),
    };
    name.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// The leaf of a PEM bundle without a key: the certificate that issued no other certificate of
/// the bundle (a non-CA one first), so an unordered chain or extra blocks still find it.
/// `None` when the bundle has no readable certificate.
pub fn leaf_der(pem: &str) -> Option<Vec<u8>> {
    let ders: Vec<CertificateDer> = rustls_pemfile::certs(&mut pem.as_bytes())
        .filter_map(Result::ok)
        .collect();
    let parsed: Vec<(usize, X509Certificate)> = ders
        .iter()
        .enumerate()
        .filter_map(|(i, d)| parse_x509_certificate(d.as_ref()).ok().map(|(_, c)| (i, c)))
        .collect();
    let issued_something = |c: &X509Certificate| {
        parsed
            .iter()
            .any(|(_, other)| other.issuer() == c.subject() && other.subject() != c.subject())
    };
    parsed
        .iter()
        .find(|(_, c)| !c.is_ca() && !issued_something(c))
        .or_else(|| parsed.iter().find(|(_, c)| !issued_something(c)))
        .or_else(|| parsed.first())
        .map(|(i, _)| ders[*i].as_ref().to_vec())
}

/// Names (SAN DNS entries), expiry and issuer of the leaf of a PEM chain ([`leaf_der`]), for
/// display and for refreshing stored names; `None` when it does not parse. No trust or key
/// check.
pub fn leaf_info(chain: &str) -> Option<(Vec<String>, i64, String)> {
    let der = leaf_der(chain)?;
    let (_, cert) = parse_x509_certificate(&der).ok()?;
    Some((
        san_names(&cert),
        cert.validity().not_after.timestamp(),
        issuer_name(&cert),
    ))
}

/// Whether one of `names` (exact, or `*.` wildcard) covers `domain`.
pub fn name_covered(names: &[String], domain: &str) -> bool {
    names.iter().any(|n| covers(n, domain))
}
fn covers(pattern: &str, domain: &str) -> bool {
    if pattern.eq_ignore_ascii_case(domain) {
        return true;
    }
    pattern.strip_prefix("*.").is_some_and(|suffix| {
        domain
            .split_once('.')
            .is_some_and(|(_, tail)| tail.eq_ignore_ascii_case(suffix))
    })
}
