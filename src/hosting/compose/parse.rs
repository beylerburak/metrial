//! Compose file -> [`StackWire`]. Pure (no DB, no files): YAML is parsed with budgets against
//! alias bombs, every string value is interpolated with the stack's variables, then the
//! supported subset is translated. Anything else is refused with a message that names the key;
//! a few keys that only matter to other platforms (labels, container_name, logging, external
//! networks) are ignored with a warning. See README "Compose stacks".

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

use serde_json::{Map, Value};

use super::{
    Dependency, Health, HealthTest, HostEntry, ImageRef, MAX_SERVICES, Mount, Publish, Restart,
    Service, StackWire, built_image,
    interp::{Vars, interpolate},
    reserved_env, stack_dir, valid_env_key, valid_hostname, valid_service_name, valid_signal,
    valid_user_spec,
};
use crate::hosting::{
    container::{
        image,
        tier::{self, Device, Seccomp, Tier, Ulimit, cap_tier},
        valid_target, valid_volume_name,
    },
    systemd::Limits,
};

pub const MAX_YAML: usize = 256 * 1024;

/// What a stack is translated from.
pub struct Input<'a> {
    pub id: i64,
    pub name: &'a str,
    pub main: &'a str,
    pub user: &'a str,
    /// The absolute home: absolute bind sources must lie inside it.
    pub home: &'a Path,
    /// The compose file's folder relative to the home (relative paths in the file start here).
    pub project: &'a Path,
    pub yaml: &'a str,
    /// Interpolation variables (the stack's environment over the subscription's shared one).
    pub vars: &'a BTreeMap<String, String>,
    pub publish: Vec<Publish>,
    /// The subscription's container tier: what the file may ask for.
    pub ceiling: Tier,
    /// The plan's slice limits (ulimits of `extended` stay within them).
    pub plan: Limits,
}

/// A service as views show it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ServiceInfo {
    pub name: String,
    /// Registry reference, `build <context>` or `image of <service>`.
    pub image: String,
    /// Container ports from `ports` and `expose` (candidates for a route).
    pub ports: Vec<u16>,
    /// Named volumes the service mounts (as declared under `volumes:`), sorted.
    pub volumes: Vec<String>,
    pub depends_on: Vec<String>,
    pub healthcheck: bool,
    pub memory_mb: Option<u64>,
    /// The container tier the service needs.
    pub tier: Tier,
    /// Restart policy as written in compose (`on-failure:3`); `on-failure` when none is set.
    pub restart: String,
    /// The compose file has no `restart:` key for the service (the default applies).
    pub restart_default: bool,
}

#[derive(Debug)]
pub struct Translated {
    pub wire: StackWire,
    pub services: Vec<ServiceInfo>,
    pub warnings: Vec<String>,
}

type R<T> = Result<T, String>;

const TOP_KEYS: [&str; 5] = ["services", "volumes", "networks", "name", "version"];

/// Service keys that are accepted but have no effect here.
const IGNORED_SERVICE_KEYS: [(&str, &str); 7] = [
    ("container_name", "containers are named by the panel"),
    ("labels", "routes are set in the panel"),
    ("logging", "logs go to the journal"),
    ("tty", "no terminal is attached"),
    ("stdin_open", "no terminal is attached"),
    (
        "pull_policy",
        "images are pulled when missing (stack pull refreshes them)",
    ),
    ("memswap_limit", "swap follows the subscription's limits"),
];

pub fn translate(input: &Input) -> R<Translated> {
    if input.yaml.len() > MAX_YAML {
        return Err(format!(
            "the compose file is larger than {} KiB",
            MAX_YAML / 1024
        ));
    }
    if input.yaml.trim().is_empty() {
        return Err("the compose file is empty".into());
    }
    let doc: Value = serde_saphyr::from_str(input.yaml).map_err(|e| {
        let msg = e.to_string();
        let first = msg.lines().next().unwrap_or("").to_string();
        format!("the compose file is not valid YAML: {first}")
    })?;
    let mut vars = Vars::new(input.vars);
    let doc = interpolate_all(doc, &mut vars)?;
    let mut t = Translator {
        input,
        warnings: Vec::new(),
        rootful: false,
    };
    let mut out = t.document(doc)?;
    if !vars.missing.is_empty() {
        let names: Vec<&str> = vars.missing.iter().map(String::as_str).collect();
        out.warnings.insert(
            0,
            format!(
                "not set, used as empty: {} (add them to the stack's environment)",
                names.join(", ")
            ),
        );
    }
    out.wire
        .validate()
        .map_err(|e| e.to_string().replace("invalid ", "invalid value: "))?;
    Ok(out)
}

/// Interpolates every string value (not the keys) and resolves YAML merge keys (`<<`).
fn interpolate_all(v: Value, vars: &mut Vars) -> R<Value> {
    Ok(match v {
        Value::String(s) => Value::String(interpolate(&s, vars)?),
        Value::Array(a) => Value::Array(
            a.into_iter()
                .map(|x| interpolate_all(x, vars))
                .collect::<R<_>>()?,
        ),
        Value::Object(m) => {
            let mut out = Map::new();
            let mut merged = Map::new();
            for (k, x) in m {
                if k == "<<" {
                    let sources = match x {
                        Value::Array(a) => a,
                        other => vec![other],
                    };
                    for s in sources {
                        if let Value::Object(sm) = interpolate_all(s, vars)? {
                            for (sk, sv) in sm {
                                merged.entry(sk).or_insert(sv);
                            }
                        }
                    }
                    continue;
                }
                out.insert(k, interpolate_all(x, vars)?);
            }
            for (k, x) in merged {
                out.entry(k).or_insert(x);
            }
            Value::Object(out)
        }
        other => other,
    })
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "a mapping",
    }
}

/// A scalar as text (numbers and booleans too, as Compose accepts them).
fn scalar(v: &Value, what: &str) -> R<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        other => Err(format!("{what} must be a string, not {}", kind(other))),
    }
}

fn boolean(v: &Value, what: &str) -> R<bool> {
    match v {
        Value::Bool(b) => Ok(*b),
        Value::String(s) if s == "true" || s == "false" => Ok(s == "true"),
        other => Err(format!("{what} must be true or false, not {}", kind(other))),
    }
}

fn strings(v: &Value, what: &str) -> R<Vec<String>> {
    match v {
        Value::Array(a) => a.iter().map(|x| scalar(x, what)).collect(),
        Value::Null => Ok(Vec::new()),
        other => Ok(vec![scalar(other, what)?]),
    }
}

/// A command as Compose reads it: a list, or a string split like a shell (quotes, backslashes;
/// no expansion).
fn command(v: &Value, what: &str) -> R<Option<Vec<String>>> {
    match v {
        Value::Null => Ok(None),
        Value::Array(a) => Ok(Some(a.iter().map(|x| scalar(x, what)).collect::<R<_>>()?)),
        Value::String(s) => split_words(s)
            .map(Some)
            .ok_or_else(|| format!("{what}: unbalanced quotes")),
        other => Err(format!(
            "{what} must be a string or a list, not {}",
            kind(other)
        )),
    }
}

