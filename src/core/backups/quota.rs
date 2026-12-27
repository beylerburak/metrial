//! Backup quota of a plan: max local backups and max total size, 0 = unlimited. Runs that use
//! this server's disk count: on the built-in local storage, or on a shared `local` folder that
//! customers may use but do not own. Backup plan runs are the operator's and never count.
use super::*;

/// Whether backups on `dest` count against the plan of the subscription. [`quota`] selects the
/// stored backups by the same rule.
pub(super) fn counts(dest: &destinations::Row) -> bool {
    dest.builtin || (dest.kind == "local" && dest.customer_id.is_none() && dest.customer_access)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Quota {
    pub subscription_id: i64,
    /// Local archives that finished successfully.
    pub used_count: i64,
    /// Total size of those archives in bytes.
    pub used_bytes: i64,
    /// Plan limit of local backups; 0 = unlimited.
    pub max_count: i32,
    /// Plan limit of total local backup size in MB; 0 = unlimited.
    pub max_mb: i32,
}

impl Quota {
    /// The conflict message when one more backup would not fit; `None` when it does.
    ///
    /// The size of the new archive is unknown in advance, so the size limit is checked against
    /// what is stored already.
    pub fn exceeded(&self) -> Option<String> {
        if !crate::core::plans::has_room(self.max_count, self.used_count) {
            return Some(format!(
                "backup quota reached: the plan allows {} local backup(s); remove one first",
                self.max_count
            ));
        }
        if self.max_mb > 0 && self.used_bytes >= i64::from(self.max_mb) * 1024 * 1024 {
            return Some(format!(
                "backup quota reached: the plan allows {} MB of local backups; remove one first",
                self.max_mb
            ));
        }
        None
    }
}

/// Usage of a subscription's local backups against its plan.
pub async fn quota(core: &Core, subscription_id: i64) -> CoreResult<Quota> {
    let (max_count, max_mb): (i32, i32) = sqlx::query_as(
        "SELECT p.backup_max_count, p.backup_max_mb FROM subscriptions s
         JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id = $1",
    )
    .bind(subscription_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    let (used_count, used_bytes): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(sum(b.size_bytes), 0)::bigint FROM backups b
         LEFT JOIN backup_destinations d ON d.id = b.destination_id
         WHERE b.subscription_id = $1 AND b.status = 'succeeded' AND b.plan_id IS NULL
           AND (d.builtin
                OR (d.kind = 'local' AND d.customer_id IS NULL AND d.customer_access)
                OR (b.destination_id IS NULL AND b.target = 'local'))",
    )
    .bind(subscription_id)
    .fetch_one(&core.db)
    .await?;
    Ok(Quota {
        subscription_id,
        used_count,
        used_bytes,
        max_count,
        max_mb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(count: i64, mb: i64, max_count: i32, max_mb: i32) -> Quota {
        Quota {
            subscription_id: 1,
            used_count: count,
            used_bytes: mb * 1024 * 1024,
            max_count,
            max_mb,
        }
    }

    #[test]
    fn this_servers_disk_counts() {
        let dest = |kind: &str, builtin, customer_id, customer_access| destinations::Row {
            id: 1,
            name: "d".into(),
            kind: kind.into(),
            customer_id,
            customer_access,
            builtin,
            folder: String::new(),
            config: String::new(),
            status: "ok".into(),
            status_message: None,
            account: None,
            created_at: Default::default(),
            updated_at: Default::default(),
            folder_id: None,
            folder_name: None,
        };
        assert!(counts(&dest("local", true, None, true)));
        assert!(counts(&dest("local", false, None, true)));
        // The operator's own folder, a customer's own folder and remote storage.
        assert!(!counts(&dest("local", false, None, false)));
        assert!(!counts(&dest("local", false, Some(3), false)));
        assert!(!counts(&dest("s3", false, None, true)));
        assert!(!counts(&dest("gdrive", false, None, true)));
    }

    #[test]
    fn zero_is_unlimited() {
        assert_eq!(q(500, 99_999, 0, 0).exceeded(), None);
    }

    #[test]
    fn count_and_size_limits() {
        assert_eq!(q(2, 1, 3, 0).exceeded(), None);
        assert!(
            q(3, 1, 3, 0)
                .exceeded()
                .unwrap()
                .contains("3 local backup(s)")
        );
        assert_eq!(q(1, 99, 0, 100).exceeded(), None);
        assert!(
            q(1, 100, 0, 100)
                .exceeded()
                .unwrap()
                .contains("100 MB of local backups")
        );
    }
}
