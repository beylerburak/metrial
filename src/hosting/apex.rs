//! Is a name a registrable (apex) domain like `example.com` or `example.com.tr`, or a host
//! under one (`shop.example.com`)? Decides whether `www.<name>` is served by default: a
//! subdomain's `www.` almost never has a DNS record, and a certificate order naming it fails.
//!
//! Not the full Public Suffix List: the single-label TLDs plus the common second-level
//! registries below (Turkey's `com.tr` family first). A name under a suffix missing here is
//! taken as a subdomain (www off), which the domain's `www` toggle corrects.

/// Two-label public suffixes. Keep in sync with `migrations/0037_www_and_exact_routes.sql`
/// (a unit test checks).
pub const MULTI_LABEL_SUFFIXES: &[&str] = &[
    // Turkey
    "com.tr", "net.tr", "org.tr", "gen.tr", "biz.tr", "info.tr", "web.tr", "av.tr", "bel.tr",
    "dr.tr", "edu.tr", "gov.tr", "k12.tr", "name.tr", "pol.tr", "tel.tr", "tsk.tr", "tv.tr",
    "kep.tr", "bbs.tr", // United Kingdom
    "co.uk", "org.uk", "me.uk", "ltd.uk", "plc.uk", "net.uk", "ac.uk", "gov.uk", "sch.uk",
    // Elsewhere
    "com.au", "net.au", "org.au", "edu.au", "gov.au", "id.au", "co.nz", "net.nz", "org.nz", "co.jp",
    "ne.jp", "or.jp", "ac.jp", "go.jp", "co.kr", "or.kr", "com.cn", "net.cn", "org.cn", "com.hk",
    "com.tw", "com.sg", "com.my", "co.id", "com.ph", "com.vn", "co.th", "co.in", "net.in",
    "org.in", "com.pk", "co.il", "com.sa", "com.eg", "co.za", "org.za", "com.ng", "co.ke",
    "com.br", "net.br", "org.br", "com.ar", "com.mx", "com.co", "com.pe", "com.ua", "com.pl",
    "net.pl", "co.at", "or.at", "com.cy", "com.gr", "com.es", "com.pt", "co.ro", "com.ro",
];

/// `example.com`, `example.com.tr` (and `localhost`-style single labels): the name is what a
/// registrar sells, so `www.<name>` is a usual companion.
pub fn is_apex(name: &str) -> bool {
    let labels: Vec<&str> = name.trim_end_matches('.').split('.').collect();
    match labels.len() {
        0 | 1 => false,
        2 => !MULTI_LABEL_SUFFIXES.contains(&name),
        n => {
            let suffix = format!("{}.{}", labels[n - 2], labels[n - 1]);
            n == 3 && MULTI_LABEL_SUFFIXES.contains(&suffix.as_str())
        }
    }
}

/// Whether a new domain serves `www.<name>` unless told otherwise.
pub fn default_www(name: &str) -> bool {
    is_apex(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apex_and_subdomains() {
        for apex in [
            "example.com",
            "example.net",
            "site.test",
            "example.com.tr",
            "example-shop.com.tr",
            "example.co.uk",
            "example.tr",
        ] {
            assert!(is_apex(apex), "{apex}");
        }
        for sub in [
            "blog.example.org",
            "app.example.net",
            "shop.example.net",
            "shop.example.com.tr",
            "a.b.example.com",
            "com.tr",
            "co.uk",
            "localhost",
        ] {
            assert!(!is_apex(sub), "{sub}");
        }
    }

    #[test]
    fn migration_lists_the_same_suffixes() {
        let sql = include_str!("../../migrations/0037_www_and_exact_routes.sql");
        for s in MULTI_LABEL_SUFFIXES {
            assert!(sql.contains(&format!("'{s}'")), "{s} missing in 0037");
        }
        let list = sql
            .split("ARRAY[")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        assert_eq!(list.matches('\'').count(), 2 * MULTI_LABEL_SUFFIXES.len());
    }
}
