use super::*;

pub(crate) mod matcher {
    //! A tiny backtracking matcher for exactly the regex subset [`super::valid_regex`] allows
    //! (plus `\S` from [`super::no_line_breaks`]), PCRE semantics (greedy, leftmost
    //! alternative, `.` = anything but LF). Tests use it to run the rendered patterns.

    #[derive(Debug, Clone)]
    enum Node {
        Lit(u8),
        Any,
        NotSpace,
        Digit,
        Word,
        Class(Vec<(u8, u8)>),
        Group(Option<usize>, Vec<Vec<Node>>),
        Repeat(Box<Node>, usize, bool),
        End,
    }

    fn parse_seq(b: &[u8], i: &mut usize, groups: &mut usize) -> Vec<Vec<Node>> {
        let mut alts = vec![Vec::new()];
        while *i < b.len() {
            let c = b[*i];
            *i += 1;
            let node = match c {
                b')' => return alts,
                b'|' => {
                    alts.push(Vec::new());
                    continue;
                }
                b'.' => Node::Any,
                b'$' => Node::End,
                b'\\' => {
                    let e = b[*i];
                    *i += 1;
                    match e {
                        b'd' => Node::Digit,
                        b'w' => Node::Word,
                        b'S' => Node::NotSpace,
                        e => Node::Lit(e),
                    }
                }
                b'[' => {
                    let mut ranges = Vec::new();
                    while b[*i] != b']' {
                        let mut lo = b[*i];
                        if lo == b'\\' {
                            *i += 1;
                            lo = b[*i];
                            if lo == b'd' {
                                ranges.push((b'0', b'9'));
                                *i += 1;
                                continue;
                            }
                            if lo == b'w' {
                                ranges.extend([
                                    (b'a', b'z'),
                                    (b'A', b'Z'),
                                    (b'0', b'9'),
                                    (b'_', b'_'),
                                ]);
                                *i += 1;
                                continue;
                            }
                        }
                        *i += 1;
                        if b[*i] == b'-' && b[*i + 1] != b']' {
                            ranges.push((lo, b[*i + 1]));
                            *i += 2;
                        } else {
                            ranges.push((lo, lo));
                        }
                    }
                    *i += 1;
                    Node::Class(ranges)
                }
                b'(' => {
                    let cap = if b[*i] == b'?' {
                        *i += 2;
                        None
                    } else {
                        *groups += 1;
                        Some(*groups)
                    };
                    let inner = parse_seq(b, i, groups);
                    Node::Group(cap, inner)
                }
                b'*' | b'+' | b'?' => {
                    let last = alts.last_mut().unwrap().pop().unwrap();
                    let (min, many) = match c {
                        b'*' => (0, true),
                        b'+' => (1, true),
                        _ => (0, false),
                    };
                    Node::Repeat(Box::new(last), min, many)
                }
                c => Node::Lit(c),
            };
            alts.last_mut().unwrap().push(node);
        }
        alts
    }

    type Caps = Vec<Option<(usize, usize)>>;

