//! The other name of a project. One with a customer is that customer's subscription, and before
//! there were projects without one everything was called that; what people scripted stays valid. Each way in translates once, before routing and before
//! any access check, so everything behind it knows one name:
//!
//! - HTTP: `/api/subscriptions/...` is `/api/projects/...` ([`rewrite_path`]);
//! - CLI: `metrial subscription ...` and `--subscription(s)` ([`noun`], [`flag`]);
//! - MCP: `subscription_*` tools and their `subscription` arguments ([`tool`], [`arguments`]).
//!
//! Unchanged on purpose: the database (`subscriptions`, `subscription_id`; the previous release
//! must run on it, see core/schema.rs), JSON fields of answers, action names in the action log and
//! error codes. The panel words each record by its owner (docs/ui.md, "Information architecture").

use axum::http::{Request, Uri};
use serde_json::Value;

const OLD_PATH: &str = "/api/subscriptions";
const NEW_PATH: &str = "/api/projects";

/// Sends a request for an old API path to the new one. Wraps the whole router: a layer inside
/// it would run after routing.
pub fn rewrite_path<B>(mut req: Request<B>) -> Request<B> {
    let Some(rest) = req
        .uri()
        .path_and_query()
        .and_then(|p| p.as_str().strip_prefix(OLD_PATH))
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
    else {
        return req;
    };
    if let Ok(path) = format!("{NEW_PATH}{rest}").parse() {
        let mut parts = req.uri().clone().into_parts();
        parts.path_and_query = Some(path);
        if let Ok(uri) = Uri::from_parts(parts) {
            *req.uri_mut() = uri;
        }
    }
    req
}

/// The CLI noun.
pub fn noun(noun: String) -> String {
    if noun == "subscription" {
        "project".into()
    } else {
        noun
    }
}

/// A CLI flag without its dashes.
pub fn flag(name: &str) -> &str {
    match name {
        "subscription" => "project",
        "subscriptions" => "projects",
        name => name,
    }
}

/// An MCP tool's name.
pub fn tool(name: &str) -> String {
    match name.strip_prefix("subscription_") {
        Some(rest) => format!("project_{rest}"),
        None => name.to_string(),
    }
}

/// An MCP tool's arguments. `Err` when one is given under both names: the access check must see
/// the record the tool works on.
pub fn arguments(mut args: Value) -> Result<Value, String> {
    if let Some(map) = args.as_object_mut() {
        for (old, new) in [
            ("subscription", "project"),
            ("subscription_id", "project_id"),
        ] {
            if let Some(value) = map.remove(old)
                && map.insert(new.into(), value).is_some()
            {
                return Err(format!("{new} and {old} are the same argument"));
            }
        }
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn path(uri: &str) -> String {
        rewrite_path(Request::get(uri).body(()).unwrap())
            .uri()
            .to_string()
    }

    #[test]
    fn old_paths_reach_the_new_routes() {
        assert_eq!(path("/api/subscriptions"), "/api/projects");
        assert_eq!(
            path("/api/subscriptions?attention=1"),
            "/api/projects?attention=1"
        );
        assert_eq!(
            path("/api/subscriptions/4/files?path=%2Fa%20b"),
            "/api/projects/4/files?path=%2Fa%20b"
        );
        assert_eq!(
            path("https://panel.test/api/subscriptions/4"),
            "https://panel.test/api/projects/4"
        );
        for other in [
            "/api/subscriptionsx",
            "/subscriptions/4",
            "/api/projects/4",
            "/api/domains?next=/api/subscriptions",
        ] {
            assert_eq!(path(other), other);
        }
    }

    #[test]
    fn old_words() {
        assert_eq!(noun("subscription".into()), "project");
        assert_eq!(noun("domain".into()), "domain");
        assert_eq!(flag("subscription"), "project");
        assert_eq!(flag("subscriptions"), "projects");
        assert_eq!(tool("subscription_show"), "project_show");
        assert_eq!(tool("git_show"), "git_show");
        assert_eq!(
            arguments(json!({"subscription": 4, "subscription_id": 5, "path": "/"})).unwrap(),
            json!({"project": 4, "project_id": 5, "path": "/"})
        );
        assert_eq!(arguments(Value::Null).unwrap(), Value::Null);
        assert!(arguments(json!({"subscription": 4, "project": 5})).is_err());
        assert!(arguments(json!({"subscription_id": 4, "project_id": 4})).is_err());
    }
}
