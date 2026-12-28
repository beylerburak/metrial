//! Cloudflare address records for private domains. Read all exact names before changing any.
use std::{collections::BTreeMap, net::IpAddr, time::Duration};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{Cloudflare, TlsError, dns_error};
use crate::{core::domains::DnsRecord, hosting::validate::valid_domain};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Existing {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub content: String,
    pub proxied: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Remote {
    id: String,
    #[serde(flatten)]
    record: Existing,
}

#[derive(Debug, Serialize)]
pub struct FailedChange {
    pub operation: &'static str,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PublishResult {
    Conflict {
        existing: Vec<Existing>,
        desired: Vec<DnsRecord>,
        confirmation: String,
    },
    Applied {
        created: Vec<DnsRecord>,
        unchanged: Vec<DnsRecord>,
        removed: Vec<Existing>,
    },
    Incomplete {
        created: Vec<DnsRecord>,
        unchanged: Vec<DnsRecord>,
        removed: Vec<Existing>,
        failed: FailedChange,
    },
}

#[derive(Serialize)]
struct Changes<'a> {
    zone: String,
    remove: Vec<Remote>,
    create: Vec<&'a DnsRecord>,
    keep: Vec<&'a DnsRecord>,
}

fn api_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn normalized(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

fn same(existing: &Existing, desired: &DnsRecord) -> bool {
    !existing.proxied
        && existing.kind == desired.kind
        && existing
            .content
            .parse::<IpAddr>()
            .is_ok_and(|ip| Ok(ip) == desired.value.parse::<IpAddr>())
}

impl Cloudflare {
    async fn at_name(&self, zone: &str, name: &str) -> Result<Vec<Remote>, TlsError> {
        let mut matching = Vec::new();
        // Refuse if the name has more records than we can review. A full page must be
        // followed by another request even if no relevant record was on that page.
        for page in 1..=10 {
            let path =
                format!("/zones/{zone}/dns_records?name.exact={name}&per_page=100&page={page}");
            let value = self
                .call(Method::GET, &path, None)
                .await
                .map_err(|_| dns_error(format!("could not list DNS records for {name}")))?;
            let entries = value
                .as_array()
                .ok_or_else(|| dns_error("unexpected DNS record list"))?;
            for entry in entries {
                let Some(kind) = entry["type"].as_str() else {
                    return Err(dns_error("unexpected DNS record type"));
                };
                if !matches!(kind, "A" | "AAAA" | "CNAME") {
                    continue;
                }
                let mut row: Remote = serde_json::from_value(entry.clone())
                    .map_err(|_| dns_error("unexpected DNS address record"))?;
                if normalized(&row.record.name) != name {
                    continue;
                }
                if !api_id(&row.id)
                    || row.record.content.len() > 254
                    || row.record.content.chars().any(char::is_control)
                {
                    return Err(dns_error("invalid DNS address record"));
                }
                row.record.name = name.into();
                matching.push(row);
            }
            if entries.len() < 100 {
                matching.sort_by(|a, b| a.id.cmp(&b.id));
                return Ok(matching);
            }
        }
        Err(dns_error(format!(
            "too many DNS records to review for {name}"
        )))
    }

    async fn inspect<'a>(&self, desired: &'a [DnsRecord]) -> Result<Vec<Changes<'a>>, TlsError> {
        let mut by_name = BTreeMap::<_, Vec<_>>::new();
        for record in desired {
            if !valid_domain(&record.name) {
                return Err(dns_error("invalid name for a DNS address record"));
            }
            by_name
                .entry(record.name.as_str())
                .or_default()
                .push(record);
        }
        let mut out = Vec::new();
        for (name, wanted) in by_name {
            let zone = self
                .zone_of(name)
                .await
                .map_err(|_| dns_error(format!("no accessible Cloudflare zone for {name}")))?;
            if !api_id(&zone) {
                return Err(dns_error("invalid Cloudflare zone identifier"));
            }
            let current = self.at_name(&zone, name).await?;
            let (keep, create) = wanted
                .iter()
                .copied()
                .partition(|r| current.iter().any(|entry| same(&entry.record, r)));
            let remove = current
                .into_iter()
                .filter(|entry| !wanted.iter().any(|r| same(&entry.record, r)))
                .collect();
            out.push(Changes {
                zone,
                remove,
                create,
                keep,
            });
        }
        Ok(out)
    }

    /// The confirmation binds the domain/provider, desired records, and exactly the
    /// provider records to remove. A changed set requires a new review.
    pub async fn publish_addresses(
        &self,
        domain_id: i64,
        provider_id: i64,
        desired: &[DnsRecord],
        confirm: Option<&str>,
    ) -> Result<PublishResult, TlsError> {
        let changes = tokio::time::timeout(Duration::from_secs(30), self.inspect(desired))
            .await
            .map_err(|_| dns_error("DNS record review timed out"))??;
        let existing: Vec<_> = changes
            .iter()
            .flat_map(|g| &g.remove)
            .map(|r| r.record.clone())
            .collect();
        if !existing.is_empty() {
            let snapshot = serde_json::to_vec(&(domain_id, provider_id, desired, &changes))
                .map_err(|_| dns_error("cannot encode DNS record review"))?;
            let confirmation = URL_SAFE_NO_PAD.encode(Sha256::digest(snapshot));
            if confirm != Some(confirmation.as_str()) {
                return Ok(PublishResult::Conflict {
                    existing,
                    desired: desired.to_vec(),
                    confirmation,
                });
            }
        }

        let mut created = Vec::new();
        let mut removed = Vec::new();
        let unchanged = changes
            .iter()
            .flat_map(|g| g.keep.iter().map(|r| (*r).clone()))
            .collect();
        for group in changes {
            let path = format!("/zones/{}/dns_records", group.zone);
            for record in group.remove {
                if self
                    .call(Method::DELETE, &format!("{path}/{}", record.id), None)
                    .await
                    .is_err()
                {
                    return Ok(PublishResult::Incomplete {
                        created,
                        unchanged,
                        removed,
                        failed: FailedChange {
                            operation: "remove",
                            name: record.record.name,
                            kind: record.record.kind,
                            value: record.record.content,
                        },
                    });
                }
                removed.push(record.record);
            }
            for record in group.create {
                let body = json!({
                    "type": record.kind, "name": record.name, "content": record.value,
                    "ttl": 60, "proxied": false,
                });
                if self
                    .call(Method::POST, &path, Some(body.to_string()))
                    .await
                    .is_err()
                {
                    return Ok(PublishResult::Incomplete {
                        created,
                        unchanged,
                        removed,
                        failed: FailedChange {
                            operation: "create",
                            name: record.name.clone(),
                            kind: record.kind.into(),
                            value: record.value.clone(),
                        },
                    });
                }
                created.push(record.clone());
            }
        }
        Ok(PublishResult::Applied {
            created,
            unchanged,
            removed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::tls::dnsprov::tests::mock;

    const ZONE: &str = r#"{"success":true,"result":[{"id":"zone1"}]}"#;
    const EMPTY: &str = r#"{"success":true,"result":[]}"#;
    const OK: &str = r#"{"success":true,"result":{"id":"new1"}}"#;
    const CNAME: &str = r#"{"success":true,"result":[{"id":"old1","type":"CNAME","name":"app.example.test","content":"other.example.test","proxied":false}]}"#;
    const CHANGED: &str = r#"{"success":true,"result":[{"id":"old1","type":"CNAME","name":"app.example.test","content":"changed.example.test","proxied":false}]}"#;
    const IDENTICAL: &str = r#"{"success":true,"result":[{"id":"rec1","type":"A","name":"app.example.test","content":"100.64.0.1","proxied":false},{"id":"rec2","type":"AAAA","name":"app.example.test","content":"fd7a:115c:a1e0:0:0:0:0:1","proxied":false},{"id":"txt","type":"TXT","name":"app.example.test","content":"keep"}]}"#;
    const PROXIED: &str = r#"{"success":true,"result":[{"id":"rec1","type":"A","name":"app.example.test","content":"100.64.0.1","proxied":true}]}"#;

    fn desired() -> Vec<DnsRecord> {
        vec![
            DnsRecord {
                name: "app.example.test".into(),
                kind: "A",
                value: "100.64.0.1".into(),
            },
            DnsRecord {
                name: "app.example.test".into(),
                kind: "AAAA",
                value: "fd7a:115c:a1e0::1".into(),
            },
        ]
    }

    #[tokio::test]
    async fn address_dns_checks_every_name_before_writing_and_rechecks_confirmation() {
        let (url, seen) = mock(vec![
            ZONE, EMPTY, ZONE, CNAME, // first review
            ZONE, EMPTY, ZONE, CHANGED, // stale confirmation
            ZONE, EMPTY, ZONE, CHANGED, // approved replacement
            OK, OK, // both records of the first name
            OK, OK, OK, // remove the CNAME, create both records
        ])
        .await;
        let cf = Cloudflare::with_base("fixture-token", &url);
        let mut desired = desired();
        desired.extend(desired.clone().into_iter().map(|r| DnsRecord {
            name: "another.example.test".into(),
            ..r
        }));
        let review = cf.publish_addresses(1, 1, &desired, None).await.unwrap();
        let PublishResult::Conflict {
            existing,
            confirmation,
            ..
        } = review
        else {
            panic!("{review:?}")
        };
        assert_eq!(existing[0].content, "other.example.test");
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .all(|(line, _, _)| line.starts_with("GET "))
        );
        let review = cf
            .publish_addresses(1, 1, &desired, Some(&confirmation))
            .await
            .unwrap();
        let PublishResult::Conflict {
            existing,
            confirmation,
            ..
        } = review
        else {
            panic!("{review:?}")
        };
        assert_eq!(existing[0].content, "changed.example.test");
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .all(|(line, _, _)| line.starts_with("GET "))
        );
        let result = cf
            .publish_addresses(1, 1, &desired, Some(&confirmation))
            .await
            .unwrap();
        let PublishResult::Applied {
            created,
            removed,
            unchanged,
        } = result
        else {
            panic!("{result:?}")
        };
        assert_eq!(created.len(), 4);
        assert!(unchanged.is_empty());
        assert_eq!(removed.len(), 1);
        let requests = seen.lock().unwrap();
        assert_eq!(
            requests
                .iter()
                .filter(|(line, _, _)| line.starts_with("DELETE "))
                .count(),
            1
        );
        assert!(
            requests
                .iter()
                .filter(|(line, _, _)| line.starts_with("POST "))
                .all(|(_, _, body)| {
                    let body: serde_json::Value = serde_json::from_str(body).unwrap();
                    body["proxied"] == false
                        && matches!(
                            body["name"].as_str(),
                            Some("app.example.test" | "another.example.test")
                        )
                })
        );
    }

    #[tokio::test]
    async fn address_dns_keeps_identical_records_and_treats_proxy_as_a_conflict() {
        let (url, seen) = mock(vec![ZONE, IDENTICAL, ZONE, PROXIED]).await;
        let cf = Cloudflare::with_base("fixture-token", &url);
        let result = cf.publish_addresses(1, 1, &desired(), None).await.unwrap();
        assert!(
            matches!(result, PublishResult::Applied { created, unchanged, removed } if created.is_empty() && removed.is_empty() && unchanged.len() == 2)
        );
        let result = cf.publish_addresses(1, 1, &desired(), None).await.unwrap();
        assert!(
            matches!(result, PublishResult::Conflict { existing, .. } if existing.len() == 1 && existing[0].proxied)
        );
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .all(|(line, _, _)| line.starts_with("GET "))
        );
    }

    #[tokio::test]
    async fn address_dns_reports_exactly_which_record_was_confirmed_before_a_failure() {
        let (url, _) = mock(vec![
            ZONE,
            EMPTY,
            OK,
            r#"{"success":false,"errors":[{"code":42,"message":"fixture-token"}]}"#,
        ])
        .await;
        let cf = Cloudflare::with_base("fixture-token", &url);
        let result = cf.publish_addresses(1, 1, &desired(), None).await.unwrap();
        assert!(
            !serde_json::to_string(&result)
                .unwrap()
                .contains("fixture-token")
        );
        let PublishResult::Incomplete {
            created,
            removed,
            unchanged,
            failed,
        } = result
        else {
            panic!("{result:?}")
        };
        assert_eq!(created, desired()[..1]);
        assert!(removed.is_empty() && unchanged.is_empty());
        assert_eq!((failed.operation, failed.kind.as_str()), ("create", "AAAA"));
    }
}