    fn one(
        n: &Node,
        s: &[u8],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        let byte = |f: &dyn Fn(u8) -> bool,
                    caps: &mut Caps,
                    k: &mut dyn FnMut(usize, &mut Caps) -> bool| {
            pos < s.len() && f(s[pos]) && k(pos + 1, caps)
        };
        match n {
            Node::Lit(c) => byte(&|x| x == *c, caps, k),
            Node::Any => byte(&|x| x != b'\n', caps, k),
            Node::NotSpace => byte(&|x| !x.is_ascii_whitespace() && x != 0x0b, caps, k),
            Node::Digit => byte(&|x| x.is_ascii_digit(), caps, k),
            Node::Word => byte(&|x| x.is_ascii_alphanumeric() || x == b'_', caps, k),
            Node::Class(r) => byte(&|x| r.iter().any(|(a, b)| (*a..=*b).contains(&x)), caps, k),
            Node::End => pos == s.len() && k(pos, caps),
            Node::Group(cap, alts) => alts.iter().any(|alt| {
                let start = pos;
                let cap = *cap;
                seq(alt, s, pos, caps, &mut |end, caps: &mut Caps| {
                    let saved = cap.map(|g| caps[g]);
                    if let Some(g) = cap {
                        caps[g] = Some((start, end));
                    }
                    if k(end, caps) {
                        return true;
                    }
                    if let (Some(g), Some(v)) = (cap, saved) {
                        caps[g] = v;
                    }
                    false
                })
            }),
            Node::Repeat(inner, min, many) => repeat(inner, *min, *many, 0, s, pos, caps, k),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn repeat(
        n: &Node,
        min: usize,
        many: bool,
        done: usize,
        s: &[u8],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        let max = if many { usize::MAX } else { 1 };
        if done < max
            && one(n, s, pos, caps, &mut |p, caps: &mut Caps| {
                p > pos && repeat(n, min, many, done + 1, s, p, caps, k)
            })
        {
            return true;
        }
        done >= min && k(pos, caps)
    }

    fn seq(
        nodes: &[Node],
        s: &[u8],
        pos: usize,
        caps: &mut Caps,
        k: &mut dyn FnMut(usize, &mut Caps) -> bool,
    ) -> bool {
        match nodes.split_first() {
            None => k(pos, caps),
            Some((n, rest)) => one(n, s, pos, caps, &mut |p, caps: &mut Caps| {
                seq(rest, s, p, caps, k)
            }),
        }
    }

    /// The captures (`[0]` = whole match) when `re` (anchored with `^`) matches `s`.
    pub fn captures(re: &str, s: &str) -> Option<Vec<String>> {
        let b = re.strip_prefix('^').expect("anchored").as_bytes();
        let (mut i, mut groups) = (0, 0);
        let alts = parse_seq(b, &mut i, &mut groups);
        let root = Node::Group(Some(0), alts);
        let mut caps: Caps = vec![None; groups + 1];
        let mut found = None;
        one(
            &root,
            s.as_bytes(),
            0,
            &mut caps,
            &mut |_, caps: &mut Caps| {
                found = Some(caps.clone());
                true
            },
        );
        found.map(|caps| {
            caps.iter()
                .map(|c| c.map(|(a, b)| s[a..b].to_string()).unwrap_or_default())
                .collect()
        })
    }

    /// What nginx would do with `uri` (and `args`) under `rules`: the first rule that matches
    /// wins; returns its index and the target with captures (and query handling) applied.
    pub fn apply(rules: &[super::RewriteRule], uri: &str, args: &str) -> Option<(usize, String)> {
        rules.iter().enumerate().find_map(|(i, r)| {
            let re = if matches!(r.status, Some(307 | 308)) {
                super::no_line_breaks(&r.regex())
            } else {
                r.regex()
            };
            let caps = captures(&re, uri)?;
            let mut out = String::new();
            let mut chars = r.target.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' {
                    let n = chars.next().unwrap().to_digit(10).unwrap() as usize;
                    out.push_str(&caps[n]);
                } else {
                    out.push(c);
                }
            }
            if r.keep_query && !args.is_empty() {
                out.push(if out.contains('?') { '&' } else { '?' });
                out.push_str(args);
            }
            Some((i, out))
        })
    }
}

pub(crate) fn rule(
    kind: RewriteMatch,
    pattern: &str,
    target: &str,
    status: Option<u16>,
) -> RewriteRule {
    RewriteRule {
        kind,
        pattern: pattern.into(),
        action: if status.is_some() {
            RewriteAction::Redirect
        } else {
            RewriteAction::Rewrite
        },
        target: target.into(),
        status,
        keep_query: true,
    }
}

fn rx(p: &str, t: &str) -> RewriteRule {
    rule(RewriteMatch::Regex, p, t, None)
}