pub fn split_words(s: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        x => cur.push(x),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => {
                            let x = chars.next()?;
                            if !matches!(x, '"' | '\\' | '$' | '`') {
                                cur.push('\\');
                            }
                            cur.push(x);
                        }
                        x => cur.push(x),
                    }
                }
            }
            '\\' => {
                in_word = true;
                cur.push(chars.next()?);
            }
            c if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    Some(out)
}

/// Go-style durations (`1m30s`, `500ms`, `10s`, `2h`) as whole seconds (rounded up). A bare
/// number is seconds.
pub fn duration_secs(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Ok(n) = s.parse::<u32>() {
        return Some(n);
    }
    let mut total_ms: u64 = 0;
    let mut num = String::new();
    let mut chars = s.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
            continue;
        }
        let mut unit = c.to_string();
        if c == 'm' && chars.peek() == Some(&'s') {
            unit.push(chars.next()?);
        }
        if (c == 'u' || c == 'µ' || c == 'n') && chars.peek() == Some(&'s') {
            unit.push(chars.next()?);
        }
        let n: f64 = num.parse().ok()?;
        num.clear();
        let ms = match unit.as_str() {
            "h" => n * 3_600_000.0,
            "m" => n * 60_000.0,
            "s" => n * 1000.0,
            "ms" => n,
            "us" | "µs" | "ns" => 0.0,
            _ => return None,
        };
        total_ms += ms as u64;
        any = true;
    }
    if !num.is_empty() || !any {
        return None;
    }
    u32::try_from(total_ms.div_ceil(1000)).ok()
}

