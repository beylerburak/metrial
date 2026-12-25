//! Compose variable interpolation: `$VAR`, `${VAR}`, `${VAR:-default}`, `${VAR-default}`,
//! `${VAR:?error}`, `${VAR?error}`, `${VAR:+replacement}`, `${VAR+replacement}` and `$$` for a
//! literal `$`. Defaults and replacements may nest (`${A:-${B}}`). An unset variable without a
//! default becomes empty and is reported, as Compose does. Nesting and the total output are
//! capped: the file and the variables are the customer's.

use std::collections::{BTreeMap, BTreeSet};

/// Deepest `${..}` inside defaults, replacements and messages (recursion depth).
pub const MAX_NESTING: usize = 32;
/// Most text all strings of one compose file may expand to together.
pub const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// Variables of a stack and the names that were used without being set.
pub struct Vars<'a> {
    pub values: &'a BTreeMap<String, String>,
    pub missing: BTreeSet<String>,
    /// Bytes returned so far, against [`MAX_OUTPUT`].
    produced: usize,
}

impl<'a> Vars<'a> {
    pub fn new(values: &'a BTreeMap<String, String>) -> Self {
        Self {
            values,
            missing: BTreeSet::new(),
            produced: 0,
        }
    }

    /// The value, borrowed from the map rather than from `self`.
    fn get(&self, k: &str) -> Option<&'a str> {
        let values: &'a BTreeMap<String, String> = self.values;
        values.get(k).map(String::as_str)
    }

    /// Appends `text` to `out` unless that passes the output limit.
    fn emit(&self, out: &mut String, text: &str) -> Result<(), String> {
        if self.produced + out.len() + text.len() > MAX_OUTPUT {
            return Err(format!(
                "the compose file expands to more than {} MiB once variables are filled in",
                MAX_OUTPUT / (1024 * 1024)
            ));
        }
        out.push_str(text);
        Ok(())
    }
}

fn name_char(c: char, first: bool) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!first && c.is_ascii_digit())
}

/// Interpolates one string. `Err` carries the user-facing message (`${VAR:?message}`, syntax,
/// a limit).
pub fn interpolate(s: &str, vars: &mut Vars) -> Result<String, String> {
    let mut out = String::new();
    expand(s, vars, 0, &mut out)?;
    vars.produced += out.len();
    Ok(out)
}

/// Appends the expansion of `s`, found `depth` braces deep, to `out`.
fn expand(s: &str, vars: &mut Vars, depth: usize, out: &mut String) -> Result<(), String> {
    if !s.contains('$') {
        return vars.emit(out, s);
    }
    let chars: Vec<char> = s.chars().collect();
    let mut utf8 = [0; 4];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '$' {
            vars.emit(out, c.encode_utf8(&mut utf8))?;
            i += 1;
            continue;
        }
        match chars.get(i + 1) {
            Some('$') => {
                vars.emit(out, "$")?;
                i += 2;
            }
            Some('{') => {
                if depth >= MAX_NESTING {
                    return Err(format!("variables are nested more than {MAX_NESTING} deep"));
                }
                let start = i + 2;
                let end = closing(&chars, start).ok_or_else(|| format!("unclosed ${{ in {s:?}"))?;
                let inner: String = chars[start..end].iter().collect();
                braced(&inner, vars, depth + 1, out)?;
                i = end + 1;
            }
            Some(&n) if name_char(n, true) => {
                let mut j = i + 1;
                while j < chars.len() && name_char(chars[j], false) {
                    j += 1;
                }
                let name: String = chars[i + 1..j].iter().collect();
                match vars.get(&name) {
                    Some(v) => vars.emit(out, v)?,
                    None => {
                        vars.missing.insert(name);
                    }
                }
                i = j;
            }
            // A lone `$` stays (Compose would refuse it; a shell would keep it).
            _ => {
                vars.emit(out, "$")?;
                i += 1;
            }
        }
    }
    Ok(())
}