#[test]
fn regex_subset_accepts_wp_hide_patterns() {
    for (p, groups) in [
        ("^/acmetheme/(.+)", 1),
        ("^/acmetheme/hidden-style-file.css", 0),
        ("^/([_0-9a-zA-Z-]+/)?secret-login.php(.*)", 2),
        ("^/([_0-9a-zA-Z-]+/)?bi-admin/(.*)", 2),
        ("^.*/bi-admin$", 0),
        ("^/api-json/(.*)?", 1),
        ("^/api-json/?$", 0),
        ("^/wp-content/(.+)", 1),
        ("^/media/(.+)", 1),
        ("^/(?:a|b)\\.php$", 0),
        ("^/x(?:/|$)", 0),
        ("^/\\d+/[a-z\\d_.-]+\\.html$", 0),
        ("^/(a|(b|(c|(d))))$", 4),
    ] {
        assert_eq!(valid_regex(p).unwrap(), groups, "{p}");
    }
}

#[test]
fn regex_subset_refuses_syntax_and_injection() {
    for p in [
        "",
        "^",
        "/a", // not anchored
        "a^b",
        "^/a b",          // space
        "^/a;return 200", // ;
        "^/a{1,3}",       // braces
        "^/a}",
        "^/a\"",
        "^/a'",
        "^/a\n",
        "^/a\r",
        "^/a\t",
        "^/a#",
        "^/$uri", // variable
        "^/a$b",  // $ in the middle
        "^/a\\$", // \$
        "^/a\\1", // back reference
        "^/a\\s", // \s
        "^/a\\n",
        "^/(?=a)", // lookahead
        "^/(?!a)",
        "^/(?<n>a)", // named group
        "^/(?i)a",   // inline flags
        "^/a|^/b",   // top-level alternation
        "^/a+?",     // lazy
        "^/a*+",     // possessive
        "^/a??",
        "^/*",     // quantifier after /? no: "/" is a literal, so this is valid... see below
        "^/(a+)+", // nested unbounded
        "^/(a*)*",
        "^/((a)+b)+",
        "^/()",
        "^/(a",
        "^/a)",
        "^/[^a]", // negated class
        "^/[a",
        "^/[]",
        "^/[a b]",
        "^/[a;]",
        "^/[\\s]",
        "^/\\",
        "^/ä",
        "^/((((((a))))))",                  // too deep
        "^/(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)", // 10 groups
    ] {
        if p == "^/*" {
            // `/` is an atom: `^/*` is "any number of slashes" and allowed.
            assert!(valid_regex(p).is_ok());
            continue;
        }
        assert!(valid_regex(p).is_err(), "{p:?}");
    }
    assert!(valid_regex(&format!("^/{}", "a".repeat(256))).is_err());
    // `?` on a group with an unbounded quantifier is fine (`(.*)?`).
    assert!(valid_regex("^/(a+)?b").is_ok());
}

#[test]
fn targets_are_paths_of_the_site_or_urls_for_redirects() {
    for (t, groups, redirect) in [
        ("/wp-content/themes/mytheme/$1", 1, false),
        ("/wp-login.php$2", 2, false),
        ("/index.php?wph-throw-404", 0, false),
        ("/index.php?rest_route=/$1", 1, false),
        ("/index.php?a=1&b=$1", 1, false),
        ("/", 0, false),
        ("/bi-admin/", 0, true),
        ("https://example.com/new/$1", 1, true),
        ("http://example.com", 0, true),
        ("https://example.com:8443/x?y=1", 0, true),
    ] {
        assert!(valid_target(t, groups, redirect).is_ok(), "{t}");
    }
    for (t, groups, redirect) in [
        ("", 0, false),
        ("wp-login.php", 0, false),
        ("https://example.com/x", 0, false), // rewrites stay inside the site
        ("//evil.test/x", 0, true),
        ("/a/../b", 0, false),
        ("/a//b", 0, false),
        ("/a/./b", 0, false),
        ("/$1", 0, false), // no such capture
        ("/$3", 2, false),
        ("/$0", 1, false),
        ("/$12", 2, false), // ambiguous
        ("/$uri", 0, false),
        ("/$", 0, false),
        ("/a;return 200", 0, false),
        ("/a b", 0, false),
        ("/a\"", 0, false),
        ("/a{", 0, false),
        ("/a\n", 0, false),
        ("/a#b", 0, false),
        ("/a?b?c", 0, false),
        ("/a?", 0, false),
        ("https://exa mple.com/", 0, true),
        ("https://a.test;x/", 0, true),
        ("https://a.test:0/", 0, true),
        ("ftp://a.test/", 0, true),
    ] {
        assert!(valid_target(t, groups, redirect).is_err(), "{t:?}");
    }
    assert!(valid_target(&format!("/{}", "a".repeat(512)), 0, false).is_err());
}