/// Byte sizes (`512m`, `1g`, `1.5G`, `268435456`, `512MB`) in MiB (rounded up).
pub fn size_mib(v: &Value) -> Option<u64> {
    let s = match v {
        Value::Number(n) => return n.as_u64().map(|b| b.div_ceil(1024 * 1024)),
        Value::String(s) => s.trim().to_ascii_lowercase(),
        _ => return None,
    };
    let s = s.trim_end_matches('b');
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: f64 = num.parse().ok()?;
    let bytes = match unit {
        "" => n,
        "k" => n * 1024.0,
        "m" => n * 1024.0 * 1024.0,
        "g" => n * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((bytes as u64).div_ceil(1024 * 1024))
}

/// `base/rel` resolved lexically (`.` and `..`), relative to the home; `None` when it leaves it.
fn join_rel(base: &Path, rel: &str) -> Option<PathBuf> {
    let mut parts: Vec<String> = base
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    for c in Path::new(rel).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::Normal(n) => parts.push(n.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    Some(parts.iter().collect())
}

/// A host path of a compose file (relative to the project folder, or absolute inside the home)
/// as a path relative to the home, made of plain characters.
fn host_path(input: &Input, raw: &str, what: &str) -> R<PathBuf> {
    let home = input.home.to_string_lossy();
    let outside = || {
        format!(
            "{what} {raw}: only folders inside the subscription home ({home}) can be used; write it relative to the compose file (./data)"
        )
    };
    if raw.starts_with('~') {
        return Err(outside());
    }
    let rel = if Path::new(raw).is_absolute() {
        let rest = Path::new(raw)
            .strip_prefix(input.home)
            .map_err(|_| outside())?;
        join_rel(Path::new(""), &rest.to_string_lossy())
    } else {
        join_rel(input.project, raw)
    }
    .ok_or_else(outside)?;
    if rel.as_os_str().is_empty() {
        return Err(format!(
            "{what} {raw}: the home itself cannot be mounted; use a folder in it"
        ));
    }
    let plain = rel
        .to_string_lossy()
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
    if !plain || rel.to_string_lossy().len() > 255 {
        return Err(format!(
            "{what} {raw}: paths may only use letters, digits, '.', '_', '-' and '/'"
        ));
    }
    Ok(rel)
}

fn target(raw: &str, what: &str) -> R<String> {
    let t = raw.trim_end_matches('/');
    if !valid_target(t) {
        return Err(format!(
            "{what} {raw}: the container path must be absolute, of letters, digits, '.', '_', '-' and '/' (not /, /proc, /sys, /dev or /run/secrets)"
        ));
    }
    Ok(t.to_string())
}

struct Translator<'a> {
    input: &'a Input<'a>,
    warnings: Vec<String>,
    /// `x-metrial: {rootful: true}` (allowed: the tier is trusted).
    rootful: bool,
}

/// Parsed but not yet ordered service.
struct Draft {
    service: Service,
    info: ServiceInfo,
    /// `image:` given with a `build:` (other services may use it).
    image_name: Option<String>,
    /// `image:` without a `build:`, as written (resolved against built names later).
    pull: Option<String>,
    pull_never: bool,
    aliases: Vec<String>,
    extra_hosts: Vec<HostEntry>,
}

impl Translator<'_> {
    fn warn(&mut self, w: String) {
        if !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }

    fn document(&mut self, doc: Value) -> R<Translated> {
        let Value::Object(top) = doc else {
            return Err("the compose file must be a mapping with services:".into());
        };
        for k in top.keys() {
            if k.starts_with("x-") || TOP_KEYS.contains(&k.as_str()) {
                continue;
            }
            return Err(match k.as_str() {
                "secrets" | "configs" => format!(
                    "top-level {k} is not supported: put the values in the stack's environment, or mount a file from the home"
                ),
                "include" => "include is not supported: use one compose file".into(),
                _ => format!("top-level key {k} is not supported"),
            });
        }
        let rootful = self.metrial(top.get("x-metrial"))?;
        self.rootful = rootful;
        let volumes = self.top_volumes(top.get("volumes"))?;
        self.top_networks(top.get("networks"))?;
        let services = match top.get("services") {
            Some(Value::Object(s)) if !s.is_empty() => s,
            _ => return Err("the compose file has no services".into()),
        };
        let mut drafts = Vec::new();
        let mut skipped = Vec::new();
        for (name, def) in services {
            let Value::Object(def) = def else {
                return Err(format!("service {name} must be a mapping"));
            };
            let profiled = match def.get("profiles") {
                None | Some(Value::Null) => false,
                Some(Value::Array(a)) => !a.is_empty(),
                Some(_) => true,
            };
            if profiled {
                skipped.push(name.clone());
                continue;
            }
            if !valid_service_name(name) {
                return Err(format!(
                    "service name {name}: lowercase letters, digits, '_' and '-' (max 32, starting with a letter or digit)"
                ));
            }
            drafts.push(self.service(name, def, &volumes)?);
        }
        if !skipped.is_empty() {
            self.warn(format!(
                "not started (they have profiles): {}",
                skipped.join(", ")
            ));
        }
        if drafts.is_empty() {
            return Err("every service has a profile: nothing to run".into());
        }
        if drafts.len() > MAX_SERVICES {
            return Err(format!("at most {MAX_SERVICES} services"));
        }
        for d in &drafts {
            for dep in &d.service.depends_on {
                if skipped.contains(&dep.service) {
                    return Err(format!(
                        "service {}: depends on {}, which has a profile and is not started",
                        d.service.name, dep.service
                    ));
                }
            }
        }
        self.resolve_images(&mut drafts)?;
        let ordered = order(drafts)?;
        let mut hosts: Vec<HostEntry> = Vec::new();
        let mut add_host = |name: &str, ip: &str| {
            if !hosts.iter().any(|h| h.name == name) {
                hosts.push(HostEntry {
                    name: name.to_string(),
                    ip: ip.to_string(),
                });
            }
        };
        for d in &ordered {
            add_host(&d.service.name, "127.0.0.1");
            for a in &d.aliases {
                add_host(a, "127.0.0.1");
            }
        }
        for d in &ordered {
            for h in &d.extra_hosts {
                add_host(&h.name, &h.ip);
            }
        }
        let folders = volumes
            .values()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut services = Vec::new();
        let mut infos = Vec::new();
        for d in ordered {
            infos.push(d.info);
            services.push(d.service);
        }
        let mut wire = StackWire {
            id: self.input.id,
            name: self.input.name.to_string(),
            main: self.input.main.to_string(),
            user: self.input.user.to_string(),
            services,
            folders,
            publish: self.input.publish.clone(),
            hosts,
            tier: Tier::Standard,
            rootful,
        };
        wire.tier = wire.required_tier();
        if wire.tier > self.input.ceiling {
            return Err(format!(
                "the stack needs the {} container tier (this subscription: {})",
                wire.tier, self.input.ceiling
            ));
        }
        Ok(Translated {
            wire,
            services: infos,
            warnings: std::mem::take(&mut self.warnings),
        })
    }

    /// `x-metrial`: metrial's own settings of the stack. `rootful: true` runs the stack with
    /// rootful Podman (`trusted` subscriptions only).
    fn metrial(&mut self, v: Option<&Value>) -> R<bool> {
        let Some(v) = v else { return Ok(false) };
        let Value::Object(m) = v else {
            return Err("x-metrial must be a mapping".into());
        };
        let mut rootful = false;
        for (k, x) in m {
            match k.as_str() {
                "rootful" => rootful = boolean(x, "x-metrial.rootful")?,
                _ => return Err(format!("x-metrial.{k} is not supported (only rootful)")),
            }
        }
        if rootful {
            self.need(Tier::Trusted, "x-metrial.rootful (rootful Podman)")?;
            self.warn("rootful: the stack runs with rootful Podman as root (trusted)".into());
        }
        Ok(rootful)
    }

    /// Refuses `what` unless the subscription's tier allows `tier`.
    fn need(&self, tier: Tier, what: &str) -> R<()> {
        if tier > self.input.ceiling {
            return Err(format!(
                "{what} needs the {tier} container tier (this subscription: {})",
                self.input.ceiling
            ));
        }
        Ok(())
    }

    /// `ulimits`: `name: N` or `name: {soft, hard}`.
    fn ulimits(&mut self, name: &str, v: &Value) -> R<Vec<Ulimit>> {
        let Value::Object(m) = v else {
            return Err(format!("service {name}: ulimits must be a mapping"));
        };
        let num = |x: &Value, what: &str| -> R<i64> {
            match x {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            }
            .ok_or_else(|| format!("service {name}: ulimits.{what} must be a number"))
        };
        let mut out = Vec::new();
        for (k, x) in m {
            if !tier::ULIMITS.iter().any(|(n, _)| n == k) {
                return Err(format!(
                    "service {name}: ulimit {k} is not supported (nofile, nproc, core, memlock, stack)"
                ));
            }
            let (soft, hard) = match x {
                Value::Object(o) => {
                    for key in o.keys() {
                        if key != "soft" && key != "hard" {
                            return Err(format!(
                                "service {name}: ulimits.{k}.{key} is not supported"
                            ));
                        }
                    }
                    let soft = o.get("soft").map(|v| num(v, k)).transpose()?;
                    let hard = o.get("hard").map(|v| num(v, k)).transpose()?;
                    match (soft, hard) {
                        (Some(s), Some(h)) => (s, h),
                        (Some(v), None) | (None, Some(v)) => (v, v),
                        (None, None) => {
                            return Err(format!("service {name}: ulimits.{k} is empty"));
                        }
                    }
                }
                other => {
                    let v = num(other, k)?;
                    (v, v)
                }
            };
            if soft < -1 || hard < -1 || (hard != -1 && (soft == -1 || soft > hard)) {
                return Err(format!(
                    "service {name}: ulimits.{k}: soft must not exceed hard"
                ));
            }
            let u = Ulimit {
                name: k.clone(),
                soft,
                hard,
            };
            let at = format!("service {name}: ulimits.{k}");
            self.need(Tier::Extended, &at)?;
            if self.input.ceiling < Tier::Trusted {
                let max =
                    Ulimit::extended_max(k, self.input.plan.tasks_max, self.input.plan.memory_mb)
                        .unwrap_or(0);
                if soft < 0 || hard < 0 || hard > max {
                    return Err(format!(
                        "{at} must be at most {max} on this plan (unlimited needs the trusted tier)"
                    ));
                }
            }
            out.push(u);
        }
        Ok(out)
    }

    /// Named volumes -> their folders under the home.
    fn top_volumes(&mut self, v: Option<&Value>) -> R<BTreeMap<String, PathBuf>> {
        let mut out = BTreeMap::new();
        let Some(v) = v else { return Ok(out) };
        let Value::Object(m) = v else {
            if v.is_null() {
                return Ok(out);
            }
            return Err("volumes must be a mapping".into());
        };
        for (name, def) in m {
            if !valid_volume_name(name) {
                return Err(format!(
                    "volume name {name}: lowercase letters, digits, '_' and '-' (max 32)"
                ));
            }
            if let Value::Object(opts) = def {
                for (k, x) in opts {
                    match k.as_str() {
                        "name" | "labels" => {}
                        "external" if matches!(x, Value::Bool(false)) => {}
                        "external" => {
                            return Err(format!(
                                "volume {name}: external volumes are not supported (volumes are folders of the stack)"
                            ));
                        }
                        "driver" | "driver_opts" => {
                            return Err(format!(
                                "volume {name}: {k} is not supported (volumes are folders under the home)"
                            ));
                        }
                        _ => return Err(format!("volume {name}: key {k} is not supported")),
                    }
                }
            } else if !def.is_null() {
                return Err(format!("volume {name} must be a mapping or empty"));
            }
            out.insert(
                name.clone(),
                stack_dir(self.input.name).join("volumes").join(name),
            );
        }
        Ok(out)
    }

    fn top_networks(&mut self, v: Option<&Value>) -> R<()> {
        let Some(Value::Object(m)) = v else {
            return Ok(());
        };
        for (name, def) in m {
            let external = def
                .get("external")
                .is_some_and(|e| !matches!(e, Value::Bool(false) | Value::Null));
            if external {
                self.warn(format!(
                    "network {name} is external and ignored: a stack has one private network"
                ));
            } else if def.as_object().is_some_and(|o| !o.is_empty()) {
                self.warn(format!(
                    "network {name}: driver and address settings are ignored (services share the stack's private network; they reach each other by name or 127.0.0.1)"
                ));
            }
        }
        Ok(())
    }

    fn service(
        &mut self,
        name: &str,
        def: &Map<String, Value>,
        volumes: &BTreeMap<String, PathBuf>,
    ) -> R<Draft> {
        let input = self.input;
        let at = |k: &str| format!("service {name}: {k}");
        let mut s = Service {
            name: name.to_string(),
            image: ImageRef::Local {
                service: String::new(),
            },
            entrypoint: None,
            command: None,
            env: BTreeMap::new(),
            env_files: Vec::new(),
            mounts: Vec::new(),
            tmpfs: Vec::new(),
            depends_on: Vec::new(),
            health: None,
            restart: Restart::Unset,
            user: None,
            working_dir: None,
            hostname: None,
            cap_add: Vec::new(),
            cap_drop: Vec::new(),
            init: false,
            read_only: false,
            no_new_privileges: false,
            stop_signal: None,
            stop_grace_secs: None,
            limits: Limits::default(),
            security: Default::default(),
        };
        let mut info = ServiceInfo {
            name: name.to_string(),
            image: String::new(),
            ports: Vec::new(),
            volumes: Vec::new(),
            depends_on: Vec::new(),
            healthcheck: false,
            memory_mb: None,
            tier: Tier::Standard,
            restart: String::new(),
            restart_default: true,
        };
        let mut image_name = None;
        let mut build = None;
        let mut pull_never = false;
        let mut aliases = Vec::new();
        let mut extra_hosts = Vec::new();
        let mut uses_ports = false;
        for (k, v) in def {
            if k.starts_with("x-") {
                continue;
            }
            if let Some((_, why)) = IGNORED_SERVICE_KEYS.iter().find(|(key, _)| key == k) {
                if k == "pull_policy" {
                    pull_never = scalar(v, &at(k))? == "never";
                    continue;
                }
                self.warn(format!("service {name}: {k} is ignored: {why}"));
                continue;
            }
            match k.as_str() {
                "image" => image_name = Some(scalar(v, &at(k))?),
                "build" => build = Some(self.build(name, v)?),
                "command" => s.command = command(v, &at(k))?,
                "entrypoint" => s.entrypoint = command(v, &at(k))?,
                "environment" => self.environment(name, v, &mut s.env)?,
                "env_file" => {
                    for f in env_files(v, &at(k))? {
                        s.env_files.push(host_path(input, &f, &at("env_file"))?);
                    }
                }
                "volumes" => self.volumes(name, v, volumes, &mut s, &mut info.volumes)?,
                "tmpfs" => {
                    for t in strings(v, &at(k))? {
                        if t.contains(':') {
                            return Err(format!(
                                "service {name}: tmpfs options ({t}) are not supported"
                            ));
                        }
                        s.tmpfs.push(target(&t, &at("tmpfs"))?);
                    }
                }
                "depends_on" => s.depends_on = depends_on(name, v)?,
                "healthcheck" => s.health = healthcheck(name, v)?,
                "restart" => s.restart = restart(name, &scalar(v, &at(k))?)?,
                "ports" => {
                    uses_ports = true;
                    info.ports.extend(ports(name, v)?);
                }
                "expose" => {
                    for p in strings(v, &at(k))? {
                        let p = p.split('/').next().unwrap_or_default();
                        let n: u16 = p
                            .parse()
                            .map_err(|_| format!("service {name}: expose {p} is not a port"))?;
                        info.ports.push(n);
                    }
                }
                "network_mode" => {
                    let m = scalar(v, &at(k))?;
                    match m.split_once(':') {
                        Some(("service", other)) => {
                            if !def.contains_key("depends_on") {
                                s.depends_on.push(Dependency {
                                    service: other.to_string(),
                                    healthy: false,
                                });
                            }
                        }
                        _ if m == "bridge" || m == "default" => {}
                        _ if m == "host" => {
                            return Err(format!(
                                "service {name}: network_mode host is not supported (services run in the stack's private network; expose a port on a domain instead)"
                            ));
                        }
                        _ if m.starts_with("container:") => {
                            return Err(format!(
                                "service {name}: network_mode {m} is not supported; use service:<name> (services of a stack share one network anyway)"
                            ));
                        }
                        _ => {
                            return Err(format!(
                                "service {name}: network_mode {m} is not supported"
                            ));
                        }
                    }
                }
                "networks" => aliases.extend(self.service_networks(name, v)?),
                "links" => {
                    for l in strings(v, &at(k))? {
                        if let Some((_, alias)) = l.split_once(':') {
                            aliases.push(alias.to_string());
                        }
                    }
                }
                "extra_hosts" => extra_hosts.extend(extra(name, v)?),
                "hostname" => s.hostname = Some(scalar(v, &at(k))?),
                "user" => s.user = Some(scalar(v, &at(k))?),
                "working_dir" => s.working_dir = Some(target(&scalar(v, &at(k))?, &at(k))?),
                "mem_limit" => s.limits.memory_mb = Some(memory(name, v)?),
                "cpus" => s.limits.cpu_percent = Some(cpus(name, v)?),
                "pids_limit" => s.limits.tasks_max = Some(pids(name, v)?),
                "deploy" => self.deploy(name, v, &mut s.limits)?,
                "cap_add" => {
                    for c in strings(v, &at(k))? {
                        let c = c.trim().to_ascii_uppercase();
                        let c = c.strip_prefix("CAP_").unwrap_or(&c).to_string();
                        let Some(t) = cap_tier(&c) else {
                            return Err(format!("service {name}: cap_add {c} is not a capability"));
                        };
                        if t > self.input.ceiling {
                            let allowed: Vec<&str> = tier::STANDARD_CAPS
                                .iter()
                                .chain(if self.input.ceiling >= Tier::Extended {
                                    tier::EXTENDED_CAPS.iter()
                                } else {
                                    [].iter()
                                })
                                .copied()
                                .collect();
                            return Err(format!(
                                "service {name}: cap_add {c} is not allowed: it needs the {t} container tier (this subscription: {}; allowed: {})",
                                self.input.ceiling,
                                allowed.join(", ")
                            ));
                        }
                        s.cap_add.push(c);
                    }
                }
                "cap_drop" => {
                    for c in strings(v, &at(k))? {
                        let c = c.trim().to_ascii_uppercase();
                        s.cap_drop
                            .push(c.strip_prefix("CAP_").unwrap_or(&c).to_string());
                    }
                }
                "security_opt" => {
                    for o in strings(v, &at(k))? {
                        let o = o.trim().to_string();
                        let (key, val) = o
                            .split_once(['=', ':'])
                            .map_or((o.as_str(), ""), |(a, b)| (a, b));
                        match (key, val) {
                            ("no-new-privileges", "" | "true") => s.no_new_privileges = true,
                            ("no-new-privileges", "false") => {}
                            ("seccomp", "unconfined") => {
                                self.need(
                                    Tier::Trusted,
                                    &format!("service {name}: security_opt {o}"),
                                )?;
                                s.security.seccomp = Seccomp::Unconfined;
                            }
                            ("seccomp", p) if !p.is_empty() => {
                                self.need(
                                    Tier::Extended,
                                    &format!("service {name}: security_opt {o}"),
                                )?;
                                if p != "metrial-extended" {
                                    self.warn(format!(
                                        "service {name}: seccomp profile {p} is replaced by metrial's extended profile (Podman's default plus nested user namespaces, mounts in them, pivot_root and keyrings)"
                                    ));
                                }
                                s.security.seccomp = Seccomp::Extended;
                            }
                            ("apparmor", p) if !p.is_empty() => {
                                if self.rootful {
                                    s.security.apparmor = Some(p.to_string());
                                } else {
                                    self.need(
                                        Tier::Extended,
                                        &format!("service {name}: security_opt {o}"),
                                    )?;
                                    self.warn(format!(
                                        "service {name}: apparmor={p} is ignored: rootless containers get no AppArmor profile of their own (the host's confinement of the user applies)"
                                    ));
                                }
                            }
                            ("systempaths", "unconfined") => {
                                self.need(
                                    Tier::Extended,
                                    &format!("service {name}: security_opt {o}"),
                                )?;
                                s.security.unmask = true;
                            }
                            ("label", "disable") => {
                                self.need(
                                    Tier::Extended,
                                    &format!("service {name}: security_opt {o}"),
                                )?;
                                s.security.label_disable = true;
                            }
                            _ => {
                                return Err(format!(
                                    "service {name}: security_opt {o} is not supported (no-new-privileges; extended tier: seccomp=<profile>, systempaths=unconfined, label=disable, apparmor=<profile>; trusted: seccomp=unconfined)"
                                ));
                            }
                        }
                    }
                }
                "init" => s.init = boolean(v, &at(k))?,
                "read_only" => s.read_only = boolean(v, &at(k))?,
                "stop_signal" => s.stop_signal = Some(scalar(v, &at(k))?),
                "stop_grace_period" => {
                    let raw = scalar(v, &at(k))?;
                    s.stop_grace_secs = Some(duration_secs(&raw).ok_or_else(|| {
                        format!("service {name}: stop_grace_period {raw} is not a duration")
                    })?);
                }
                "privileged" if !boolean(v, &at(k)).unwrap_or(true) => {}
                "privileged" => {
                    if self.input.ceiling < Tier::Trusted {
                        return Err(format!(
                            "service {name}: privileged is not supported (containers run as the subscription's user; it needs the trusted container tier, this subscription: {})",
                            self.input.ceiling
                        ));
                    }
                    s.security.privileged = true;
                }
                "devices" => {
                    for raw in strings(v, &at(k))? {
                        let d = Device::parse(&raw).map_err(|e| format!("service {name}: {e}"))?;
                        let what = if d.tier() == Tier::Trusted {
                            format!(
                                "service {name}: devices {raw} (extended allows {} at the same path)",
                                tier::EXTENDED_DEVICES.join(" and ")
                            )
                        } else {
                            format!("service {name}: devices {raw}")
                        };
                        self.need(d.tier(), &what)?;
                        if !s.security.devices.contains(&d) {
                            s.security.devices.push(d);
                        }
                    }
                }
                "ulimits" => s.security.ulimits = self.ulimits(name, v)?,
                "device_cgroup_rules" | "gpus" => {
                    return Err(format!("service {name}: {k} is not supported"));
                }
                "pid" | "ipc" | "uts" | "userns_mode" | "cgroup" | "cgroup_parent" | "sysctls"
                | "volumes_from" | "external_links" | "extends" | "secrets" | "configs" | "dns"
                | "dns_search" | "dns_opt" | "platform" | "runtime" | "isolation" | "shm_size"
                | "oom_kill_disable" | "oom_score_adj" | "mem_reservation" | "storage_opt"
                | "mac_address" | "domainname" | "group_add" | "scale" | "annotations"
                | "attach" | "develop" => {
                    return Err(format!("service {name}: {k} is not supported"));
                }
                _ => return Err(format!("service {name}: key {k} is not supported")),
            }
        }
        if uses_ports {
            self.warn(
                "ports are not published on the server: expose a service port on a domain (stack expose)"
                    .into(),
            );
        }
        for c in s.cap_drop.iter() {
            if c != "ALL"
                && (c.is_empty() || !c.chars().all(|x| x.is_ascii_uppercase() || x == '_'))
            {
                return Err(format!("service {name}: cap_drop {c} is not a capability"));
            }
        }
        if let Some(u) = &s.user
            && !valid_user_spec(u)
        {
            return Err(format!(
                "service {name}: user {u} must be a name or uid (optionally :group)"
            ));
        }
        if let Some(h) = &s.hostname
            && !valid_hostname(h)
        {
            return Err(format!("service {name}: hostname {h} is not a host name"));
        }
        if let Some(sig) = &s.stop_signal
            && !valid_signal(sig)
        {
            return Err(format!(
                "service {name}: stop_signal {sig} is not a signal (SIGTERM, SIGINT, ...)"
            ));
        }
        // Mounting FUSE or anything else inside the container: metrial's profile, so nested
        // sandboxes work whatever the distribution's default profile allows.
        let mounts_inside = s.cap_add.iter().any(|c| c == "SYS_ADMIN")
            || s.security.devices.iter().any(|d| d.host == "/dev/fuse");
        if mounts_inside && s.security.seccomp == Seccomp::Default {
            s.security.seccomp = Seccomp::Extended;
        }
        info.tier = s.tier();
        self.need(info.tier, &format!("service {name}"))?;
        let depends: Vec<String> = s.depends_on.iter().map(|d| d.service.clone()).collect();
        info.depends_on = depends;
        info.healthcheck = s.health.is_some();
        info.restart = s.restart.label();
        info.restart_default = s.restart.is_default();
        info.memory_mb = s.limits.memory_mb;
        info.ports.sort_unstable();
        info.ports.dedup();
        info.volumes.sort();
        info.volumes.dedup();
        let pull = match (build, &image_name) {
            (Some((context, dockerfile, args, target)), _) => {
                info.image = format!("build {}", context.display());
                s.image = ImageRef::Build {
                    context,
                    dockerfile,
                    args,
                    target,
                };
                None
            }
            (None, Some(i)) => Some(i.clone()),
            (None, None) => {
                return Err(format!("service {name}: needs an image or a build"));
            }
        };
        Ok(Draft {
            image_name: if pull.is_none() { image_name } else { None },
            pull,
            pull_never,
            service: s,
            info,
            aliases,
            extra_hosts,
        })
    }

    #[allow(clippy::type_complexity)]
    fn build(
        &mut self,
        name: &str,
        v: &Value,
    ) -> R<(PathBuf, PathBuf, BTreeMap<String, String>, Option<String>)> {
        let input = self.input;
        let (ctx, mut dockerfile, mut args, mut tgt) = (
            match v {
                Value::String(s) => s.clone(),
                Value::Object(m) => match m.get("context") {
                    Some(c) => scalar(c, &format!("service {name}: build.context"))?,
                    None => ".".into(),
                },
                other => {
                    return Err(format!(
                        "service {name}: build must be a path or a mapping, not {}",
                        kind(other)
                    ));
                }
            },
            "Dockerfile".to_string(),
            BTreeMap::new(),
            None,
        );
        if let Value::Object(m) = v {
            for (k, x) in m {
                match k.as_str() {
                    "context" => {}
                    "dockerfile" => {
                        dockerfile = scalar(x, &format!("service {name}: build.dockerfile"))?
                    }
                    "target" => tgt = Some(scalar(x, &format!("service {name}: build.target"))?),
                    "args" => {
                        let mut env = BTreeMap::new();
                        self.environment(name, x, &mut env)?;
                        args = env;
                    }
                    "labels" | "cache_from" | "cache_to" | "pull" | "no_cache" | "tags" => {
                        self.warn(format!("service {name}: build.{k} is ignored"));
                    }
                    _ => return Err(format!("service {name}: build.{k} is not supported")),
                }
            }
        }
        if ctx.contains("://") || ctx.starts_with("git@") {
            return Err(format!(
                "service {name}: build contexts from URLs are not supported (use the site's git deploy)"
            ));
        }
        let context = host_path(input, &ctx, &format!("service {name}: build context"))?;
        if Path::new(&dockerfile).is_absolute() {
            return Err(format!(
                "service {name}: build.dockerfile must be relative to the context"
            ));
        }
        let df = join_rel(&context, &dockerfile)
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                format!("service {name}: build.dockerfile {dockerfile} leaves the home")
            })?;
        if !df
            .to_string_lossy()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
        {
            return Err(format!(
                "service {name}: build.dockerfile {dockerfile}: plain path characters only"
            ));
        }
        if let Some(t) = &tgt
            && !valid_hostname(t)
        {
            return Err(format!(
                "service {name}: build.target {t} is not a stage name"
            ));
        }
        Ok((context, df, args, tgt))
    }

    /// `environment` (mapping or `KEY=VALUE` list). A name without a value takes the stack's
    /// variable of that name (like Compose takes the shell's), or stays unset.
    fn environment(&mut self, name: &str, v: &Value, env: &mut BTreeMap<String, String>) -> R<()> {
        let mut put = |k: &str, val: Option<String>| -> R<()> {
            let k = k.trim();
            if !valid_env_key(k) {
                return Err(format!(
                    "service {name}: environment name {k:?} is not valid"
                ));
            }
            if reserved_env(k) {
                return Err(format!(
                    "service {name}: environment name {k} is reserved for the container runtime"
                ));
            }
            let val = val.or_else(|| self.input.vars.get(k).cloned());
            if let Some(val) = val {
                if val.contains('\0') {
                    return Err(format!("service {name}: environment {k} contains NUL"));
                }
                env.insert(k.to_string(), val);
            }
            Ok(())
        };
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    let val = match x {
                        Value::Null => None,
                        x => Some(scalar(x, &format!("service {name}: environment {k}"))?),
                    };
                    put(k, val)?;
                }
            }
            Value::Array(a) => {
                for x in a {
                    let line = scalar(x, &format!("service {name}: environment"))?;
                    match line.split_once('=') {
                        Some((k, val)) => put(k, Some(val.to_string()))?,
                        None => put(&line, None)?,
                    }
                }
            }
            Value::Null => {}
            other => {
                return Err(format!(
                    "service {name}: environment must be a mapping or a list, not {}",
                    kind(other)
                ));
            }
        }
        Ok(())
    }

    fn volumes(
        &mut self,
        name: &str,
        v: &Value,
        named: &BTreeMap<String, PathBuf>,
        s: &mut Service,
        names: &mut Vec<String>,
    ) -> R<()> {
        let Value::Array(list) = v else {
            return Err(format!("service {name}: volumes must be a list"));
        };
        for item in list {
            let (source, tgt, ro, kind_) = match item {
                Value::String(short) => {
                    let parts: Vec<&str> = short.split(':').collect();
                    let (src, tgt, mode) = match parts.as_slice() {
                        [t] => {
                            return Err(format!(
                                "service {name}: anonymous volume {t} is not supported; name it (data:{t}) and declare it under volumes:"
                            ));
                        }
                        [src, tgt] => (*src, *tgt, ""),
                        [src, tgt, mode] => (*src, *tgt, *mode),
                        _ => {
                            return Err(format!("service {name}: volume {short} has too many ':'"));
                        }
                    };
                    let mut ro = false;
                    for m in mode.split(',').filter(|m| !m.is_empty()) {
                        match m {
                            "ro" => ro = true,
                            "rw" | "z" | "Z" | "cached" | "delegated" | "consistent" | "nocopy" => {
                            }
                            _ => {
                                return Err(format!(
                                    "service {name}: volume option {m} is not supported"
                                ));
                            }
                        }
                    }
                    let k = if src.starts_with(['.', '/', '~']) {
                        "bind"
                    } else {
                        "volume"
                    };
                    (src.to_string(), tgt.to_string(), ro, k.to_string())
                }
                Value::Object(m) => {
                    let get = |k: &str| {
                        m.get(k)
                            .map(|x| scalar(x, &format!("service {name}: volumes.{k}")))
                            .transpose()
                    };
                    let t = get("type")?.unwrap_or_else(|| "volume".into());
                    for k in m.keys() {
                        if ![
                            "type",
                            "source",
                            "target",
                            "read_only",
                            "volume",
                            "bind",
                            "consistency",
                        ]
                        .contains(&k.as_str())
                        {
                            return Err(format!("service {name}: volumes.{k} is not supported"));
                        }
                    }
                    let ro = match m.get("read_only") {
                        Some(x) => boolean(x, &format!("service {name}: volumes.read_only"))?,
                        None => false,
                    };
                    let tgt = get("target")?
                        .ok_or_else(|| format!("service {name}: a volume needs a target"))?;
                    if t == "tmpfs" {
                        s.tmpfs
                            .push(target(&tgt, &format!("service {name}: tmpfs"))?);
                        continue;
                    }
                    let src = get("source")?.ok_or_else(|| {
                        format!("service {name}: anonymous volume {tgt} is not supported; give it a source")
                    })?;
                    (src, tgt, ro, t)
                }
                other => {
                    return Err(format!(
                        "service {name}: a volume must be a string or a mapping, not {}",
                        kind(other)
                    ));
                }
            };
            let host = match kind_.as_str() {
                "volume" => named.get(&source).cloned().ok_or_else(|| {
                    format!("service {name}: volume {source} is not declared under the top-level volumes:")
                })?,
                "bind" => host_path(self.input, &source, &format!("service {name}: bind mount"))?,
                other => return Err(format!("service {name}: volume type {other} is not supported")),
            };
            if kind_ == "volume" {
                names.push(source.clone());
            }
            s.mounts.push(Mount {
                source: host,
                target: target(&tgt, &format!("service {name}: volume"))?,
                read_only: ro,
                named: kind_ == "volume",
            });
        }
        Ok(())
    }

    /// Service-level `networks`: only the stack's own networks; aliases become host names.
    fn service_networks(&mut self, name: &str, v: &Value) -> R<Vec<String>> {
        let mut aliases = Vec::new();
        match v {
            Value::Array(_) | Value::Null => {}
            Value::Object(m) => {
                for (net, opts) in m {
                    let Value::Object(o) = opts else { continue };
                    for (k, x) in o {
                        match k.as_str() {
                            "aliases" => aliases.extend(strings(
                                x,
                                &format!("service {name}: networks.{net}.aliases"),
                            )?),
                            "ipv4_address" | "ipv6_address" | "priority" | "mac_address"
                            | "link_local_ips" => {
                                self.warn(format!("service {name}: networks.{net}.{k} is ignored"));
                            }
                            _ => {
                                return Err(format!(
                                    "service {name}: networks.{net}.{k} is not supported"
                                ));
                            }
                        }
                    }
                }
            }
            other => {
                return Err(format!(
                    "service {name}: networks must be a list or a mapping, not {}",
                    kind(other)
                ));
            }
        }
        for a in &aliases {
            if !valid_hostname(a) {
                return Err(format!("service {name}: alias {a} is not a host name"));
            }
        }
        Ok(aliases)
    }

    fn deploy(&mut self, name: &str, v: &Value, limits: &mut Limits) -> R<()> {
        let Value::Object(m) = v else {
            return Err(format!("service {name}: deploy must be a mapping"));
        };
        for (k, x) in m {
            match k.as_str() {
                "replicas" if x.as_u64() == Some(1) => {}
                "replicas" => {
                    return Err(format!(
                        "service {name}: deploy.replicas other than 1 is not supported"
                    ));
                }
                "resources" => {
                    let Value::Object(r) = x else {
                        return Err(format!(
                            "service {name}: deploy.resources must be a mapping"
                        ));
                    };
                    for (rk, rv) in r {
                        match rk.as_str() {
                            "limits" => {
                                let Value::Object(l) = rv else {
                                    return Err(format!(
                                        "service {name}: deploy.resources.limits must be a mapping"
                                    ));
                                };
                                for (lk, lv) in l {
                                    match lk.as_str() {
                                        "memory" => limits.memory_mb = Some(memory(name, lv)?),
                                        "cpus" => limits.cpu_percent = Some(cpus(name, lv)?),
                                        "pids" => limits.tasks_max = Some(pids(name, lv)?),
                                        _ => {
                                            return Err(format!(
                                                "service {name}: deploy.resources.limits.{lk} is not supported"
                                            ));
                                        }
                                    }
                                }
                            }
                            "reservations" => self.warn(format!(
                                "service {name}: deploy.resources.reservations is ignored"
                            )),
                            _ => {
                                return Err(format!(
                                    "service {name}: deploy.resources.{rk} is not supported"
                                ));
                            }
                        }
                    }
                }
                "restart_policy" | "labels" | "update_config" | "rollback_config" | "placement"
                | "mode" => {
                    self.warn(format!(
                        "service {name}: deploy.{k} is ignored (use restart:)"
                    ));
                }
                _ => return Err(format!("service {name}: deploy.{k} is not supported")),
            }
        }
        Ok(())
    }

    /// `image:` names: a service without `build:` whose image another service builds uses that
    /// build; the rest are registry references.
    fn resolve_images(&mut self, drafts: &mut [Draft]) -> R<()> {
        let built: BTreeMap<String, String> = drafts
            .iter()
            .filter_map(|d| {
                d.image_name
                    .as_ref()
                    .map(|i| (i.clone(), d.service.name.clone()))
            })
            .collect();
        for d in drafts.iter_mut() {
            let Some(raw) = d.pull.clone() else {
                // A build: its tag is the panel's.
                continue;
            };
            if let Some(builder) = built.get(&raw) {
                d.info.image = format!("image of {builder}");
                d.service.image = ImageRef::Local {
                    service: builder.clone(),
                };
                continue;
            }
            if d.pull_never {
                return Err(format!(
                    "service {}: image {raw} has pull_policy never and no service of this stack builds it; add a build: section (for example to the service that uses it)",
                    d.service.name
                ));
            }
            let reference = image::normalize(&raw).map_err(|_| {
                format!(
                    "service {}: image {raw} must be a registry reference like postgres:17, ghcr.io/owner/app:1.0 or name@sha256:...",
                    d.service.name
                )
            })?;
            d.info.image = reference.clone();
            d.service.image = ImageRef::Pull { reference };
        }
        Ok(())
    }
}

