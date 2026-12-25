//! Server URLs for the tests that need a real database.

/// The URL in `key`. Without it the test is skipped, except in CI, where a missing server
/// is a broken workflow and fails the test.
pub fn server_url(key: &str) -> Option<String> {
    let url = std::env::var(key).ok().filter(|v| !v.is_empty());
    if url.is_none() {
        assert!(
            std::env::var("CI").as_deref() != Ok("true"),
            "{key} must be set in CI"
        );
        eprintln!("skipped: {key} not set");
    }
    url
}
