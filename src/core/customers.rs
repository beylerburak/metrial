//! Customers: who a subscription belongs to.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    as_id,
    plans::in_use,
    subscriptions::{self, Subscription},
};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub created_at: DateTime<Utc>,
    pub phone: Option<String>,
    pub company: Option<String>,
    pub notes: Option<String>,
}

/// Input of create and update. Optional fields left empty are stored as `null`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct NewCustomer {
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl NewCustomer {
    /// The current values of `c`, as the base for a partial change (CLI, MCP).
    pub fn from_customer(c: &Customer) -> Self {
        Self {
            name: c.name.clone(),
            email: c.email.clone(),
            phone: c.phone.clone(),
            company: c.company.clone(),
            notes: c.notes.clone(),
        }
    }
}

/// A partial change for adapters that take single fields (CLI flags, MCP arguments). An empty
/// string clears an optional field.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct CustomerChanges {
    pub name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub company: Option<String>,
    pub notes: Option<String>,
}

impl CustomerChanges {
    /// `base` with every given field replaced.
    pub fn apply(self, base: NewCustomer) -> NewCustomer {
        NewCustomer {
            name: self.name.unwrap_or(base.name),
            email: self.email.unwrap_or(base.email),
            phone: self.phone.or(base.phone),
            company: self.company.or(base.company),
            notes: self.notes.or(base.notes),
        }
    }
}

/// A customer plus their subscriptions (the detail page).
#[derive(Debug, Serialize)]
pub struct CustomerDetail {
    #[serde(flatten)]
    pub customer: Customer,
    pub subscriptions: Vec<Subscription>,
}

macro_rules! columns {
    () => {
        "id, name, email, created_at, phone, company, notes"
    };
}

pub async fn list(core: &Core) -> CoreResult<Vec<Customer>> {
    Ok(sqlx::query_as::<_, Customer>(concat!(
        "SELECT ",
        columns!(),
        " FROM customers ORDER BY id"
    ))
    .fetch_all(&core.db)
    .await?)
}

/// A customer by id or email.
pub async fn find(core: &Core, key: &str) -> CoreResult<Customer> {
    let row = match as_id(key) {
        Some(id) => {
            sqlx::query_as::<_, Customer>(concat!(
                "SELECT ",
                columns!(),
                " FROM customers WHERE id = $1"
            ))
            .bind(id)
            .fetch_optional(&core.db)
            .await?
        }
        None => {
            sqlx::query_as::<_, Customer>(concat!(
                "SELECT ",
                columns!(),
                " FROM customers WHERE email = $1"
            ))
            .bind(key.trim().to_lowercase())
            .fetch_optional(&core.db)
            .await?
        }
    };
    row.ok_or_else(|| CoreError::not_found("customer"))
}

pub async fn get(core: &Core, id: i64) -> CoreResult<CustomerDetail> {
    let customer = find(core, &id.to_string()).await?;
    let subscriptions = subscriptions::list_for_customer(core, id).await?;
    Ok(CustomerDetail {
        customer,
        subscriptions,
    })
}

pub async fn create(core: &Core, actor: &Actor, input: NewCustomer) -> CoreResult<Customer> {
    crate::core::access::require_operator(actor)?;
    let mut log = Entry::new("customer.create");
    log.label(input.email.trim().to_lowercase());
    let result = insert(core, input).await;
    if let Ok(customer) = &result {
        log.set_target("customer", customer.id);
    }
    log.finish(core, actor, result).await
}

async fn insert(core: &Core, c: NewCustomer) -> CoreResult<Customer> {
    let c = validate(c)?;
    Ok(sqlx::query_as::<_, Customer>(concat!(
        "INSERT INTO customers (name, email, phone, company, notes) VALUES ($1, $2, $3, $4, $5)
         RETURNING ",
        columns!(),
        ""
    ))
    .bind(&c.name)
    .bind(&c.email)
    .bind(&c.phone)
    .bind(&c.company)
    .bind(&c.notes)
    .fetch_one(&core.db)
    .await?)
}

/// Replaces name, email, phone, company and notes.
pub async fn update(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: NewCustomer,
) -> CoreResult<Customer> {
    crate::core::access::require_operator(actor)?;
    let mut log = Entry::new("customer.update");
    log.set_target("customer", id);
    log.label(input.email.trim().to_lowercase());
    let result = change(core, id, input).await;
    log.finish(core, actor, result).await
}