fn env_files(v: &Value, what: &str) -> R<Vec<String>> {
    match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Object(m) => m
                    .get("path")
                    .map(|p| scalar(p, what))
                    .unwrap_or_else(|| Err(format!("{what}: an entry needs a path"))),
                other => scalar(other, what),
            })
            .collect(),
        other => Ok(vec![scalar(other, what)?]),
    }
}

fn depends_on(name: &str, v: &Value) -> R<Vec<Dependency>> {
    let mut out = Vec::new();
    match v {
        Value::Array(a) => {
            for x in a {
                out.push(Dependency {
                    service: scalar(x, &format!("service {name}: depends_on"))?,
                    healthy: false,
                });
            }
        }
        Value::Object(m) => {
            for (dep, opts) in m {
                let mut healthy = false;
                if let Value::Object(o) = opts {
                    for (k, x) in o {
                        match k.as_str() {
                            "condition" => match scalar(
                                x,
                                &format!("service {name}: depends_on.{dep}.condition"),
                            )?
                            .as_str()
                            {
                                "service_started" => {}
                                "service_healthy" => healthy = true,
                                c => {
                                    return Err(format!(
                                        "service {name}: depends_on {dep} condition {c} is not supported (service_started or service_healthy)"
                                    ));
                                }
                            },
                            "restart" | "required" => {}
                            _ => {
                                return Err(format!(
                                    "service {name}: depends_on.{dep}.{k} is not supported"
                                ));
                            }
                        }
                    }
                }
                out.push(Dependency {
                    service: dep.clone(),
                    healthy,
                });
            }
        }
        Value::Null => {}
        other => {
            return Err(format!(
                "service {name}: depends_on must be a list or a mapping, not {}",
                kind(other)
            ));
        }
    }
    Ok(out)
}