/// Index of the `}` that closes a `${` whose content starts at `start`.
fn closing(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            '$' if chars.get(i + 1) == Some(&'$') => i += 1,
            '$' if chars.get(i + 1) == Some(&'{') => {
                depth += 1;
                i += 1;
            }
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

fn braced(inner: &str, vars: &mut Vars, depth: usize, out: &mut String) -> Result<(), String> {
    let name_len = inner
        .char_indices()
        .take_while(|&(n, c)| name_char(c, n == 0))
        .count();
    let (name, rest) = inner.split_at(name_len);
    if name.is_empty() {
        return Err(format!("invalid variable ${{{inner}}}"));
    }
    let value = vars.get(name);
    let (op, arg) = if let Some(a) = rest.strip_prefix(":-") {
        (":-", a)
    } else if let Some(a) = rest.strip_prefix(":?") {
        (":?", a)
    } else if let Some(a) = rest.strip_prefix(":+") {
        (":+", a)
    } else if let Some(a) = rest.strip_prefix('-') {
        ("-", a)
    } else if let Some(a) = rest.strip_prefix('?') {
        ("?", a)
    } else if let Some(a) = rest.strip_prefix('+') {
        ("+", a)
    } else if rest.is_empty() {
        ("", "")
    } else {
        return Err(format!("invalid variable ${{{inner}}}"));
    };
    let set = value.is_some();
    let non_empty = value.is_some_and(|v| !v.is_empty());
    let current = value.unwrap_or_default();
    match op {
        "" => match value {
            Some(v) => vars.emit(out, v),
            None => {
                vars.missing.insert(name.to_string());
                Ok(())
            }
        },
        ":-" if non_empty => vars.emit(out, current),
        "-" if set => vars.emit(out, current),
        ":-" | "-" => expand(arg, vars, depth, out),
        ":?" if non_empty => vars.emit(out, current),
        "?" if set => vars.emit(out, current),
        ":?" | "?" => {
            let mut msg = String::new();
            expand(arg, vars, depth, &mut msg)?;
            Err(if msg.is_empty() {
                format!("variable {name} is required")
            } else {
                format!("variable {name} is required: {msg}")
            })
        }
        ":+" if non_empty => expand(arg, vars, depth, out),
        "+" if set => expand(arg, vars, depth, out),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str, vars: &[(&str, &str)]) -> Result<(String, Vec<String>), String> {
        let values: BTreeMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut v = Vars::new(&values);
        let out = interpolate(s, &mut v)?;
        Ok((out, v.missing.into_iter().collect()))
    }

    #[test]
    fn forms() {
        let vars = [("A", "1"), ("EMPTY", ""), ("TAG", "v2")];
        let ok = |s: &str| run(s, &vars).unwrap().0;
        assert_eq!(ok("plain"), "plain");
        assert_eq!(ok("$A-${A}"), "1-1");
        assert_eq!(ok("img:${TAG:-latest}"), "img:v2");
        assert_eq!(ok("img:${NOPE:-latest}"), "img:latest");
        assert_eq!(ok("${EMPTY:-d}|${EMPTY-d}"), "d|");
        assert_eq!(ok("${NOPE-d}"), "d");
        assert_eq!(ok("${A:+set}|${EMPTY:+x}|${EMPTY+y}|${NOPE+z}"), "set||y|");
        assert_eq!(ok("${NOPE:-${A}}"), "1");
        assert_eq!(ok("${NOPE:-${NOPE2:-deep}}"), "deep");
        assert_eq!(ok("$$HOME and $${A}"), "$HOME and ${A}");
        assert_eq!(ok("cost $ 5"), "cost $ 5");
        assert_eq!(ok("${A:?must}"), "1");
        let (out, missing) = run("x${MISSING}y$OTHER", &vars).unwrap();
        assert_eq!(out, "xy");
        assert_eq!(missing, vec!["MISSING", "OTHER"]);
    }

    #[test]
    fn nesting_is_capped() {
        let nested = |n: usize| format!("{}x{}", "${A:-".repeat(n), "}".repeat(n));
        assert_eq!(run(&nested(MAX_NESTING), &[]).unwrap().0, "x");
        for n in [MAX_NESTING + 1, 50_000] {
            assert!(run(&nested(n), &[]).unwrap_err().contains("nested"), "{n}");
        }
        // Every operator that recurses, and a branch that is not taken.
        for op in [":?", "?", ":+", "+", "-"] {
            let s = format!(
                "{}x{}",
                format!("${{A{op}").repeat(50_000),
                "}".repeat(50_000)
            );
            let vars: &[(&str, &str)] = if op.ends_with('+') {
                &[("A", "1")]
            } else {
                &[]
            };
            assert!(run(&s, vars).unwrap_err().contains("nested"), "{op}");
        }
        assert_eq!(run(&nested(50_000), &[("A", "set")]).unwrap().0, "set");
    }

    #[test]
    fn output_is_capped_across_strings() {
        let big = "x".repeat(MAX_OUTPUT / 4);
        let values = BTreeMap::from([("A".to_string(), big)]);
        let mut v = Vars::new(&values);
        assert!(interpolate("$A$A${A}${N:-$A}", &mut v).is_ok());
        assert!(
            interpolate("y", &mut v)
                .unwrap_err()
                .contains("more than 4 MiB")
        );
        // Refused before it is built, not after.
        let mut v = Vars::new(&values);
        assert!(interpolate(&"$A".repeat(100_000), &mut v).is_err());
    }

    #[test]
    fn errors() {
        let e = run("${EXIT_NODE:?set EXIT_NODE in .env}", &[]).unwrap_err();
        assert_eq!(e, "variable EXIT_NODE is required: set EXIT_NODE in .env");
        assert!(
            run("${E:?}", &[("E", "")])
                .unwrap_err()
                .contains("E is required")
        );
        assert!(run("${E?}", &[("E", "")]).is_ok(), "set but empty passes ?");
        assert!(run("${A", &[]).is_err());
        assert!(run("${}", &[]).is_err());
        assert!(run("${A B}", &[]).is_err());
        assert!(run("${1A}", &[]).is_err());
    }
}
