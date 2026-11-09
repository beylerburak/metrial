//! Whether the certificate a source serves is worth taking over: only a publicly issued,
//! unexpired certificate that covers the domain. Plesk's self-signed default certificate (and
//! anything else that would make browsers warn) is left behind; the checklist says to issue
//! Let's Encrypt once the DNS points here.

use x509_parser::prelude::*;

/// `Ok(description)` when usable, `Err(reason)` otherwise.
pub fn usable(chain_pem: &str, domain: &str) -> Result<String, String> {
    // The leaf wherever it is in the bundle (CSRs, an unordered chain, the key in between).
    let der =
        crate::hosting::tls::leaf_der(chain_pem).ok_or_else(|| "no certificate".to_string())?;
    let (_, leaf) =
        parse_x509_certificate(&der).map_err(|_| "unreadable certificate".to_string())?;
    if leaf.issuer() == leaf.subject() {
        return Err("self-signed certificate".into());
    }
    let now = chrono::Utc::now().timestamp();
    let validity = leaf.validity();
    if validity.not_after.timestamp() <= now + 86_400 {
        return Err("expired certificate".into());
    }
    if validity.not_before.timestamp() > now {
        return Err("certificate not valid yet".into());
    }
    let names: Vec<String> = leaf
        .subject_alternative_name()
        .ok()
        .flatten()
        .map(|san| {
            san.value
                .general_names
                .iter()
                .filter_map(|n| match n {
                    GeneralName::DNSName(d) => Some(d.to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if !crate::hosting::tls::name_covered(&names, domain) {
        return Err(format!("certificate is for {}", names.join(", ")));
    }
    let issuer = leaf
        .issuer()
        .iter_organization()
        .next()
        .and_then(|a| a.as_str().ok())
        .unwrap_or("unknown issuer")
        .chars()
        .take(80)
        .collect::<String>();
    let until = chrono::DateTime::from_timestamp(validity.not_after.timestamp(), 0)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    Ok(format!("{issuer}, valid until {until}"))
}

/// [`usable`] for an imported site: `<domain>`, and `www.<domain>` too when the panel serves it
/// (by default only for a registrable domain, see [`crate::hosting::apex`]).
pub fn usable_for_site(chain_pem: &str, domain: &str) -> Result<String, String> {
    let info = usable(chain_pem, domain)?;
    if crate::hosting::apex::default_www(domain) {
        usable(chain_pem, &format!("www.{domain}"))
            .map_err(|_| format!("certificate does not cover www.{domain}"))?;
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn self_signed(name: &str) -> String {
        let c = rcgen::generate_simple_self_signed(vec![name.to_string()]).unwrap();
        c.cert.pem()
    }

    fn ca_issued(names: &[&str]) -> String {
        let ca_key = rcgen::KeyPair::generate().unwrap();
        let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca_params
            .distinguished_name
            .push(rcgen::DnType::OrganizationName, "Test CA");
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let issuer = rcgen::Issuer::new(ca_params, ca_key);
        let key = rcgen::KeyPair::generate().unwrap();
        let params =
            rcgen::CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>())
                .unwrap();
        let leaf = params.signed_by(&key, &issuer).unwrap();
        format!("{}{}", leaf.pem(), ca.pem())
    }

    #[test]
    fn self_signed_is_left_behind() {
        assert_eq!(
            usable(&self_signed("a.example"), "a.example").unwrap_err(),
            "self-signed certificate"
        );
        let plesk = include_str!("../../../tests/fixtures/plesk/inventory-wordpress.txt");
        let pem: String = plesk
            .lines()
            .filter_map(|l| l.strip_prefix('|'))
            .filter(|l| l.starts_with("-----") || !l.contains(' '))
            .skip_while(|l| !l.starts_with("-----BEGIN CERTIFICATE"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(usable(&pem, "wordpress.example").is_err());
    }

    #[test]
    fn issued_certificate_is_taken_when_it_covers_the_domain() {
        let pem = ca_issued(&["a.example", "www.a.example"]);
        assert!(
            usable(&pem, "a.example")
                .unwrap()
                .starts_with("Test CA, valid until")
        );
        assert!(usable(&pem, "b.example").unwrap_err().contains("a.example"));
        assert!(usable("garbage", "a.example").is_err());
        // The issuer first, a CSR in between: the leaf is still found.
        let leaf_end = pem.find("-----END CERTIFICATE-----").unwrap() + 26;
        let (leaf, ca) = (&pem[..leaf_end], &pem[leaf_end..]);
        let csr = "-----BEGIN CERTIFICATE REQUEST-----\nAAAA\n-----END CERTIFICATE REQUEST-----\n";
        assert!(usable(&format!("{ca}{csr}{leaf}"), "a.example").is_ok());
        assert!(usable_for_site(&pem, "a.example").is_ok());
        let bare = ca_issued(&["b.example"]);
        assert!(
            usable_for_site(&bare, "b.example")
                .unwrap_err()
                .contains("www.b.example")
        );
        // A host under a registrable domain is served without www.
        let sub = ca_issued(&["shop.b.example"]);
        assert!(usable_for_site(&sub, "shop.b.example").is_ok());
    }
}