fn healthcheck(name: &str, v: &Value) -> R<Option<Health>> {
    let Value::Object(m) = v else {
        return Err(format!("service {name}: healthcheck must be a mapping"));
    };
    if m.get("disable")
        .is_some_and(|d| matches!(d, Value::Bool(true)))
    {
        return Ok(None);
    }
    let dur = |k: &str, default: u32| -> R<u32> {
        match m.get(k) {
            None => Ok(default),
            Some(x) => {
                let raw = scalar(x, &format!("service {name}: healthcheck.{k}"))?;
                duration_secs(&raw)
                    .map(|d| d.max(if k == "start_period" { 0 } else { 1 }))
                    .ok_or_else(|| {
                        format!("service {name}: healthcheck.{k} {raw} is not a duration")
                    })
            }
        }
    };
    for k in m.keys() {
        if ![
            "test",
            "interval",
            "timeout",
            "retries",
            "start_period",
            "start_interval",
            "disable",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("service {name}: healthcheck.{k} is not supported"));
        }
    }
    let test = match m.get("test") {
        None => return Err(format!("service {name}: healthcheck needs a test")),
        Some(Value::String(s)) => HealthTest::Shell(s.clone()),
        Some(Value::Array(a)) => {
            let parts: Vec<String> = a
                .iter()
                .map(|x| scalar(x, &format!("service {name}: healthcheck.test")))
                .collect::<R<_>>()?;
            match parts.split_first() {
                Some((first, rest)) if first == "CMD" && !rest.is_empty() => {
                    HealthTest::Exec(rest.to_vec())
                }
                Some((first, rest)) if first == "CMD-SHELL" && !rest.is_empty() => {
                    HealthTest::Shell(rest.join(" "))
                }
                Some((first, _)) if first == "NONE" => return Ok(None),
                _ => {
                    return Err(format!(
                        "service {name}: healthcheck.test must start with CMD, CMD-SHELL or NONE"
                    ));
                }
            }
        }
        Some(other) => {
            return Err(format!(
                "service {name}: healthcheck.test must be a string or a list, not {}",
                kind(other)
            ));
        }
    };
    let retries = match m.get("retries") {
        None => 3,
        Some(x) => x
            .as_u64()
            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
            .and_then(|r| u32::try_from(r).ok())
            .filter(|r| (1..=1000).contains(r))
            .ok_or_else(|| format!("service {name}: healthcheck.retries must be 1-1000"))?,
    };
    Ok(Some(Health {
        test,
        interval_secs: dur("interval", 30)?.min(3600),
        timeout_secs: dur("timeout", 30)?.min(3600),
        retries,
        start_period_secs: dur("start_period", 0)?.min(86_400),
    }))
}