#[test]
fn rules_validate_kind_action_and_status() {
    assert!(
        rule(RewriteMatch::Exact, "/secret-login", "/wp-login.php", None)
            .validate()
            .is_ok()
    );
    assert!(
        rule(
            RewriteMatch::Exact,
            "/secret-login",
            "/wp-login.php$1",
            None
        )
        .validate()
        .is_err()
    );
    assert!(
        rule(
            RewriteMatch::Prefix,
            "/media/",
            "/wp-content/uploads/$1",
            None
        )
        .validate()
        .is_ok()
    );
    assert!(
        rule(RewriteMatch::Prefix, "/media/", "/x/$2", None)
            .validate()
            .is_err()
    );
    assert!(
        rule(RewriteMatch::Exact, "/a b", "/x", None)
            .validate()
            .is_err()
    );
    assert!(
        rule(RewriteMatch::Prefix, "/a/../b", "/x", None)
            .validate()
            .is_err()
    );
    for code in [301, 302, 307, 308] {
        assert!(
            rule(RewriteMatch::Exact, "/a", "/b", Some(code))
                .validate()
                .is_ok()
        );
    }
    for code in [200, 303, 404] {
        assert!(
            rule(RewriteMatch::Exact, "/a", "/b", Some(code))
                .validate()
                .is_err()
        );
    }
    let mut r = rule(RewriteMatch::Exact, "/a", "/b", None);
    r.action = RewriteAction::Redirect;
    assert!(r.validate().is_err(), "a redirect needs a status");
    let mut r = rule(RewriteMatch::Exact, "/a", "/b", Some(301));
    r.action = RewriteAction::Rewrite;
    assert!(r.validate().is_err(), "a rewrite has no status");
    // Duplicate patterns and the limit.
    let dup = vec![
        rule(RewriteMatch::Exact, "/a", "/b", None),
        rule(RewriteMatch::Exact, "/a", "/c", Some(301)),
    ];
    assert!(validate_all(&dup).is_err());
    let many: Vec<_> = (0..=MAX_RULES)
        .map(|i| rule(RewriteMatch::Exact, &format!("/p{i}"), "/x", None))
        .collect();
    assert!(validate_all(&many).is_err());
    // Wire form: keep_query defaults to true, unknown fields are refused.
    let r: RewriteRule = serde_json::from_str(
        r#"{"match":"regex","pattern":"^/media/(.+)","action":"rewrite","target":"/wp-content/uploads/$1"}"#,
    )
    .unwrap();
    assert!(r.keep_query && r.status.is_none());
    assert!(
        serde_json::from_str::<RewriteRule>(
            r#"{"match":"regex","pattern":"^/a","action":"rewrite","target":"/b","flags":"L"}"#
        )
        .is_err()
    );
}

