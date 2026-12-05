use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Serialize)]
pub struct Version {
    pub version: &'static str,
    pub commit: &'static str,
    pub build_date: &'static str,
}

pub fn version() -> Version {
    Version {
        version: env!("CARGO_PKG_VERSION"),
        commit: env!("METRIAL_BUILD_COMMIT"),
        build_date: env!("METRIAL_BUILD_DATE"),
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "metrial {} (commit {}, built {})",
            self.version, self.commit, self.build_date
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_version_with_commit_and_date() {
        let version = Version {
            version: "1.2.3",
            commit: "abc1234-dirty",
            build_date: "2026-12-05",
        };
        assert_eq!(
            version.to_string(),
            "metrial 1.2.3 (commit abc1234-dirty, built 2026-12-05)"
        );
        assert_eq!(
            serde_json::to_value(&version).unwrap(),
            serde_json::json!({
                "version": "1.2.3",
                "commit": "abc1234-dirty",
                "build_date": "2026-12-05"
            })
        );
    }
}