fn restart(name: &str, r: &str) -> R<Restart> {
    Ok(match r {
        "no" | "\"no\"" => Restart::No,
        "always" => Restart::Always,
        "unless-stopped" => Restart::UnlessStopped,
        "on-failure" => Restart::OnFailure,
        r if r.starts_with("on-failure:") => match r["on-failure:".len()..].trim().parse::<u32>() {
            Ok(n) if (1..=1000).contains(&n) => Restart::OnFailureMax(n),
            _ => {
                return Err(format!(
                    "service {name}: restart {r}: the count must be a number from 1 to 1000"
                ));
            }
        },
        other => {
            return Err(format!(
                "service {name}: restart {other} is not supported (no, always, unless-stopped, on-failure)"
            ));
        }
    })
}

/// Container ports of `ports` (short `[ip:][host:]container[/proto]` or long syntax). Ranges are
/// refused; UDP ports are skipped (nginx only proxies HTTP).
fn ports(name: &str, v: &Value) -> R<Vec<u16>> {
    let Value::Array(list) = v else {
        return Err(format!("service {name}: ports must be a list"));
    };
    let mut out = Vec::new();
    for p in list {
        let (container, proto) = match p {
            Value::Object(m) => (
                m.get("target")
                    .map(|t| scalar(t, &format!("service {name}: ports.target")))
                    .transpose()?
                    .ok_or_else(|| format!("service {name}: a port needs a target"))?,
                m.get("protocol")
                    .and_then(Value::as_str)
                    .unwrap_or("tcp")
                    .to_string(),
            ),
            other => {
                let raw = scalar(other, &format!("service {name}: ports"))?;
                let (spec, proto) = raw.split_once('/').unwrap_or((&raw, "tcp"));
                let container = spec.rsplit(':').next().unwrap_or_default().to_string();
                (container, proto.to_string())
            }
        };
        if proto != "tcp" {
            continue;
        }
        let n: u16 = container.parse().ok().filter(|n| *n > 0).ok_or_else(|| {
            format!("service {name}: port {container} is not supported (one port, not a range)")
        })?;
        out.push(n);
    }
    Ok(out)
}

