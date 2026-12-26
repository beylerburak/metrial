//! What a notification looks like on each kind of channel and how it is sent.

use std::time::Duration;

use ring::hmac;
use serde_json::{Value, json};

use crate::hosting::smtp::{self, Message};

/// A notification rendered once for all channels.
pub struct Payload {
    pub kind: String,
    pub id: Option<i64>,
    pub title: String,
    pub label: String,
    pub subscription_id: Option<i64>,
    pub detail: Value,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    pub panel_url: Option<String>,
}

impl Payload {
    pub fn test(panel_url: Option<String>) -> Self {
        Self {
            kind: "test".into(),
            id: None,
            title: "Test notification".into(),
            label: "This channel works.".into(),
            subscription_id: None,
            detail: Value::Null,
            created_at: Some(chrono::Utc::now()),
            panel_url,
        }
    }

    pub fn title_for(kind: &str) -> String {
        match kind {
            "subscription.expiring" => "Subscription expiring",
            "subscription.expired" => "Subscription expired and suspended",
            "deployment.failed" => "Deployment failed",
            "subscription.provision_failed" => "Provisioning failed",
            "ssl.renew_failed" | "certificate.renew_failed" => "Certificate renewal failed",
            "backup.failed" => "Backup failed",
            "backup_plan.failed" => "Server backup failed",
            "monitor.firing" => "Alert firing",
            "monitor.resolved" => "Alert resolved",
            "system.update_available" => "Update available",
            other => other,
        }
        .to_string()
    }

    /// Plain text for email and Telegram.
    pub fn text(&self) -> String {
        let mut out = format!("[Metrial] {}\n{}", self.title, self.label);
        if let Some(error) = self.detail.get("error").and_then(Value::as_str) {
            out.push_str(&format!(
                "\n{}",
                error.chars().take(300).collect::<String>()
            ));
        }
        if let Some(url) = &self.panel_url {
            out.push_str(&format!("\n{url}"));
        }
        out
    }

    pub fn json(&self) -> Value {
        json!({
            "event": self.kind,
            "id": self.id,
            "title": self.title,
            "label": self.label,
            "subscription_id": self.subscription_id,
            "detail": self.detail,
            "created_at": self.created_at,
            "panel_url": self.panel_url,
        })
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

/// `sha256=<hex>` over the exact body bytes.
pub fn signature(secret: &str, body: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let tag = hmac::sign(&key, body);
    let hex: String = tag.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

pub async fn webhook(url: &str, secret: Option<&str>, p: &Payload) -> Result<(), String> {
    let body = serde_json::to_vec(&p.json()).map_err(|e| e.to_string())?;
    let mut req = client()?
        .post(url)
        .header("content-type", "application/json")
        .header("user-agent", "metrial");
    if let Some(secret) = secret {
        req = req.header("x-metrial-signature", signature(secret, &body));
    }
    let resp = req
        .body(body)
        .send()
        .await
        .map_err(|e| format!("request failed: {}", e.without_url()))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(format!("the webhook answered {}", resp.status()))
    }
}

pub async fn telegram(token: &str, chat_id: &str, p: &Payload) -> Result<(), String> {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    let resp = client()?
        .post(url)
        .header("content-type", "application/json")
        .body(
            json!({ "chat_id": chat_id, "text": p.text(), "disable_web_page_preview": true })
                .to_string(),
        )
        .send()
        .await
        .map_err(|e| format!("request failed: {}", e.without_url()))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let desc = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["description"].as_str().map(String::from))
            .unwrap_or_default();
        Err(format!("Telegram answered {status} {desc}"))
    }
}

pub async fn email(cfg: &smtp::SmtpConfig, to: &str, p: &Payload) -> Result<(), String> {
    let subject = format!("[Metrial] {}", p.title);
    let mut errors = Vec::new();
    for addr in to.split(',') {
        let msg = Message {
            to: addr,
            subject: &subject,
            body: &p.text(),
        };
        if let Err(e) = smtp::send(cfg, &msg).await {
            errors.push(e.to_string());
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_a_known_vector() {
        // RFC 4231 test case 2.
        assert_eq!(
            signature("Jefe", b"what do ya want for nothing?"),
            "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn text_has_label_error_and_link() {
        let mut p = Payload::test(Some("https://p.example.com".into()));
        p.detail = json!({"error": "boom"});
        let t = p.text();
        assert!(t.contains("boom") && t.contains("https://p.example.com"));
    }
}