async fn change(core: &Core, id: i64, c: NewCustomer) -> CoreResult<Customer> {
    let c = validate(c)?;
    sqlx::query_as::<_, Customer>(concat!(
        "UPDATE customers SET name = $2, email = $3, phone = $4, company = $5, notes = $6
         WHERE id = $1 RETURNING ",
        columns!(),
        ""
    ))
    .bind(id)
    .bind(&c.name)
    .bind(&c.email)
    .bind(&c.phone)
    .bind(&c.company)
    .bind(&c.notes)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("customer"))
}

/// Deletes a customer. `Conflict` while they have subscriptions.
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<Customer> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("customer.remove");
    log.set_target("customer", id);
    let result = delete(core, id).await;
    if let Ok(c) = &result {
        log.label(&c.email);
    }
    log.finish(core, actor, result).await
}

async fn delete(core: &Core, id: i64) -> CoreResult<Customer> {
    let mut tx = core.db.begin().await?;
    let found = sqlx::query("SELECT 1 FROM customers WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if found.is_none() {
        return Err(CoreError::not_found("customer"));
    }
    let used: i64 = sqlx::query_scalar("SELECT count(*) FROM subscriptions WHERE customer_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if used > 0 {
        return Err(CoreError::conflict(in_use("customer", used)));
    }
    let customer = sqlx::query_as::<_, Customer>(concat!(
        "DELETE FROM customers WHERE id = $1 RETURNING ",
        columns!(),
        ""
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(customer)
}

/// `NotFound` unless customer `id` exists; holds it (`FOR SHARE`) so a concurrent delete
/// waits until the subscription that names it is committed.
pub(crate) async fn lock_existing(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i64,
) -> CoreResult<()> {
    sqlx::query("SELECT 1 FROM customers WHERE id = $1 FOR SHARE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .map(|_| ())
        .ok_or_else(|| CoreError::not_found("customer"))
}

/// Empty optional text becomes `None`.
fn optional(value: Option<String>, max: usize, what: &str) -> CoreResult<Option<String>> {
    let value = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    match value {
        Some(v) if v.chars().count() > max => Err(CoreError::invalid(format!(
            "{what} is too long (at most {max} characters)"
        ))),
        v => Ok(v),
    }
}

fn validate(c: NewCustomer) -> CoreResult<NewCustomer> {
    let name = c.name.trim().to_string();
    let email = c.email.trim().to_lowercase();
    if name.is_empty() {
        return Err(CoreError::invalid("name is required"));
    }
    let valid_email = email
        .split_once('@')
        .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty())
        && !email.chars().any(char::is_whitespace);
    if !valid_email {
        return Err(CoreError::invalid("invalid email"));
    }
    let phone = optional(c.phone, 40, "phone")?;
    if let Some(p) = &phone
        && !p
            .chars()
            .all(|ch| ch.is_ascii_digit() || " +-()./".contains(ch))
    {
        return Err(CoreError::invalid("invalid phone number"));
    }
    Ok(NewCustomer {
        name,
        email,
        phone,
        company: optional(c.company, 200, "company")?,
        notes: optional(c.notes, 4000, "notes")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn customer(name: &str, email: &str) -> NewCustomer {
        NewCustomer {
            name: name.into(),
            email: email.into(),
            ..Default::default()
        }
    }

    #[test]
    fn normalises_and_validates() {
        let c = validate(NewCustomer {
            phone: Some(" +90 (532) 000-00-00 ".into()),
            company: Some("  ".into()),
            notes: Some(" vip ".into()),
            ..customer(" Ann ", " Ann@Example.COM ")
        })
        .unwrap();
        assert_eq!(
            (c.name.as_str(), c.email.as_str()),
            ("Ann", "ann@example.com")
        );
        assert_eq!(c.phone.as_deref(), Some("+90 (532) 000-00-00"));
        assert_eq!(c.company, None, "blank becomes null");
        assert_eq!(c.notes.as_deref(), Some("vip"));

        assert!(validate(customer("", "a@b.c")).is_err());
        assert!(validate(customer("A", "nope")).is_err());
        assert!(validate(customer("A", "@b.c")).is_err());
        assert!(validate(customer("A", "a b@c.d")).is_err());
        let bad_phone = NewCustomer {
            phone: Some("call me".into()),
            ..customer("A", "a@b.c")
        };
        assert!(validate(bad_phone).is_err());
        let long_notes = NewCustomer {
            notes: Some("x".repeat(4001)),
            ..customer("A", "a@b.c")
        };
        assert!(validate(long_notes).is_err());
    }

    #[test]
    fn optional_fields_default_to_none() {
        let c: NewCustomer = serde_json::from_str(r#"{"name":"A","email":"a@b.c"}"#).unwrap();
        assert_eq!((c.phone, c.company, c.notes), (None, None, None));
    }
}