fn extra(name: &str, v: &Value) -> R<Vec<HostEntry>> {
    let pairs: Vec<(String, String)> = match v {
        Value::Array(a) => a
            .iter()
            .map(|x| {
                let s = scalar(x, &format!("service {name}: extra_hosts"))?;
                let (h, ip) = s
                    .split_once(['=', ':'])
                    .ok_or_else(|| format!("service {name}: extra_hosts {s} must be host:ip"))?;
                Ok((h.to_string(), ip.trim_matches(['[', ']']).to_string()))
            })
            .collect::<R<_>>()?,
        Value::Object(m) => m
            .iter()
            .map(|(h, ip)| {
                Ok((
                    h.clone(),
                    scalar(ip, &format!("service {name}: extra_hosts"))?,
                ))
            })
            .collect::<R<_>>()?,
        other => {
            return Err(format!(
                "service {name}: extra_hosts must be a list or a mapping, not {}",
                kind(other)
            ));
        }
    };
    pairs
        .into_iter()
        .map(|(h, ip)| {
            if !valid_hostname(&h) || ip.parse::<std::net::IpAddr>().is_err() {
                return Err(format!(
                    "service {name}: extra_hosts {h}:{ip} must be a host name and an IP address"
                ));
            }
            Ok(HostEntry { name: h, ip })
        })
        .collect()
}

