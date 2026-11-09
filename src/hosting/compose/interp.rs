//! Compose variable interpolation: `$VAR`, `${VAR}`, `${VAR:-default}`, `${VAR-default}`,
//! `${VAR:?error}`, `${VAR?error}`, `${VAR:+replacement}`, `${VAR+replacement}` and `$$` for a
//! literal `$`. Defaults and replacements may nest (`${A:-${B}}`). An unset variable without a
//! default becomes empty and is reported, as Compose does.

use std::collections::{BTreeMap, BTreeSet};

/// Variables of a stack and the names that were used without being set.
pub struct Vars<'a> {
    pub values: &'a BTreeMap<String, String>,
    pub missing: BTreeSet<String>,
}

impl<'a> Vars<'a> {
    pub fn new(values: &'a BTreeMap<String, String>) -> Self {
        Self {
            values,
            missing: BTreeSet::new(),
        }
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(String::as_str)
    }
}

fn name_char(c: char, first: bool) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!first && c.is_ascii_digit())
}

/// Interpolates one string. `Err` carries the user-facing message (`${VAR:?message}`, syntax).
pub fn interpolate(s: &str, vars: &mut Vars) -> Result<String, String> {
    if !s.contains('$') {
        return Ok(s.to_string());
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '$' {
            out.push(c);
            i += 1;
            continue;
        }
        match chars.get(i + 1) {
            Some('$') => {
                out.push('$');
                i += 2;
            }
            Some('{') => {
                let start = i + 2;
                let end = closing(&chars, start).ok_or_else(|| format!("unclosed ${{ in {s:?}"))?;
                let inner: String = chars[start..end].iter().collect();
                out.push_str(&braced(&inner, vars)?);
                i = end + 1;
            }
            Some(&n) if name_char(n, true) => {
                let mut j = i + 1;
                while j < chars.len() && name_char(chars[j], false) {
                    j += 1;
                }
                let name: String = chars[i + 1..j].iter().collect();
                match vars.get(&name) {
                    Some(v) => out.push_str(v),
                    None => {
                        vars.missing.insert(name);
                    }
                }
                i = j;
            }
            // A lone `$` stays (Compose would refuse it; a shell would keep it).
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }
    Ok(out)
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

fn braced(inner: &str, vars: &mut Vars) -> Result<String, String> {
    let name_len = inner
        .char_indices()
        .take_while(|&(n, c)| name_char(c, n == 0))
        .count();
    let (name, rest) = inner.split_at(name_len);
    if name.is_empty() {
        return Err(format!("invalid variable ${{{inner}}}"));
    }
    let value = vars.get(name).map(str::to_string);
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
    let non_empty = value.as_deref().is_some_and(|v| !v.is_empty());
    Ok(match op {
        "" => match value {
            Some(v) => v,
            None => {
                vars.missing.insert(name.to_string());
                String::new()
            }
        },
        ":-" if non_empty => value.unwrap_or_default(),
        "-" if set => value.unwrap_or_default(),
        ":-" | "-" => interpolate(arg, vars)?,
        ":?" if non_empty => value.unwrap_or_default(),
        "?" if set => value.unwrap_or_default(),
        ":?" | "?" => {
            let msg = interpolate(arg, vars)?;
            return Err(if msg.is_empty() {
                format!("variable {name} is required")
            } else {
                format!("variable {name} is required: {msg}")
            });
        }
        ":+" if non_empty => interpolate(arg, vars)?,
        "+" if set => interpolate(arg, vars)?,
        _ => String::new(),
    })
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