#[test]
fn exact_and_prefix_patterns_match_what_they_say() {
    use matcher::captures;
    let exact = rule(
        RewriteMatch::Exact,
        "/secret-login.php",
        "/wp-login.php",
        None,
    );
    assert_eq!(exact.regex(), "^/secret-login\\.php$");
    assert!(captures(&exact.regex(), "/secret-login.php").is_some());
    assert!(captures(&exact.regex(), "/secret-loginXphp").is_none());
    assert!(captures(&exact.regex(), "/secret-login.php/x").is_none());
    let prefix = rule(
        RewriteMatch::Prefix,
        "/media/",
        "/wp-content/uploads/$1",
        None,
    );
    assert_eq!(
        captures(&prefix.regex(), "/media/2024/05/a.jpg").unwrap()[1],
        "2024/05/a.jpg"
    );
    assert!(captures(&prefix.regex(), "/mediax/a").is_none());
    // `.` as \S for 307/308 never captures CR/LF or spaces.
    assert_eq!(no_line_breaks("^/a/(.+)[a.]\\."), "^/a/(\\S+)[a.]\\.");
    // The capture stops before CR/LF (no `$`: the rest is simply not part of the match).
    let caps = captures(&no_line_breaks("^/r/(.+)"), "/r/a\r\nSet-Cookie:x").unwrap();
    assert_eq!(caps[1], "a");
    assert!(captures(&no_line_breaks("^/r/(.+)$"), "/r/a\r\nSet-Cookie:x").is_none());
}

#[test]
fn renders_once_per_request_after_other_server_level_rules() {
    let rules = vec![
        rx("^/media/(.+)", "/wp-content/uploads/$1"),
        RewriteRule {
            keep_query: false,
            ..rx(
                "^/([_0-9a-zA-Z-]+/)?wp-login.php",
                "/index.php?wph-throw-404",
            )
        },
        rule(
            RewriteMatch::Regex,
            "^/wp-content/uploads/(.+)",
            "/media/$1",
            Some(301),
        ),
        rule(RewriteMatch::Exact, "/old", "/new", Some(302)),
        rule(
            RewriteMatch::Prefix,
            "/r/",
            "https://example.com/$1",
            Some(308),
        ),
        rule(RewriteMatch::Regex, "^/q/(.+)", "/x?a=$1", Some(307)),
    ];
    let base = "map $uri $mt_block_x {\n    default 0;\n}\nserver {\n    listen 80;\n    server_name a.test;\n    if ($mt_block_x = 404) { return 404; }\n    root \"/r\";\n\n    location / {\n        return 308 https://a.test$request_uri;\n    }\n}\n\nserver {\n    listen 443 ssl;\n    server_name a.test;\n    if ($mt_block_x = 404) { return 404; }\n    root \"/r\";\n    location / {\n        try_files $uri $uri/ /index.php?$query_string;\n    }\n    location ~ \\.php$ {\n        try_files $uri =404;\n    }\n}\n";
    let s = render(&rules, base).unwrap();
    // Only the HTTPS block (the HTTP one just redirects).
    assert_eq!(s.matches("set $mt_rw_pass 1;").count(), 1);
    let https = s.find("listen 443").unwrap();
    let start = s.find("uninitialized_variable_warn off;").unwrap();
    assert!(start > https);
    // After the block-rule check; the gate before the rules; ACME challenges skipped.
    assert!(
        s.find("if ($mt_block_x = 404) { return 404; }\n    root")
            .unwrap()
            < start
    );
    let gate = s.find("    if ($mt_rw_pass) { break; }\n    set $mt_rw_pass 1;\n    if ($uri ~ ^/\\.well-known/acme-challenge/) { break; }\n").unwrap();
    let first = s
        .find("    rewrite ^/media/(.+) /wp-content/uploads/$1 last;\n")
        .unwrap();
    assert!(gate < first);
    let order = [
        "    rewrite ^/([_0-9a-zA-Z-]+/)?wp-login.php /index.php?wph-throw-404? last;\n",
        "    rewrite ^/wp-content/uploads/(.+) /media/$1 permanent;\n",
        "    rewrite ^/old$ /new redirect;\n",
        "    if ($uri ~ ^/r/(\\S*)) { return 308 https://example.com/$1$is_args$args; }\n",
        "    if ($uri ~ ^/q/(\\S+)) { return 307 /x?a=$1&$args; }\n",
    ];
    let mut at = first;
    for line in order {
        let next = s.find(line).unwrap_or_else(|| panic!("{line}\n{s}"));
        assert!(next > at, "{line}");
        at = next;
    }
    // The traversal guard comes before every location of the serving block, once.
    let guard = "    location ~ /\\.\\.(?:/|$) { return 400; }\n";
    assert_eq!(s.matches(guard).count(), 1, "{s}");
    assert!(s.find(guard).unwrap() < s[https..].find("    location /").unwrap() + https);
    assert!(s.trim_end().ends_with("}"));
    assert_eq!(
        s.matches('{').count(),
        s.matches('}').count(),
        "balanced braces"
    );
    // No rules: unchanged; invalid rules: refused.
    assert_eq!(render(&[], base).unwrap(), base);
    assert!(render(&[rx("^/a;", "/b")], base).is_err());
    assert!(render(&[rx("^/a", "/b;return 200")], base).is_err());
}