fn memory(name: &str, v: &Value) -> R<u64> {
    size_mib(v)
        .filter(|m| (16..=1_048_576).contains(m))
        .ok_or_else(|| format!("service {name}: memory limit must be 16m to 1024g"))
}

fn cpus(name: &str, v: &Value) -> R<u32> {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    };
    n.map(|c| (c * 100.0).round() as u32)
        .filter(|c| (1..=6400).contains(c))
        .ok_or_else(|| format!("service {name}: cpus must be 0.01 to 64"))
}

fn pids(name: &str, v: &Value) -> R<u32> {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=1_000_000).contains(n))
        .ok_or_else(|| format!("service {name}: pids_limit must be 1 to 1000000"))
}

/// Services ordered so that every dependency comes first; a cycle is refused.
fn order(drafts: Vec<Draft>) -> R<Vec<Draft>> {
    let names: BTreeSet<String> = drafts.iter().map(|d| d.service.name.clone()).collect();
    for d in &drafts {
        for dep in &d.service.depends_on {
            if !names.contains(&dep.service) {
                return Err(format!(
                    "service {}: depends on {}, which is not a service of this stack",
                    d.service.name, dep.service
                ));
            }
            if dep.service == d.service.name {
                return Err(format!("service {} depends on itself", d.service.name));
            }
        }
        for dep in d.service.depends_on.iter().filter(|x| x.healthy) {
            let has = drafts
                .iter()
                .any(|o| o.service.name == dep.service && o.service.health.is_some());
            if !has {
                return Err(format!(
                    "service {}: depends on {} being healthy, but {} has no healthcheck",
                    d.service.name, dep.service, dep.service
                ));
            }
        }
    }
    let mut rest = drafts;
    let mut out: Vec<Draft> = Vec::new();
    while !rest.is_empty() {
        let done: BTreeSet<String> = out.iter().map(|d| d.service.name.clone()).collect();
        let Some(i) = rest.iter().position(|d| {
            d.service
                .depends_on
                .iter()
                .all(|x| done.contains(&x.service))
        }) else {
            let stuck: Vec<&str> = rest.iter().map(|d| d.service.name.as_str()).collect();
            return Err(format!(
                "depends_on has a cycle between {}",
                stuck.join(", ")
            ));
        };
        out.push(rest.remove(i));
    }
    Ok(out)
}

/// The image a service runs (for the units).
pub fn run_image(id: i64, s: &Service) -> String {
    match &s.image {
        ImageRef::Pull { reference } => reference.clone(),
        ImageRef::Build { .. } => built_image(id, &s.name),
        ImageRef::Local { service } => built_image(id, service),
    }
}
