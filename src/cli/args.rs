//! A tiny argument reader: positionals, `--flag value`, `--flag=value` and switches.

/// Flags that take no value.
const SWITCHES: &[&str] = &[
    "json",
    "yes",
    "no-php",
    "admin-only",
    "password-stdin",
    "unread",
    "invite",
    "secret-stdin",
    "bot-token-stdin",
    "clear-secret",
    "wildcard",
    "unset",
    "no-files",
    "no-databases",
    "no-mail",
    "wait",
    "no-wait",
    "cached",
    "token-stdin",
    "force",
    "dry-run",
    "no-tls",
    "stored",
    "no-headers",
    "relay-password-stdin",
    "master-password-stdin",
    "no-start",
    "clear",
    "issue",
    "apply",
    "drop-query",
    "build",
    "value-stdin",
    "rollback",
    "check",
    "latest",
    "no-db-backup",
    "attention",
    "all",
    "own",
];

#[derive(Debug, Default)]
pub struct Args {
    positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    pub fn parse(raw: &[String]) -> Result<Self, String> {
        // Whole-env app/process/stack commands still use `--secret KEY,KEY`.
        let app_env_set = raw
            .iter()
            .map(String::as_str)
            .filter(|arg| *arg != "--json")
            .take(3)
            .eq(["app", "env", "set"]);
        let mut args = Args::default();
        let mut it = raw.iter();
        while let Some(arg) = it.next() {
            let Some(name) = arg.strip_prefix("--") else {
                args.positional.push(arg.clone());
                continue;
            };
            let (name, value) = match name.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None if SWITCHES.contains(&name) || (app_env_set && name == "secret") => {
                    (name.to_string(), None)
                }
                None => {
                    let value = it.next().ok_or(format!("--{name} needs a value"))?;
                    (name.to_string(), Some(value.clone()))
                }
            };
            let name = crate::names::flag(&name).to_string();
            if name != "shared" && args.flags.iter().any(|(n, _)| *n == name) {
                return Err(format!("--{name} given twice"));
            }
            args.flags.push((name, value));
        }
        Ok(args)
    }

    /// The next positional argument, removed from the front.
    pub fn next(&mut self) -> Option<String> {
        (!self.positional.is_empty()).then(|| self.positional.remove(0))
    }

    /// A required positional argument named `what` in the error.
    pub fn required(&mut self, what: &str) -> Result<String, String> {
        self.next().ok_or(format!("missing <{what}>"))
    }

    /// The value of `--name`, if given.
    pub fn value(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.take(name) {
            Some(Some(v)) => Ok(Some(v)),
            Some(None) => Err(format!("--{name} needs a value")),
            None => Ok(None),
        }
    }

    /// All values of a repeatable flag, in argument order.
    pub fn values(&mut self, name: &str) -> Result<Vec<String>, String> {
        let mut values = Vec::new();
        while let Some(value) = self.value(name)? {
            values.push(value);
        }
        Ok(values)
    }

    pub fn required_value(&mut self, name: &str) -> Result<String, String> {
        self.value(name)?.ok_or(format!("missing --{name}"))
    }

    pub fn number<T: std::str::FromStr>(&mut self, name: &str) -> Result<Option<T>, String> {
        self.value(name)?
            .map(|v| v.parse().map_err(|_| format!("--{name} must be a number")))
            .transpose()
    }

    /// Whether the switch `--name` is present.
    pub fn switch(&mut self, name: &str) -> Result<bool, String> {
        match self.take(name) {
            Some(None) => Ok(true),
            Some(Some(_)) => Err(format!("--{name} takes no value")),
            None => Ok(false),
        }
    }

    fn take(&mut self, name: &str) -> Option<Option<String>> {
        let i = self.flags.iter().position(|(n, _)| n == name)?;
        Some(self.flags.remove(i).1)
    }

    /// Fails on anything that was not consumed.
    pub fn finish(self) -> Result<(), String> {
        if let Some(p) = self.positional.first() {
            return Err(format!("unexpected argument '{p}'"));
        }
        if let Some((n, _)) = self.flags.first() {
            return Err(format!("unknown flag --{n}"));
        }
        Ok(())
    }
}