/// The rules of the two real WP Hide `.htaccess` files, in order (what the importer gives).
pub(crate) fn wp_hide_sample() -> Vec<RewriteRule> {
    let no_q = |r: RewriteRule| RewriteRule {
        keep_query: false,
        ..r
    };
    vec![
        rx(
            "^/acmetheme/hidden-style-file.css",
            "/wp-content/plugins/wp-hide-security-enhancer-pro/router/file-process.php?action=style-clean&file_path=/wp-content/themes/mytheme/style.css&blog_id=1",
        ),
        rx("^/acmetheme/(.+)", "/wp-content/themes/mytheme/$1"),
        rx(
            "^/([_0-9a-zA-Z-]+/)?secret-login.php(.*)",
            "/wp-login.php$2",
        ),
        no_q(rx(
            "^/([_0-9a-zA-Z-]+/)?wp-login.php",
            "/index.php?wph-throw-404",
        )),
        rule(
            RewriteMatch::Regex,
            "^.*/bi-admin$",
            "/bi-admin/",
            Some(301),
        ),
        rx("^/([_0-9a-zA-Z-]+/)?bi-admin/(.*)", "/wp-admin/$2"),
        no_q(rx("^/wp-admin(.+)", "/index.php?wph-throw-404")),
    ]
}

#[test]
fn wp_hide_rules_send_requests_where_apache_did() {
    use matcher::apply;
    let rules = wp_hide_sample();
    validate_all(&rules).unwrap();
    type Case<'a> = (&'a str, &'a str, Option<(usize, &'a str)>);
    let cases: &[Case] = &[
        (
            "/acmetheme/assets/app.js",
            "ver=6",
            Some((1, "/wp-content/themes/mytheme/assets/app.js?ver=6")),
        ),
        ("/secret-login.php", "", Some((2, "/wp-login.php"))),
        (
            "/secret-login.php",
            "action=lostpassword",
            Some((2, "/wp-login.php?action=lostpassword")),
        ),
        (
            "/wp-login.php",
            "x=1",
            Some((3, "/index.php?wph-throw-404")),
        ),
        ("/bi-admin", "", Some((4, "/bi-admin/"))),
        ("/bi-admin/", "", Some((5, "/wp-admin/"))),
        (
            "/bi-admin/edit.php",
            "post_type=page",
            Some((5, "/wp-admin/edit.php?post_type=page")),
        ),
        ("/wp-admin/", "", Some((6, "/index.php?wph-throw-404"))),
        ("/wp-admin", "", None),
        ("/", "", None),
        ("/about/", "", None),
    ];
    for (uri, args, want) in cases {
        let got = apply(&rules, uri, args);
        assert_eq!(
            got.as_ref().map(|(i, t)| (*i, t.as_str())),
            *want,
            "{uri}?{args}"
        );
    }
}
